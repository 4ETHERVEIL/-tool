//! Block compression/decompression (zlib, zstd and zstd-with-dictionary).

use std::io::{Read, Write};

use crate::constants::{CM_NONE, CM_ZLIB, CM_ZSTD, CM_ZSTD_DICT};
use crate::error::{Error, Result};

/// Decompress one stored block.
/// `dictionary` is required for `CM_ZSTD_DICT` entries and ignored otherwise.
pub fn decompress_block(
    block: &[u8],
    dictionary: Option<&[u8]>,
    compression_method: u32,
) -> Result<Vec<u8>> {
    match compression_method {
        CM_ZLIB => {
            let mut decoder = flate2::read::ZlibDecoder::new(block);
            let mut out = Vec::new();
            decoder
                .read_to_end(&mut out)
                .map_err(|error| Error::Decompression {
                    method: CM_ZLIB,
                    message: error.to_string(),
                })?;
            Ok(out)
        }
        CM_ZSTD | CM_ZSTD_DICT => {
            let dict = if compression_method == CM_ZSTD_DICT {
                match dictionary {
                    Some(dict) => Some(dict),
                    None => return Err(Error::MissingZstdDictionary),
                }
            } else {
                None
            };
            zstd_decompress(block, dict)
        }
        other => Err(Error::UnsupportedCompression { method: other }),
    }
}

fn zstd_decompress(block: &[u8], dictionary: Option<&[u8]>) -> Result<Vec<u8>> {
    // The stored slot may be padded with zero bytes after the frame (encrypted
    // entries are 16-byte aligned), so only the first zstd frame is decoded.
    let mut out = Vec::new();
    let io_error = |error: std::io::Error| Error::Decompression {
        method: CM_ZSTD,
        message: error.to_string(),
    };
    match dictionary {
        Some(dict) => {
            let mut decoder = zstd::stream::read::Decoder::with_dictionary(block, dict)
                .map_err(io_error)?
                .single_frame();
            decoder.read_to_end(&mut out).map_err(io_error)?;
        }
        None => {
            let mut decoder = zstd::stream::read::Decoder::new(block)
                .map_err(io_error)?
                .single_frame();
            decoder.read_to_end(&mut out).map_err(io_error)?;
        }
    }
    Ok(out)
}

/// Compress one block at the given level.
pub fn compress_block(
    data: &[u8],
    compression_method: u32,
    level: i32,
    dictionary: Option<&[u8]>,
) -> Result<Vec<u8>> {
    match compression_method {
        CM_NONE => Ok(data.to_vec()),
        CM_ZLIB => {
            let level = level.clamp(1, 9) as u32;
            let mut encoder =
                flate2::write::ZlibEncoder::new(Vec::new(), flate2::Compression::new(level));
            encoder
                .write_all(data)
                .map_err(|error| Error::Compression {
                    method: CM_ZLIB,
                    message: error.to_string(),
                })?;
            encoder.finish().map_err(|error| Error::Compression {
                method: CM_ZLIB,
                message: error.to_string(),
            })
        }
        CM_ZSTD => zstd_compress(data, level, None),
        CM_ZSTD_DICT => {
            let dict = dictionary.ok_or(Error::MissingZstdDictionary)?;
            zstd_compress(data, level, Some(dict))
        }
        other => Err(Error::UnsupportedCompression { method: other }),
    }
}

fn zstd_compress(data: &[u8], level: i32, dictionary: Option<&[u8]>) -> Result<Vec<u8>> {
    let level = level.clamp(1, 22);
    let mut encoder = match dictionary {
        Some(dict) => zstd::stream::write::Encoder::with_dictionary(Vec::new(), level, dict),
        None => zstd::stream::write::Encoder::new(Vec::new(), level),
    }
    .map_err(|error| Error::Compression {
        method: CM_ZSTD,
        message: error.to_string(),
    })?;
    encoder
        .write_all(data)
        .map_err(|error| Error::Compression {
            method: CM_ZSTD,
            message: error.to_string(),
        })?;
    encoder.finish().map_err(|error| Error::Compression {
        method: CM_ZSTD,
        message: error.to_string(),
    })
}

/// Compression levels to try, best first, for the given method.
/// `fast = true` skips most intermediate levels which is much quicker on large
/// PAKs while still finding a fitting level in practice.
pub fn candidate_levels(compression_method: u32, fast: bool) -> Vec<i32> {
    match compression_method {
        CM_ZLIB => {
            if fast {
                vec![9, 6, 3, 1]
            } else {
                (1..=9).rev().collect()
            }
        }
        CM_ZSTD | CM_ZSTD_DICT => {
            if fast {
                vec![22, 19, 15, 12, 9, 6, 3, 1]
            } else {
                (1..=22).rev().collect()
            }
        }
        _ => Vec::new(),
    }
}

