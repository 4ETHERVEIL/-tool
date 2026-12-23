//! Byte-level PAK structures: reader/writer, footer (`PakInfo`) and index entries.

use crate::constants::*;
use crate::error::{Error, Result};
use crate::util::align_up;

// ---------------------------------------------------------------------------
// Reader / writer
// ---------------------------------------------------------------------------

/// Bounds-checked little-endian reader over a byte slice.
#[derive(Debug, Clone)]
pub struct ByteReader<'a> {
    buffer: &'a [u8],
    position: usize,
}

impl<'a> ByteReader<'a> {
    /// Wrap a slice.
    pub fn new(buffer: &'a [u8]) -> Self {
        ByteReader {
            buffer,
            position: 0,
        }
    }

    /// Current cursor offset.
    pub fn position(&self) -> usize {
        self.position
    }

    /// Remaining byte count.
    pub fn remaining(&self) -> usize {
        self.buffer.len().saturating_sub(self.position)
    }

    fn take(&mut self, count: usize) -> Result<&'a [u8]> {
        let start = self.position;
        let end = start
            .checked_add(count)
            .ok_or(Error::InvalidHeader("offset overflow".into()))?;
        if end > self.buffer.len() {
            return Err(Error::UnexpectedEof {
                offset: start,
                needed: count,
                available: self.buffer.len().saturating_sub(start),
            });
        }
        self.position = end;
        Ok(&self.buffer[start..end])
    }

    /// Read one unsigned byte.
    pub fn u8(&mut self) -> Result<u8> {
        Ok(self.take(1)?[0])
    }

    /// Read a little-endian `u32`.
    pub fn u32(&mut self) -> Result<u32> {
        let b = self.take(4)?;
        Ok(u32::from_le_bytes([b[0], b[1], b[2], b[3]]))
    }

    /// Read a little-endian `i32`.
    pub fn i32(&mut self) -> Result<i32> {
        Ok(self.u32()? as i32)
    }

    /// Read a little-endian `u64`.
    pub fn u64(&mut self) -> Result<u64> {
        let b = self.take(8)?;
        Ok(u64::from_le_bytes([
            b[0], b[1], b[2], b[3], b[4], b[5], b[6], b[7],
        ]))
    }

    /// Read a little-endian `i64`.
    pub fn i64(&mut self) -> Result<i64> {
        Ok(self.u64()? as i64)
    }

    /// Read `count` raw bytes.
    pub fn bytes(&mut self, count: usize) -> Result<&'a [u8]> {
        self.take(count)
    }

    /// Read a fixed-size array.
    pub fn array<const N: usize>(&mut self) -> Result<[u8; N]> {
        let raw = self.take(N)?;
        let mut out = [0u8; N];
        out.copy_from_slice(raw);
        Ok(out)
    }

    /// Read a length-prefixed string (`i32` length, NUL padded).
    /// A zero length yields an empty string. Invalid UTF-8 is replaced with the
    /// Unicode replacement character instead of aborting the extraction.
    pub fn string(&mut self) -> Result<String> {
        let length = self.i32()?;
        if length == 0 {
            return Ok(String::new());
        }
        if length < 0 {
            return Err(Error::InvalidString {
                offset: self.position,
                length,
            });
        }
        let raw = self.take(length as usize)?;
        let mut trimmed = raw;
        while trimmed.last() == Some(&0) {
            trimmed = &trimmed[..trimmed.len() - 1];
        }
        Ok(String::from_utf8_lossy(trimmed).into_owned())
    }
}

/// Little-endian buffer writer.
#[derive(Debug, Default, Clone)]
pub struct ByteWriter {
    buffer: Vec<u8>,
}

impl ByteWriter {
    /// Create an empty writer.
    pub fn new() -> Self {
        ByteWriter { buffer: Vec::new() }
    }

    /// Current length in bytes.
    pub fn len(&self) -> usize {
        self.buffer.len()
    }

    /// True when nothing has been written.
    pub fn is_empty(&self) -> bool {
        self.buffer.is_empty()
    }

    /// Write one unsigned byte.
    pub fn u8(&mut self, value: u8) {
        self.buffer.push(value);
    }

    /// Write a little-endian `u32`.
    pub fn u32(&mut self, value: u32) {
        self.buffer.extend_from_slice(&value.to_le_bytes());
    }

