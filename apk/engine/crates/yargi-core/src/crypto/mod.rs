//! Entry encryption/decryption facade.
//! The entry `encryption_method` field selects the cipher; the key for the SM4
//! family is derived from the file name (and, for method 17, from the entry's
//! encryption key id). Supported methods (PUBG Mobile v11..=v14):
//! | method | cipher |
//! |--------|--------|
//! | 1  | XOR with a constant byte (`EM_SIMPLE1`) |
//! | 16 | rolling-key XOR over u32 words (CUE4Parse: `ChainedXor`) |
//! | 17 | Tencent SM4 with the global key, or a dynamic key from the TCP table |
//! | 18 | Tencent SM4 with the PUBG Lite salt |
//! | 2, 4 | legacy Tencent SM4 with the v11/v12 secrets |
//! | 31..=222 | `SaltSM4`: `SHA1(stem + static_salt[method - 31] + method)` |
//! For legacy SM4 methods the stored blocks are permuted; see
//! [`generate_block_indices`].

pub mod lcg;
pub mod rsa;
pub mod simple;
pub mod sm4;
pub mod zuc;

use crate::constants::*;
use crate::error::{Error, Result};
use crate::format::TencentPakInfo;

pub use lcg::generate_block_indices;
pub use rsa::derive_sm4_key;
pub use sm4::Sm4;
pub use zuc::zuc_keystream;

/// True for the single-byte XOR cipher.
pub fn is_simple1_method(method: u32) -> bool {
    method == EM_SIMPLE1
}

/// True for the rolling-key XOR cipher (method 16, `ChainedXor`).
pub fn is_simple2_method(method: u32) -> bool {
    method == EM_SIMPLE2
}

/// True when the method belongs to the SM4 block-cipher family.
pub fn is_sm4_family(method: u32) -> bool {
    matches!(method, EM_SM4_2 | EM_SM4_4 | EM_SM4 | EM_SM4_LITE) || is_salt_sm4(method)
}

/// True for the `SaltSM4` methods (31..=222).
pub fn is_salt_sm4(method: u32) -> bool {
    (SALT_SM4_MIN..=SALT_SM4_MAX).contains(&method)
}

/// True when stored blocks of this method are permuted (legacy SM4 layout).
pub fn uses_block_permutation(method: u32) -> bool {
    lcg::uses_block_permutation(method)
}

/// True when the cipher operates on 16-byte blocks and reads must be aligned up.
pub fn requires_block_alignment(method: u32) -> bool {
    is_simple2_method(method) || is_sm4_family(method) || uses_block_permutation(method)
}

/// True when this build can attempt to decrypt the method.
/// Method 17 may still fail at key-derivation time when it references a dynamic
/// key that is not part of the public table.
pub fn is_supported_encryption(method: u32) -> bool {
    is_simple1_method(method) || requires_block_alignment(method)
}

/// Stored size needed for `n` plaintext bytes under the given method.
/// Block ciphers round up to 16 bytes; `EM_SIMPLE1` does not change the size.
pub fn align_encrypted_content_size(n: u64, encryption_method: u32) -> u64 {
    if requires_block_alignment(encryption_method) {
        crate::util::align_up(n, sm4::BLOCK_SIZE as u64)
    } else {
        n
    }
}

/// Decrypt one stored payload.
/// `stem` is the file name without its extension (lowercased when deriving a
/// path-based key); `encryption_key_id` comes from the entry and selects a
/// dynamic key for method 17 (`0` otherwise).
pub fn decrypt_block(
    ciphertext: &[u8],
    stem: &str,
    encryption_method: u32,
    encryption_key_id: u32,
) -> Result<Vec<u8>> {
    match encryption_method {
        method if is_simple1_method(method) => Ok(simple::xor_simple1(ciphertext)),
        method if is_simple2_method(method) => simple::decrypt_simple2(ciphertext),
        method if is_sm4_family(method) => {
            if !ciphertext.len().is_multiple_of(sm4::BLOCK_SIZE) {
                return Err(Error::Crypto(format!(
                    "SM4 ciphertext length {} is not a multiple of {}",
                    ciphertext.len(),
                    sm4::BLOCK_SIZE
                )));
            }
            let key = derive_sm4_key(stem, method, encryption_key_id)?;
            let cipher = Sm4::new(&key);
            Ok(cipher.decrypt_blocks(ciphertext))
        }
        other => Err(Error::UnsupportedEncryption { method: other }),
    }
}

/// Encrypt one payload (only the block cipher adds padding, up to 16 bytes).
pub fn encrypt_block(
    plaintext: &[u8],
    stem: &str,
    encryption_method: u32,
    encryption_key_id: u32,
) -> Result<Vec<u8>> {
    match encryption_method {
        method if is_simple1_method(method) => Ok(simple::xor_simple1(plaintext)),
        method if is_simple2_method(method) => Ok(simple::encrypt_simple2(plaintext)),
        method if is_sm4_family(method) => {
            let key = derive_sm4_key(stem, method, encryption_key_id)?;
            let cipher = Sm4::new(&key);
            let padded = crate::util::pad_to_n(plaintext, sm4::BLOCK_SIZE);
            Ok(cipher.encrypt_blocks(&padded))
        }
        other => Err(Error::UnsupportedEncryption { method: other }),
    }
}

/// Build the SM4 cipher for an entry (avoids re-deriving the key per block).
pub fn sm4_cipher_for(stem: &str, encryption_method: u32, encryption_key_id: u32) -> Result<Sm4> {
    let key = derive_sm4_key(stem, encryption_method, encryption_key_id)?;
    Ok(Sm4::new(&key))
}

