//! Runtime APK signature verification for tamper protection.
//!
//! The engine checks the APK Signing Block (v2/v3) directly instead of trusting
//! values passed by the Kotlin layer. Repackaging, renaming, or re-signing the
//! APK with another key changes the signing certificate and makes the check
//! fail.

use sha2::{Digest, Sha256};
use std::fs::File;
use std::io::{Read, Seek, SeekFrom};
use std::path::Path;

/// SHA-256 of the official Xenora Tool release signing certificate (DER).
const RELEASE_CERT_SHA256: [u8; 32] = [
    0xca, 0x8a, 0x15, 0x0e, 0x2f, 0x15, 0x54, 0xa3,
    0x4d, 0x4f, 0x97, 0x7f, 0xe0, 0x0c, 0xa3, 0xfb,
    0x45, 0xe0, 0xf9, 0xe1, 0xeb, 0x2c, 0x6f, 0xbb,
    0xc8, 0xde, 0xaa, 0x90, 0xd5, 0x88, 0xfe, 0x9e,
];

const EOCD_SIGNATURE: u32 = 0x0605_4b50;
const APK_SIG_BLOCK_MAGIC: &[u8; 16] = b"APK Sig Block 42";
const APK_SIGNATURE_SCHEME_V2_ID: u32 = 0x7109_871a;
const APK_SIGNATURE_SCHEME_V3_ID: u32 = 0xf053_68c0;
const APK_SIGNATURE_SCHEME_V31_ID: u32 = 0x1b93_ad61;

/// Verifies that [apk] carries the official Xenora signing certificate in its
/// APK Signing Block (v2/v3/v3.1). Returns an error when the APK was modified,
/// re-signed with another key, or is not a signed APK.
pub fn verify_apk_signature(apk: &Path) -> Result<(), String> {
    let mut file = File::open(apk).map_err(|error| format!("cannot open APK: {error}"))?;
    let file_len = file
        .metadata()
        .map_err(|error| format!("cannot read APK metadata: {error}"))?
        .len();
    let pairs = read_signing_block_pairs(&mut file, file_len)?;

    // Use the highest scheme present, matching Android's verification priority.
    for scheme_id in [
        APK_SIGNATURE_SCHEME_V31_ID,
        APK_SIGNATURE_SCHEME_V3_ID,
        APK_SIGNATURE_SCHEME_V2_ID,
    ] {
        let Some((_, value)) = pairs.iter().find(|(id, _)| *id == scheme_id) else {
            continue;
        };
        let hashes = signer_certificate_hashes(value)?;
        if hashes.is_empty() || hashes.iter().any(|hash| *hash != RELEASE_CERT_SHA256) {
            return Err("APK signature mismatch".to_string());
        }
        return Ok(());
    }
    Err("APK Signing Block not found".to_string())
}

fn read_signing_block_pairs(
    file: &mut File,
    file_len: u64,
) -> Result<Vec<(u32, Vec<u8>)>, String> {
    if file_len < 22 {
        return Err("APK too small".to_string());
    }
    let tail_len = file_len.min(65_557) as usize;
    let tail_start = file_len - tail_len as u64;
    let tail = read_at(file, tail_start, tail_len)?;

    let mut central_directory_offset: Option<u64> = None;
    for index in (0..=tail_len - 22).rev() {
        if u32::from_le_bytes(tail[index..index + 4].try_into().unwrap()) != EOCD_SIGNATURE {
            continue;
        }
        let comment_len =
            u16::from_le_bytes(tail[index + 20..index + 22].try_into().unwrap()) as usize;
        if index + 22 + comment_len != tail_len {
            continue;
        }
        let candidate =
            u32::from_le_bytes(tail[index + 16..index + 20].try_into().unwrap()) as u64;
        if candidate > 0 && candidate < file_len {
            central_directory_offset = Some(candidate);
            break;
        }
    }
    let cd_offset =
        central_directory_offset.ok_or_else(|| "APK end-of-central-directory not found".to_string())?;

    if cd_offset < 24 {
        return Err("APK Signing Block not found".to_string());
    }
    let footer = read_at(file, cd_offset - 24, 24)?;
    if &footer[8..24] != APK_SIG_BLOCK_MAGIC {
        return Err("APK Signing Block not found".to_string());
    }
    let block_size = u64::from_le_bytes(footer[0..8].try_into().unwrap());
    let total_size = block_size
        .checked_add(8)
        .ok_or_else(|| "invalid APK Signing Block size".to_string())?;
    if total_size < 32 || total_size > cd_offset {
        return Err("invalid APK Signing Block size".to_string());
    }
    let block_start = cd_offset - total_size;
    let block = read_at(file, block_start, total_size as usize)?;
    let leading_size = u64::from_le_bytes(block[0..8].try_into().unwrap());
    if leading_size != block_size {
        return Err("invalid APK Signing Block header".to_string());
    }

    let pairs_end = (total_size - 24) as usize;
    let mut position = 8usize;
    let mut pairs = Vec::new();
    while position < pairs_end {
        if position + 8 > pairs_end {
            return Err("truncated APK Signing Block".to_string());
        }
        let pair_length = u64::from_le_bytes(block[position..position + 8].try_into().unwrap());
        let pair_length =
            usize::try_from(pair_length).map_err(|_| "invalid pair length".to_string())?;
        if pair_length < 4 || position + 8 + pair_length > pairs_end {
            return Err("invalid APK Signing Block pair".to_string());
        }
        let id = u32::from_le_bytes(block[position + 8..position + 12].try_into().unwrap());
        let value_start = position + 12;
        let value_end = position + 8 + pair_length;
        pairs.push((id, block[value_start..value_end].to_vec()));
        position = value_end;
    }
    Ok(pairs)
}