    /// Write a little-endian `i32`.
    pub fn i32(&mut self, value: i32) {
        self.buffer.extend_from_slice(&value.to_le_bytes());
    }

    /// Write a little-endian `u64`.
    pub fn u64(&mut self, value: u64) {
        self.buffer.extend_from_slice(&value.to_le_bytes());
    }

    /// Write raw bytes.
    pub fn bytes(&mut self, data: &[u8]) {
        self.buffer.extend_from_slice(data);
    }

    /// Write a length-prefixed, NUL terminated string.
    pub fn string(&mut self, text: &str) {
        let mut encoded = text.as_bytes().to_vec();
        encoded.push(0);
        self.i32(encoded.len() as i32);
        self.bytes(&encoded);
    }

    /// Zero-pad until the buffer length is a multiple of `alignment`.
    pub fn align_to(&mut self, alignment: usize) {
        if alignment == 0 {
            return;
        }
        let padding = (alignment - self.buffer.len() % alignment) % alignment;
        self.buffer.resize(self.buffer.len() + padding, 0);
    }

    /// Consume the writer and return the buffer.
    pub fn into_vec(self) -> Vec<u8> {
        self.buffer
    }

    /// Borrow the buffer.
    pub fn as_slice(&self) -> &[u8] {
        &self.buffer
    }
}

// ---------------------------------------------------------------------------
// Footer
// ---------------------------------------------------------------------------

/// XORs the 20-byte index hash field with `pack('<5I', keystream[4..9])`.
fn mask_index_hash(hash: &mut [u8; 20], keystream: &[u32; ZUC_KEYSTREAM_WORDS]) {
    for (chunk, word) in hash
        .as_chunks_mut::<4>()
        .0
        .iter_mut()
        .zip(keystream[4..9].iter())
    {
        let mask = word.to_le_bytes();
        for i in 0..4 {
            chunk[i] ^= mask[i];
        }
    }
}

/// XORs an arbitrary byte slice with the little-endian words from `keystream`.
fn mask_words(data: &mut [u8], words: &[u32]) {
    for (chunk, word) in data.as_chunks_mut::<4>().0.iter_mut().zip(words.iter()) {
        let mask = word.to_le_bytes();
        for i in 0..4 {
            chunk[i] ^= mask[i];
        }
    }
}

/// Base footer fields (45 bytes at the very end of the file).
#[derive(Debug, Clone)]
pub struct PakInfo {
    /// Whether the index block is encrypted.
    pub index_encrypted: bool,
    /// Container magic (decrypted).
    pub magic: u32,
    /// Container version (stored in the clear).
    pub version: u32,
    /// SHA1 of the (decrypted) index.
    pub index_hash: [u8; 20],
    /// Length of the index block.
    pub index_size: u64,
    /// Absolute offset of the index block.
    pub index_offset: u64,
}

/// Size of the base footer used by this format.
pub const BASE_FOOTER_SIZE: usize = 45;

impl PakInfo {
    /// Size of the whole footer for a given version.
    pub fn mem_size(version: u32) -> usize {
        let mut size = BASE_FOOTER_SIZE;
        if version >= 7 {
            size += 32;
        }
        if version >= 8 {
            size += 256 * 3;
        }
        if version >= 9 {
            size += 8;
        }
        if version >= 12 {
            size += 20;
        }
        size
    }

    /// Parse the base footer from the last 45 bytes of `buffer`.
    pub fn parse(buffer: &[u8], keystream: &[u32; ZUC_KEYSTREAM_WORDS]) -> Result<Self> {
        if buffer.len() < BASE_FOOTER_SIZE {
            return Err(Error::InvalidHeader(format!(
                "file is too small ({} bytes) to contain a PAK footer",
                buffer.len()
            )));
        }
        let mut reader = ByteReader::new(&buffer[buffer.len() - BASE_FOOTER_SIZE..]);

        let mut index_encrypted = (reader.u8()? ^ (keystream[3] & 0xFF) as u8) == 1;
        let magic = reader.u32()? ^ keystream[2];
        let version = reader.u32()?;
        let mut index_hash = [0u8; 20];
        if version >= 6 {
            index_hash = reader.array::<20>()?;
            mask_index_hash(&mut index_hash, keystream);
        }
        let size_mask = ((keystream[10] as u64) << 32) | keystream[11] as u64;
        let offset_mask = ((keystream[0] as u64) << 32) | keystream[1] as u64;
        let index_size = reader.u64()? ^ size_mask;
        let index_offset = reader.u64()? ^ offset_mask;

        if version <= 3 {
            index_encrypted = false;
        }

        Ok(PakInfo {
            index_encrypted,
            magic,
            version,
            index_hash,
            index_size,
            index_offset,
        })
    }
}

