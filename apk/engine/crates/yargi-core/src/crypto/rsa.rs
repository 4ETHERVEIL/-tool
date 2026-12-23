//! RSA unwrapping of the AES index key/IV plus the small helpers the footer
//! crypto builds on (SHA1 masking, `meowmeow` padding, AES-256-CBC).

use aes::cipher::generic_array::GenericArray;
use aes::cipher::{BlockDecrypt, BlockEncrypt, KeyInit};
use aes::Aes256;
use num_bigint::BigUint;

use crate::constants::{
    DYNAMIC_KEY_SALTS, RSA_PUBLIC_EXPONENT, SM4_GLOBAL_KEY_SALT, SM4_LITE_KEY_SALT, SM4_SECRET_2,
    SM4_SECRET_4, STATIC_PATH_KEY_SALTS,
};
use crate::error::{Error, Result};
use crate::util::pad_to_n;

/// AES block size.
pub const AES_BLOCK_SIZE: usize = 16;
/// SHA1 digest size.
pub const SHA1_SIZE: usize = 20;

/// One-shot SHA1 digest.
pub fn sha1(data: &[u8]) -> [u8; SHA1_SIZE] {
    use sha1::{Digest, Sha1};
    let digest = Sha1::digest(data);
    let mut out = [0u8; SHA1_SIZE];
    out.copy_from_slice(&digest);
    out
}

/// The reference `_hashhash` helper.
/// It deliberately repeats the same digest instead of chaining; this is part of
/// the format and must not be "fixed".
pub fn hashhash(buffer: &[u8], n: usize) -> Vec<u8> {
    let digest = sha1(buffer);
    let repeats = n.div_ceil(SHA1_SIZE);
    let mut out = Vec::with_capacity(repeats * SHA1_SIZE);
    for _ in 0..repeats {
        out.extend_from_slice(&digest);
    }
    if out.len() >= n {
        out.truncate(n);
        out
    } else {
        out.resize(n, 0);
        out
    }
}

#[inline]
fn xor_in_place(data: &mut [u8], mask: &[u8]) {
    for (b, m) in data.iter_mut().zip(mask.iter()) {
        *b ^= m;
    }
}

/// The `meowmeow` un-wrapper used by `rsa_extract`.
/// Returns an empty vector when the payload is invalid (mirrors the Python
/// behaviour of returning `b''`).
pub fn meowmeow(buffer: &[u8]) -> Vec<u8> {
    if buffer.len() < 43 {
        return Vec::new();
    }
    let mut x1 = buffer[1..1 + SHA1_SIZE].to_vec();
    let x2_raw = &buffer[1 + SHA1_SIZE..];

    let mask = hashhash(x2_raw, x1.len());
    xor_in_place(&mut x1, &mask);

    let mut x2 = x2_raw.to_vec();
    let mask = hashhash(&x1, x2.len());
    xor_in_place(&mut x2, &mask);

    if x2.len() < SHA1_SIZE {
        return Vec::new();
    }
    let (part1, rest) = x2.split_at(SHA1_SIZE);
    if part1 != sha1(&[0u8; SHA1_SIZE]) {
        return Vec::new();
    }
    match unpad(rest) {
        Some(payload) => payload.to_vec(),
        None => Vec::new(),
    }
}

/// Strip the `1 + leading zeros` padding the reference uses.
fn unpad(data: &[u8]) -> Option<&[u8]> {
    let first_non_zero = data.iter().position(|&b| b != 0)?;
    Some(&data[first_non_zero + 1..])
}

/// Recover `meowmeow(RSA(signature))` from a 256-byte signature.
/// Returns an empty vector when the wrapped payload does not validate, exactly
/// like the reference implementation.
pub fn rsa_extract(signature: &[u8; 256], modulus: &[u8; 256]) -> Vec<u8> {
    let ciphertext = BigUint::from_bytes_le(signature);
    let modulus = BigUint::from_bytes_le(modulus);
    if modulus.bits() == 0 {
        return Vec::new();
    }
    let exponent = BigUint::from(RSA_PUBLIC_EXPONENT);
    let message = ciphertext.modpow(&exponent, &modulus);

    let mut bytes = message.to_bytes_le();
    if bytes.len() > 256 {
        return Vec::new();
    }
    bytes.resize(256, 0);
    while bytes.last() == Some(&0) {
        bytes.pop();
    }
    let aligned = pad_to_n(&bytes, 4).into_owned();
    meowmeow(&aligned)
}