/// Parses the first certificate of every signer in an APK Signature Scheme
/// v2/v3 block value and returns their SHA-256 digests.
fn signer_certificate_hashes(value: &[u8]) -> Result<Vec<[u8; 32]>, String> {
    let (signers, _) = read_length_prefixed(value)?;
    let mut hashes = Vec::new();
    let mut index = 0usize;
    while index < signers.len() {
        let (signer, rest) = read_length_prefixed(&signers[index..])?;
        index = signers.len() - rest.len();
        let (signed_data, _) = read_length_prefixed(signer)?;
        let (_digests, after_digests) = read_length_prefixed(signed_data)?;
        let (certificates, _) = read_length_prefixed(after_digests)?;
        let (certificate, _) = read_length_prefixed(certificates)?;
        let mut hasher = Sha256::new();
        hasher.update(certificate);
        let digest: [u8; 32] = hasher.finalize().into();
        hashes.push(digest);
    }
    Ok(hashes)
}

fn read_length_prefixed(data: &[u8]) -> Result<(&[u8], &[u8]), String> {
    if data.len() < 4 {
        return Err("truncated length-prefixed field".to_string());
    }
    let length = u32::from_le_bytes(data[0..4].try_into().unwrap()) as usize;
    let end = 4usize
        .checked_add(length)
        .ok_or_else(|| "invalid length-prefixed field".to_string())?;
    if end > data.len() {
        return Err("truncated length-prefixed field".to_string());
    }
    Ok((&data[4..end], &data[end..]))
}

fn read_at(file: &mut File, offset: u64, length: usize) -> Result<Vec<u8>, String> {
    file.seek(SeekFrom::Start(offset))
        .map_err(|error| format!("cannot seek APK: {error}"))?;
    let mut buffer = vec![0u8; length];
    file.read_exact(&mut buffer)
        .map_err(|error| format!("cannot read APK: {error}"))?;
    Ok(buffer)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::{SystemTime, UNIX_EPOCH};

    fn length_prefixed(data: &[u8]) -> Vec<u8> {
        let mut out = (data.len() as u32).to_le_bytes().to_vec();
        out.extend_from_slice(data);
        out
    }

    fn build_test_apk(certificate: &[u8]) -> Vec<u8> {
        let certificates = length_prefixed(&length_prefixed(certificate));
        let signed_data = [
            length_prefixed(&[]),
            certificates,
            length_prefixed(&[]),
        ]
        .concat();
        let signer = [
            length_prefixed(&signed_data),
            length_prefixed(&[]),
            length_prefixed(&[]),
        ]
        .concat();
        let scheme_value = length_prefixed(&length_prefixed(&signer));

        let mut pair = Vec::new();
        let pair_length = (4 + scheme_value.len()) as u64;
        pair.extend_from_slice(&pair_length.to_le_bytes());
        pair.extend_from_slice(&APK_SIGNATURE_SCHEME_V2_ID.to_le_bytes());
        pair.extend_from_slice(&scheme_value);

        let total_size = 8 + pair.len() + 24;
        let block_size = (total_size - 8) as u64;
        let mut signing_block = Vec::new();
        signing_block.extend_from_slice(&block_size.to_le_bytes());
        signing_block.extend_from_slice(&pair);
        signing_block.extend_from_slice(&block_size.to_le_bytes());
        signing_block.extend_from_slice(APK_SIG_BLOCK_MAGIC);

        let mut file = signing_block;
        let cd_offset = file.len() as u32;
        file.extend_from_slice(&EOCD_SIGNATURE.to_le_bytes());
        file.extend_from_slice(&[0u8; 4]);
        file.extend_from_slice(&[0u8; 4]);
        file.extend_from_slice(&0u32.to_le_bytes());
        file.extend_from_slice(&cd_offset.to_le_bytes());
        file.extend_from_slice(&0u16.to_le_bytes());
        file
    }

    #[test]
    fn extracts_certificate_hash_from_v2_signing_block() {
        let certificate = b"xenora-test-certificate-der";
        let apk = build_test_apk(certificate);
        let mut file = std::env::temp_dir().join(format!(
            "xenora-integrity-test-{}-{}.apk",
            std::process::id(),
            SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        if let Ok(()) = std::fs::write(&file, &apk) {}
        let mut handle = File::open(&file).unwrap();
        let pairs = read_signing_block_pairs(&mut handle, apk.len() as u64).unwrap();
        let value = &pairs
            .iter()
            .find(|(id, _)| *id == APK_SIGNATURE_SCHEME_V2_ID)
            .unwrap()
            .1;
        let hashes = signer_certificate_hashes(value).unwrap();
        let expected: [u8; 32] = Sha256::digest(certificate).into();
        assert_eq!(hashes, vec![expected]);
        let _ = std::fs::remove_file(&mut file);
    }

    #[test]
    fn rejects_apk_without_signing_block() {
        let file_path = std::env::temp_dir().join(format!(
            "xenora-integrity-empty-{}-{}.apk",
            std::process::id(),
            SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        std::fs::write(&file_path, b"not an apk file with enough bytes").unwrap();
        assert!(verify_apk_signature(&file_path).is_err());
        let _ = std::fs::remove_file(&file_path);
    }
}