/// Tencent-specific footer extension (RSA wrapped index key/IV, stem hash, ...).
#[derive(Debug, Clone)]
pub struct TencentPakInfo {
    /// Base footer fields.
    pub base: PakInfo,
    /// 32-byte unknown field, XOR masked (version >= 7).
    pub unk1: [u8; 32],
    /// RSA-wrapped AES index key (version >= 8).
    pub packed_key: [u8; 256],
    /// RSA-wrapped AES index IV (version >= 8).
    pub packed_iv: [u8; 256],
    /// RSA-wrapped copy of the index hash (version >= 8).
    pub packed_index_hash: [u8; 256],
    /// CRC32 of the UTF-32LE file stem (version >= 9).
    pub stem_hash: u32,
    /// Unknown field, XOR masked (version >= 9).
    pub unk2: u32,
    /// 20-byte content hash (version >= 12).
    pub content_org_hash: [u8; 20],
}

impl TencentPakInfo {
    /// Parse the full footer for the given file buffer.
    pub fn parse(buffer: &[u8], keystream: &[u32; ZUC_KEYSTREAM_WORDS]) -> Result<Self> {
        let base = PakInfo::parse(buffer, keystream)?;
        let version = base.version;
        let mem_size = PakInfo::mem_size(version);
        if buffer.len() < mem_size {
            return Err(Error::InvalidHeader(format!(
                "file is too small ({}) for a v{version} footer ({mem_size} bytes)",
                buffer.len()
            )));
        }
        let mut reader = ByteReader::new(&buffer[buffer.len() - mem_size..]);

        let mut unk1 = [0u8; 32];
        if version >= 7 {
            unk1 = reader.array::<32>()?;
            mask_words(&mut unk1, &keystream[7..15]);
        }

        let mut packed_key = [0u8; 256];
        let mut packed_iv = [0u8; 256];
        let mut packed_index_hash = [0u8; 256];
        if version >= 8 {
            packed_key = reader.array::<256>()?;
            packed_iv = reader.array::<256>()?;
            packed_index_hash = reader.array::<256>()?;
        }

        let (mut stem_hash, mut unk2) = (0u32, 0u32);
        if version >= 9 {
            stem_hash = reader.u32()? ^ keystream[8];
            unk2 = reader.u32()? ^ keystream[9];
        }

        let mut content_org_hash = [0u8; 20];
        if version >= 12 {
            content_org_hash = reader.array::<20>()?;
        }

        Ok(TencentPakInfo {
            base,
            unk1,
            packed_key,
            packed_iv,
            packed_index_hash,
            stem_hash,
            unk2,
            content_org_hash,
        })
    }

    /// Convenience accessors.
    pub fn version(&self) -> u32 {
        self.base.version
    }

    /// Whether the index block is encrypted.
    pub fn index_encrypted(&self) -> bool {
        self.base.index_encrypted
    }

    /// Index offset.
    pub fn index_offset(&self) -> u64 {
        self.base.index_offset
    }

    /// Index size.
    pub fn index_size(&self) -> u64 {
        self.base.index_size
    }
}

// ---------------------------------------------------------------------------
// Index entries
// ---------------------------------------------------------------------------

/// One stored compressed block (absolute file offsets).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CompressedBlock {
    /// Absolute start offset in the PAK.
    pub start: u64,
    /// Absolute end offset in the PAK (exclusive).
    pub end: u64,
}

impl CompressedBlock {
    /// Stored slot size in bytes.
    pub fn len(&self) -> u64 {
        self.end.saturating_sub(self.start)
    }

    /// True when the block is empty.
    pub fn is_empty(&self) -> bool {
        self.end <= self.start
    }
}