/// Decrypt the PAK index block using the footer metadata.
pub fn decrypt_index(ciphertext: &[u8], info: &TencentPakInfo) -> Result<Vec<u8>> {
    if info.version() > 7 {
        let key = rsa::rsa_extract(&info.packed_key, &RSA_MOD_1);
        let iv = rsa::rsa_extract(&info.packed_iv, &RSA_MOD_1);
        if key.len() != 32 || iv.len() != 32 {
            return Err(Error::Crypto(format!(
                "RSA unwrap did not yield a 32-byte AES key/IV (key {} bytes, iv {} bytes)",
                key.len(),
                iv.len()
            )));
        }
        let mut key_array = [0u8; 32];
        key_array.copy_from_slice(&key);
        rsa::aes256_cbc_decrypt(&key_array, &iv, ciphertext)
    } else {
        Ok(simple::xor_simple1(ciphertext))
    }
}

/// Obfuscate the index block the way `encrypt_index` does in the reference tool.
/// The repack path never rewrites the index (it patches slots in place), but the
/// function is kept for completeness and tests.
pub fn encrypt_index(plaintext: &[u8], _info: &TencentPakInfo) -> Vec<u8> {
    let keystream = zuc_keystream();
    let mut key = Vec::with_capacity(20);
    for word in keystream[4..9].iter() {
        key.extend_from_slice(&word.to_le_bytes());
    }
    let mut input = plaintext.to_vec();
    if input.len() < key.len() {
        input.resize(key.len(), 0);
    } else if input.len() > key.len() {
        let repeats = input.len() / key.len() + 1;
        let mut expanded = Vec::with_capacity(key.len() * repeats);
        for _ in 0..repeats {
            expanded.extend_from_slice(&key);
        }
        expanded.truncate(input.len());
        key = expanded;
    }
    input.iter().zip(key.iter()).map(|(a, b)| a ^ b).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn method_classification() {
        assert!(is_simple1_method(1));
        assert!(is_simple2_method(16));
        for method in [2u32, 4, 17, 18, 31, 32, 33, 40, 55, 222] {
            assert!(is_sm4_family(method), "{method}");
        }
        for method in [0u32, 1, 3, 16, 19, 30] {
            assert!(!is_sm4_family(method), "{method}");
        }
        assert!(is_supported_encryption(1));
        assert!(is_supported_encryption(17));
        assert!(!is_supported_encryption(19));
    }

    #[test]
    fn permutation_predicate_matches_legacy_rule() {
        for method in [2u32, 4, 32, 33, 55, 222] {
            assert!(uses_block_permutation(method), "{method}");
        }
        for method in [0u32, 1, 16, 17, 18, 31] {
            assert!(!uses_block_permutation(method), "{method}");
        }
    }

    #[test]
    fn alignment() {
        assert_eq!(align_encrypted_content_size(7, 0), 7);
        assert_eq!(align_encrypted_content_size(7, 1), 7);
        assert_eq!(align_encrypted_content_size(7, 16), 16);
        assert_eq!(align_encrypted_content_size(7, 4), 16);
        assert_eq!(align_encrypted_content_size(7, 17), 16);
        assert_eq!(align_encrypted_content_size(7, 55), 16);
        assert_eq!(align_encrypted_content_size(16, 4), 16);
    }

    #[test]
    fn simple_roundtrip_via_facade() {
        let data = b"payload";
        for method in [1u32, 16] {
            let encrypted = encrypt_block(data, "file", method, 0).unwrap();
            let decrypted = decrypt_block(&encrypted, "file", method, 0).unwrap();
            assert_eq!(&decrypted[..data.len()], data);
        }
    }

    #[test]
    fn sm4_roundtrip_via_facade() {
        for method in [2u32, 4, 17, 18, 32, 33, 40, 55] {
            let data = (0..100u8).collect::<Vec<_>>();
            let encrypted = encrypt_block(&data, "item", method, 0).unwrap();
            assert_eq!(encrypted.len() % 16, 0);
            let decrypted = decrypt_block(&encrypted, "item", method, 0).unwrap();
            assert_eq!(&decrypted[..data.len()], &data[..]);
        }
    }

    #[test]
    fn salt_key_formula_matches_real_v14_sample() {
        // SHA1("basegame" + STATIC_PATH_KEY_SALTS[24] + "55")[:16], verified
        // against a real PUBG Mobile v14 archive (Engine/Config/BaseGame.ini).
        let key = derive_sm4_key("basegame", 55, 0).unwrap();
        assert_eq!(
            crate::util::hex_encode(&key),
            "98ace2a3e7520b359c072ef44d76b180"
        );
        // Same formula but through the alias list index (index 24).
        let direct =
            crate::crypto::rsa::sha1(format!("basegame{}55", STATIC_PATH_KEY_SALTS[24]).as_bytes());
        assert_eq!(key[..], direct[..16]);
    }

    #[test]
    fn unknown_dynamic_key_is_reported() {
        let error = derive_sm4_key("file", 17, 0x0100_0032).unwrap_err();
        assert!(error.to_string().contains("dynamic encryption key 50"));
        // Known dynamic key (index 0) derives a key.
        assert!(derive_sm4_key("file", 17, 0x0100_0000).is_ok());
        // Global key (no dynamic marker).
        assert!(derive_sm4_key("file", 17, 0xFFFF_FFFF).is_ok());
    }
}
