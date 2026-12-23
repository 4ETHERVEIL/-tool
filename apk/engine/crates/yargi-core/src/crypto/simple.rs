//! The two lightweight "simple" entry ciphers used by older PAKs.

use crate::constants::{SIMPLE1_DECRYPT_KEY, SIMPLE2_BLOCK_SIZE, SIMPLE2_DECRYPT_KEY};
use crate::error::{Error, Result};
use crate::util::pad_to_n;

/// XOR every byte with the fixed `SIMPLE1_DECRYPT_KEY` (encryption == decryption).
pub fn xor_simple1(data: &[u8]) -> Vec<u8> {
    data.iter().map(|b| b ^ SIMPLE1_DECRYPT_KEY).collect()
}

/// Decrypt a `EM_SIMPLE2` buffer: rolling-key XOR over little-endian u32 words.
pub fn decrypt_simple2(ciphertext: &[u8]) -> Result<Vec<u8>> {
    if !ciphertext.len().is_multiple_of(SIMPLE2_BLOCK_SIZE) {
        return Err(Error::Crypto(format!(
            "simple2 ciphertext length {} is not a multiple of {}",
            ciphertext.len(),
            SIMPLE2_BLOCK_SIZE
        )));
    }
    let initial = u32::from_le_bytes(SIMPLE2_DECRYPT_KEY);
    let mut state = initial;
    let mut out = Vec::with_capacity(ciphertext.len());
    for chunk in ciphertext.as_chunks::<4>().0 {
        let word = u32::from_le_bytes([chunk[0], chunk[1], chunk[2], chunk[3]]);
        state ^= word;
        out.extend_from_slice(&state.to_le_bytes());
    }
    Ok(out)
}

/// Encrypt a `EM_SIMPLE2` buffer (zero padded to the block size first).
pub fn encrypt_simple2(plaintext: &[u8]) -> Vec<u8> {
    let padded = pad_to_n(plaintext, SIMPLE2_BLOCK_SIZE);
    let initial = u32::from_le_bytes(SIMPLE2_DECRYPT_KEY);
    let mut state = initial;
    let mut out = Vec::with_capacity(padded.len());
    for chunk in padded.as_chunks::<4>().0 {
        let word = u32::from_le_bytes([chunk[0], chunk[1], chunk[2], chunk[3]]);
        let cipher = word ^ state;
        state = word;
        out.extend_from_slice(&cipher.to_le_bytes());
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn simple1_roundtrip() {
        let data = b"hello yargi";
        assert_eq!(xor_simple1(&xor_simple1(data)), data);
    }

    #[test]
    fn simple2_roundtrip() {
        for len in [0usize, 1, 15, 16, 32, 48, 100] {
            let data: Vec<u8> = (0..len).map(|i| (i * 7 + 3) as u8).collect();
            let enc = encrypt_simple2(&data);
            assert_eq!(enc.len() % 16, 0);
            let dec = decrypt_simple2(&enc).unwrap();
            assert_eq!(&dec[..data.len()], &data[..], "len {len}");
        }
    }

    #[test]
    fn simple2_rejects_unaligned() {
        assert!(decrypt_simple2(&[0u8; 15]).is_err());
    }
}