/// One file entry from the index.
#[derive(Debug, Clone)]
pub struct PakEntry {
    /// 20-byte content hash (opaque; preserved on repack).
    pub content_hash: [u8; 20],
    /// Data offset for uncompressed entries.
    pub offset: u64,
    /// Declared uncompressed size.
    pub uncompressed_size: u64,
    /// Compression method (`CM_*`).
    pub compression_method: u32,
    /// Stored size (uncompressed entries).
    pub size: u64,
    /// Unknown byte (version >= 5).
    pub unk1: u8,
    /// Unknown 20-byte field (version >= 5).
    pub unk2: [u8; 20],
    /// Compressed block layout (empty for uncompressed entries).
    pub compressed_blocks: Vec<CompressedBlock>,
    /// Logical uncompressed block size.
    pub compression_block_size: u32,
    /// Whether the payload is encrypted.
    pub encrypted: bool,
    /// Encryption method (`EM_*`).
    pub encryption_method: u32,
    /// Version 12: reserved/index separator field.
    /// Version 13+: the `encryption_key_id` (method 17 selects a dynamic key
    /// with it; `0xFFFF_FFFF` means "no key id").
    pub index_new_sep: u32,
}

impl PakEntry {
    /// Parse one entry from the index reader.
    pub fn parse(reader: &mut ByteReader<'_>, version: u32) -> Result<Self> {
        let content_hash = reader.array::<20>()?;

        if version <= 1 {
            let _ = reader.u64()?;
        }
        let offset = reader.u64()?;
        let uncompressed_size = reader.u64()?;
        let compression_method = reader.u32()? & CM_MASK;
        let size = reader.u64()?;

        let mut unk1 = 0u8;
        let mut unk2 = [0u8; 20];
        if version >= 5 {
            unk1 = reader.u8()?;
            unk2 = reader.array::<20>()?;
        }

        let mut compressed_blocks = Vec::new();
        if compression_method != CM_NONE && version >= 3 {
            let count = reader.u32()?;
            // Guard against absurd block counts before allocating.
            if count as usize > 1_000_000 {
                return Err(Error::InvalidHeader(format!(
                    "entry declares an implausible block count ({count})"
                )));
            }
            compressed_blocks.reserve(count as usize);
            for _ in 0..count {
                let start = reader.u64()?;
                let end = reader.u64()?;
                compressed_blocks.push(CompressedBlock { start, end });
            }
        }

        let compression_block_size = if version >= 4 { reader.u32()? } else { 0 };
        let encrypted = if version >= 4 {
            reader.u8()? == 1
        } else {
            false
        };
        let encryption_method = if version >= 12 { reader.u32()? } else { 0 };
        let index_new_sep = if version >= 12 { reader.u32()? } else { 0 };

        Ok(PakEntry {
            content_hash,
            offset,
            uncompressed_size,
            compression_method,
            size,
            unk1,
            unk2,
            compressed_blocks,
            compression_block_size,
            encrypted,
            encryption_method,
            index_new_sep,
        })
    }

    /// Total allocated slot size for this entry.
    pub fn total_slot_size(&self) -> u64 {
        if self.compressed_blocks.is_empty() {
            self.size
        } else {
            self.compressed_blocks.iter().map(|b| b.len()).sum()
        }
    }

    /// Logical data offset used by the manifest.
    pub fn data_offset(&self) -> u64 {
        match self.compressed_blocks.first() {
            Some(block) => block.start,
            None => self.offset,
        }
    }

    /// Logical data size used by the manifest.
    pub fn data_size(&self) -> u64 {
        match self.compressed_blocks.first() {
            Some(block) => block.len(),
            None => self.size,
        }
    }

    /// Human readable compression method name (`CM_ZSTD`, `UNKNOWN_...`).
    pub fn compression_name(&self) -> String {
        match self.compression_method {
            CM_NONE => "CM_NONE".into(),
            CM_ZLIB => "CM_ZLIB".into(),
            CM_ZSTD => "CM_ZSTD".into(),
            CM_ZSTD_DICT => "CM_ZSTD_DICT".into(),
            other => format!("UNKNOWN_{other}"),
        }
    }