/// Derive the SM4 key for an encrypted entry.
/// The scheme depends on the encryption method (PUBG Mobile v13+ / CUE4Parse
/// `PUBGMobileSM4.cs`):
/// | method | key material |
/// |---|---|
/// | 2, 4 (legacy) | `SHA1(lowercase(stem) + SM4_SECRET_2/4)` |
/// | 18 (`LiteSaltSM4`) | `SHA1(lowercase(stem) + SM4_LITE_KEY_SALT)` |
/// | 17 (`SM4`) | `SHA1(global_salt)` or `SHA1(dynamic_salt[key_id])` |
/// | 31..=222 (`SaltSM4`) | `SHA1(lowercase(stem) + static_salt[method - 31] + method)` |
/// Only the first 16 bytes of the SHA1 digest are used as the SM4 key.
pub fn derive_sm4_key(
    stem: &str,
    encryption_method: u32,
    encryption_key_id: u32,
) -> Result<[u8; 16]> {
    use crate::constants::{EM_SM4, EM_SM4_LITE, SALT_SM4_MAX, SALT_SM4_MIN};

    let material = match encryption_method {
        crate::constants::EM_SM4_2 => {
            format!("{}{}", stem.to_lowercase(), SM4_SECRET_2)
        }
        crate::constants::EM_SM4_4 => {
            format!("{}{}", stem.to_lowercase(), SM4_SECRET_4)
        }
        EM_SM4_LITE => format!("{}{}", stem.to_lowercase(), SM4_LITE_KEY_SALT),
        EM_SM4 => {
            let salt = if encryption_key_id & 0xFF00_0000 == 0x0100_0000 {
                let index = encryption_key_id & 0x00FF_FFFF;
                DYNAMIC_KEY_SALTS
                    .iter()
                    .find(|(candidate, _)| *candidate == index)
                    .map(|(_, salt)| *salt)
                    .ok_or(Error::MissingDynamicKey { index })?
            } else {
                SM4_GLOBAL_KEY_SALT
            };
            salt.to_string()
        }
        SALT_SM4_MIN..=SALT_SM4_MAX => {
            let index = (encryption_method - SALT_SM4_MIN) as usize;
            let salt = STATIC_PATH_KEY_SALTS
                .get(index)
                .ok_or(Error::MissingStaticKey {
                    index: index as u32,
                    method: encryption_method,
                })?;
            format!("{}{}{}", stem.to_lowercase(), salt, encryption_method)
        }
        other => return Err(Error::UnsupportedEncryption { method: other }),
    };
    let digest = sha1(material.as_bytes());
    let mut key = [0u8; 16];
    key.copy_from_slice(&digest[..16]);
    Ok(key)
}

/// AES-256-CBC decrypt + PKCS#7 unpad (used for the PAK index).
pub fn aes256_cbc_decrypt(key: &[u8; 32], iv: &[u8], ciphertext: &[u8]) -> Result<Vec<u8>> {
    if ciphertext.is_empty() || !ciphertext.len().is_multiple_of(AES_BLOCK_SIZE) {
        return Err(Error::Crypto(format!(
            "AES-CBC ciphertext length {} is not a non-zero multiple of {}",
            ciphertext.len(),
            AES_BLOCK_SIZE
        )));
    }
    if iv.len() < AES_BLOCK_SIZE {
        return Err(Error::Crypto(format!(
            "AES-CBC IV is only {} bytes",
            iv.len()
        )));
    }

    let cipher = Aes256::new(GenericArray::from_slice(key));
    let mut buffer = ciphertext.to_vec();
    let mut previous = [0u8; AES_BLOCK_SIZE];
    previous.copy_from_slice(&iv[..AES_BLOCK_SIZE]);

    for chunk in buffer.as_chunks_mut::<AES_BLOCK_SIZE>().0 {
        let mut cipher_block = [0u8; AES_BLOCK_SIZE];
        cipher_block.copy_from_slice(chunk);
        let block = GenericArray::from_mut_slice(chunk);
        cipher.decrypt_block(block);
        for i in 0..AES_BLOCK_SIZE {
            chunk[i] ^= previous[i];
        }
        previous = cipher_block;
    }

    pkcs7_unpad(buffer)
}