/// Result of a successful "compress until it fits" search.
#[derive(Debug, Clone)]
pub struct CompressionAttempt {
    /// Compressed payload.
    pub data: Vec<u8>,
    /// Level that produced it (`-1` when the method is `CM_NONE`).
    pub level: i32,
}

/// Compress `data` with decreasing levels until it fits into `capacity`.
/// Returns `Ok(None)` when no level fits; the caller decides whether that is a
/// hard failure (repack) or can be worked around.
pub fn find_fitting(
    data: &[u8],
    capacity: u64,
    compression_method: u32,
    dictionary: Option<&[u8]>,
    levels: &[i32],
) -> Result<Option<CompressionAttempt>> {
    if compression_method == CM_NONE {
        if data.len() as u64 <= capacity {
            return Ok(Some(CompressionAttempt {
                data: data.to_vec(),
                level: -1,
            }));
        }
        return Ok(None);
    }
    if levels.is_empty() {
        return Err(Error::Compression {
            method: compression_method,
            message: "no compression levels to try".into(),
        });
    }
    for &level in levels {
        let compressed = compress_block(data, compression_method, level, dictionary)?;
        if compressed.len() as u64 <= capacity {
            return Ok(Some(CompressionAttempt {
                data: compressed,
                level,
            }));
        }
    }
    Ok(None)
}

/// Smallest compressed size reachable with the given levels (for diagnostics).
pub fn best_effort_size(
    data: &[u8],
    compression_method: u32,
    dictionary: Option<&[u8]>,
    levels: &[i32],
) -> Result<(u64, i32)> {
    if compression_method == CM_NONE {
        return Ok((data.len() as u64, -1));
    }
    let mut best = (u64::MAX, -1);
    for &level in levels {
        let compressed = compress_block(data, compression_method, level, dictionary)?;
        let size = compressed.len() as u64;
        if size < best.0 {
            best = (size, level);
        }
    }
    Ok(best)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample() -> Vec<u8> {
        let mut data = Vec::new();
        for i in 0..2000u32 {
            data.extend_from_slice(format!("line {} {}\n", i, i % 17).as_bytes());
        }
        data
    }

    #[test]
    fn zlib_roundtrip() {
        let data = sample();
        let compressed = compress_block(&data, CM_ZLIB, 6, None).unwrap();
        assert!(compressed.len() < data.len());
        assert_eq!(decompress_block(&compressed, None, CM_ZLIB).unwrap(), data);
    }

    #[test]
    fn zstd_roundtrip() {
        let data = sample();
        let compressed = compress_block(&data, CM_ZSTD, 10, None).unwrap();
        assert!(compressed.len() < data.len());
        assert_eq!(decompress_block(&compressed, None, CM_ZSTD).unwrap(), data);
    }

    #[test]
    fn zstd_with_dictionary_roundtrip() {
        let dictionary: Vec<u8> = (0..4096u32).map(|i| (i % 251) as u8).collect();
        let data = sample();
        let compressed = compress_block(&data, CM_ZSTD_DICT, 9, Some(&dictionary)).unwrap();
        assert_eq!(
            decompress_block(&compressed, Some(&dictionary), CM_ZSTD_DICT).unwrap(),
            data
        );
        assert!(matches!(
            decompress_block(&compressed, None, CM_ZSTD_DICT),
            Err(Error::MissingZstdDictionary)
        ));
    }

    #[test]
    fn empty_block_roundtrip() {
        let compressed = compress_block(&[], CM_ZSTD, 3, None).unwrap();
        assert_eq!(
            decompress_block(&compressed, None, CM_ZSTD).unwrap(),
            Vec::<u8>::new()
        );
    }

    #[test]
    fn candidate_level_ordering() {
        let levels = candidate_levels(CM_ZSTD, false);
        assert_eq!(levels.first(), Some(&22));
        assert_eq!(levels.last(), Some(&1));
        assert_eq!(levels.len(), 22);
        let fast = candidate_levels(CM_ZSTD, true);
        assert!(fast.len() < levels.len());
        assert!(candidate_levels(CM_NONE, false).is_empty());
    }

    #[test]
    fn find_fitting_respects_capacity() {
        let data = sample();
        let capacity = data.len() as u64 / 2;
        let attempt = find_fitting(
            &data,
            capacity,
            CM_ZSTD,
            None,
            &candidate_levels(CM_ZSTD, true),
        )
        .unwrap()
        .expect("should fit at some level");
        assert!(attempt.data.len() as u64 <= capacity);
        assert!(attempt.level > 0);
        assert!(find_fitting(&data, 1, CM_ZSTD, None, &[1])
            .unwrap()
            .is_none());
    }
}