    /// Human readable encryption method name (`EM_SM4_4`, `NONE`, ...).
    pub fn encryption_name(&self) -> String {
        if !self.encrypted {
            return "NONE".into();
        }
        match self.encryption_method {
            EM_SIMPLE1 => "EM_SIMPLE1".into(),
            EM_SIMPLE2 => "EM_SIMPLE2".into(),
            EM_SM4_2 => "EM_SM4_2".into(),
            EM_SM4_4 => "EM_SM4_4".into(),
            EM_SM4 => "EM_SM4".into(),
            EM_SM4_LITE => "EM_SM4_LITE".into(),
            method @ SALT_SM4_MIN..=SALT_SM4_MAX => format!("EM_SM4_NEW_{method}"),
            other => format!("UNKNOWN_{other}"),
        }
    }

    /// Encryption key id (version 13+); used to select a dynamic SM4 key.
    pub fn encryption_key_id(&self) -> u32 {
        self.index_new_sep
    }

    /// Whether this entry needs the block permutation applied.
    pub fn uses_block_permutation(&self) -> bool {
        crate::crypto::uses_block_permutation(self.encryption_method)
    }

    /// Alignment required for encrypted payloads.
    pub fn encrypted_alignment(&self) -> u64 {
        crate::crypto::align_encrypted_content_size(1, self.encryption_method).max(1)
    }

    /// Slot size rounded up the way encryption requires.
    pub fn aligned_slot_size(&self, slot: u64) -> u64 {
        align_up(slot, self.encrypted_alignment())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn writer_reader_roundtrip() {
        let mut writer = ByteWriter::new();
        writer.u8(0xAA);
        writer.u32(0x11223344);
        writer.u64(0x0102030405060708);
        writer.string("hello");
        writer.string("");
        let data = writer.into_vec();

        let mut reader = ByteReader::new(&data);
        assert_eq!(reader.u8().unwrap(), 0xAA);
        assert_eq!(reader.u32().unwrap(), 0x11223344);
        assert_eq!(reader.u64().unwrap(), 0x0102030405060708);
        assert_eq!(reader.string().unwrap(), "hello");
        assert_eq!(reader.string().unwrap(), "");
        assert_eq!(reader.remaining(), 0);
    }

    #[test]
    fn reader_bounds_are_checked() {
        let mut reader = ByteReader::new(&[1, 2, 3]);
        assert!(reader.u32().is_err());
        assert!(reader
            .u32()
            .unwrap_err()
            .to_string()
            .contains("unexpected end"));
        let data = [0u8; 8];
        let mut reader = ByteReader::new(&data);
        assert!(reader.bytes(9).is_err());
        let mut reader = ByteReader::new(&[0xFF, 0xFF, 0xFF, 0xFF]);
        assert!(reader.string().is_err());
    }

    #[test]
    fn string_trims_nuls_and_tolerates_bad_utf8() {
        let mut writer = ByteWriter::new();
        writer.string("abc");
        let mut data = writer.into_vec();
        data[4] = 0xFF;
        let mut reader = ByteReader::new(&data);
        assert!(reader.string().unwrap().contains('\u{FFFD}'));
    }

    #[test]
    fn footer_sizes() {
        assert_eq!(PakInfo::mem_size(6), 45);
        assert_eq!(PakInfo::mem_size(7), 45 + 32);
        assert_eq!(PakInfo::mem_size(8), 45 + 32 + 768);
        assert_eq!(PakInfo::mem_size(9), 45 + 32 + 768 + 8);
        assert_eq!(PakInfo::mem_size(12), 45 + 32 + 768 + 8 + 20);
    }

    #[test]
    fn entry_helpers() {
        let entry = PakEntry {
            content_hash: [0; 20],
            offset: 10,
            uncompressed_size: 100,
            compression_method: CM_ZSTD,
            size: 50,
            unk1: 0,
            unk2: [0; 20],
            compressed_blocks: vec![
                CompressedBlock { start: 0, end: 16 },
                CompressedBlock { start: 16, end: 32 },
            ],
            compression_block_size: 65536,
            encrypted: true,
            encryption_method: EM_SM4_4,
            index_new_sep: 0,
        };
        assert_eq!(entry.total_slot_size(), 32);
        assert_eq!(entry.data_offset(), 0);
        assert_eq!(entry.data_size(), 16);
        assert_eq!(entry.compression_name(), "CM_ZSTD");
        assert_eq!(entry.encryption_name(), "EM_SM4_4");
        assert!(entry.uses_block_permutation());
    }
}