/// AES-256-CBC encrypt with PKCS#7 padding.
pub fn aes256_cbc_encrypt(key: &[u8; 32], iv: &[u8], plaintext: &[u8]) -> Result<Vec<u8>> {
    if iv.len() < AES_BLOCK_SIZE {
        return Err(Error::Crypto(format!(
            "AES-CBC IV is only {} bytes",
            iv.len()
        )));
    }
    let mut buffer = pkcs7_pad(plaintext);

    let cipher = Aes256::new(GenericArray::from_slice(key));
    let mut previous = [0u8; AES_BLOCK_SIZE];
    previous.copy_from_slice(&iv[..AES_BLOCK_SIZE]);

    for chunk in buffer.as_chunks_mut::<AES_BLOCK_SIZE>().0 {
        for i in 0..AES_BLOCK_SIZE {
            chunk[i] ^= previous[i];
        }
        let block = GenericArray::from_mut_slice(chunk);
        cipher.encrypt_block(block);
        previous.copy_from_slice(chunk);
    }
    Ok(buffer)
}

fn pkcs7_pad(data: &[u8]) -> Vec<u8> {
    let padding = AES_BLOCK_SIZE - data.len() % AES_BLOCK_SIZE;
    let mut out = Vec::with_capacity(data.len() + padding);
    out.extend_from_slice(data);
    out.resize(out.len() + padding, padding as u8);
    out
}

fn pkcs7_unpad(mut data: Vec<u8>) -> Result<Vec<u8>> {
    let last = *data
        .last()
        .ok_or_else(|| Error::Crypto("AES-CBC: empty plaintext".into()))? as usize;
    if last == 0 || last > AES_BLOCK_SIZE {
        return Err(Error::Crypto(format!(
            "AES-CBC: invalid PKCS#7 padding byte {last}"
        )));
    }
    if data.len() < last
        || !data[data.len() - last..]
            .iter()
            .all(|&b| b as usize == last)
    {
        return Err(Error::Crypto("AES-CBC: corrupted PKCS#7 padding".into()));
    }
    data.truncate(data.len() - last);
    Ok(data)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hashhash_repeats_digest() {
        let digest = sha1(b"abc");
        let out = hashhash(b"abc", 45);
        assert_eq!(out.len(), 45);
        assert_eq!(&out[..20], &digest);
        assert_eq!(&out[20..40], &digest);
        assert_eq!(&out[40..], &digest[..5]);
        assert!(hashhash(b"abc", 0).is_empty());
    }

    #[test]
    fn meowmeow_roundtrip() {
        // Build a valid payload the way the format masker does.
        let payload = b"0123456789abcdef0123456789abcdef";
        let mut inner = Vec::new();
        inner.extend_from_slice(&sha1(&[0u8; 20]));
        inner.push(1);
        inner.extend_from_slice(payload);
        let x1_plain = [0x42u8; 20];
        let raw_x2 = xor(&inner, &hashhash(&x1_plain, inner.len()));
        let raw_x1 = xor(&x1_plain, &hashhash(&raw_x2, 20));
        let mut buffer = vec![0u8];
        buffer.extend_from_slice(&raw_x1);
        buffer.extend_from_slice(&raw_x2);
        assert_eq!(meowmeow(&buffer), payload.to_vec());
        assert!(meowmeow(&[0u8; 42]).is_empty());
        assert!(meowmeow(&[0xABu8; 100]).is_empty());
    }

    fn xor(a: &[u8], b: &[u8]) -> Vec<u8> {
        a.iter().zip(b.iter()).map(|(x, y)| x ^ y).collect()
    }

    #[test]
    fn aes_roundtrip() {
        let key = [7u8; 32];
        let iv = [9u8; 16];
        for len in [0usize, 1, 15, 16, 17, 100] {
            let plain: Vec<u8> = (0..len).map(|i| i as u8).collect();
            let cipher = aes256_cbc_encrypt(&key, &iv, &plain).unwrap();
            assert_eq!(cipher.len() % 16, 0);
            let back = aes256_cbc_decrypt(&key, &iv, &cipher).unwrap();
            assert_eq!(back, plain, "len {len}");
        }
    }

    #[test]
    fn sm4_key_derivation_shape() {
        for method in [2u32, 4, 17, 18, 31, 32, 33, 40, 45, 55] {
            let key = derive_sm4_key("Item", method, 0).unwrap();
            assert_eq!(key.len(), 16);
            // Case-insensitive stem handling.
            assert_eq!(key, derive_sm4_key("item", method, 0).unwrap());
        }
        assert_ne!(
            derive_sm4_key("a", 2, 0).unwrap(),
            derive_sm4_key("b", 2, 0).unwrap()
        );
    }
}
