//! SM4 block cipher with Tencent's custom S-box, FK and CK tables.
//! Used for the `EM_SM4_*` entry encryption methods, keyed with
//! `SHA1(stem + secret)[..16]`.

use crate::constants::{SM4_CK, SM4_FK, SM4_S_BOX};

/// Key size in bytes.
pub const KEY_SIZE: usize = 16;
/// Block size in bytes.
pub const BLOCK_SIZE: usize = 16;

#[inline]
fn rol(x: u32, n: u32) -> u32 {
    x.rotate_left(n)
}

#[inline]
fn bs(x: u32) -> u32 {
    ((SM4_S_BOX[((x >> 24) & 0xFF) as usize] as u32) << 24)
        | ((SM4_S_BOX[((x >> 16) & 0xFF) as usize] as u32) << 16)
        | ((SM4_S_BOX[((x >> 8) & 0xFF) as usize] as u32) << 8)
        | (SM4_S_BOX[(x & 0xFF) as usize] as u32)
}

#[inline]
fn t0(x: u32) -> u32 {
    let x = bs(x);
    x ^ rol(x, 2) ^ rol(x, 10) ^ rol(x, 18) ^ rol(x, 24)
}

#[inline]
fn t1(x: u32) -> u32 {
    let x = bs(x);
    x ^ rol(x, 13) ^ rol(x, 23)
}

/// SM4 cipher instance (one per derived key).
#[derive(Debug, Clone)]
pub struct Sm4 {
    round_keys: [u32; 32],
}

impl Sm4 {
    /// Create a cipher instance for a 16-byte key.
    pub fn new(key: &[u8; KEY_SIZE]) -> Self {
        let mut round_keys = [0u32; 32];
        let mut k0 = u32::from_be_bytes([key[0], key[1], key[2], key[3]]) ^ SM4_FK[0];
        let mut k1 = u32::from_be_bytes([key[4], key[5], key[6], key[7]]) ^ SM4_FK[1];
        let mut k2 = u32::from_be_bytes([key[8], key[9], key[10], key[11]]) ^ SM4_FK[2];
        let mut k3 = u32::from_be_bytes([key[12], key[13], key[14], key[15]]) ^ SM4_FK[3];

        for i in (0..32).step_by(4) {
            k0 ^= t1(k1 ^ k2 ^ k3 ^ SM4_CK[i]);
            round_keys[i] = k0;
            k1 ^= t1(k2 ^ k3 ^ k0 ^ SM4_CK[i + 1]);
            round_keys[i + 1] = k1;
            k2 ^= t1(k3 ^ k0 ^ k1 ^ SM4_CK[i + 2]);
            round_keys[i + 2] = k2;
            k3 ^= t1(k0 ^ k1 ^ k2 ^ SM4_CK[i + 3]);
            round_keys[i + 3] = k3;
        }

        Sm4 { round_keys }
    }

    /// Encrypt one 16-byte block.
    pub fn encrypt_block(&self, block: &[u8; BLOCK_SIZE]) -> [u8; BLOCK_SIZE] {
        let rk = &self.round_keys;
        let mut x0 = u32::from_be_bytes([block[0], block[1], block[2], block[3]]);
        let mut x1 = u32::from_be_bytes([block[4], block[5], block[6], block[7]]);
        let mut x2 = u32::from_be_bytes([block[8], block[9], block[10], block[11]]);
        let mut x3 = u32::from_be_bytes([block[12], block[13], block[14], block[15]]);

        for i in (0..32).step_by(4) {
            x0 ^= t0(x1 ^ x2 ^ x3 ^ rk[i]);
            x1 ^= t0(x2 ^ x3 ^ x0 ^ rk[i + 1]);
            x2 ^= t0(x3 ^ x0 ^ x1 ^ rk[i + 2]);
            x3 ^= t0(x0 ^ x1 ^ x2 ^ rk[i + 3]);
        }

        let mut out = [0u8; BLOCK_SIZE];
        out[0..4].copy_from_slice(&x3.to_be_bytes());
        out[4..8].copy_from_slice(&x2.to_be_bytes());
        out[8..12].copy_from_slice(&x1.to_be_bytes());
        out[12..16].copy_from_slice(&x0.to_be_bytes());
        out
    }

    /// Decrypt one 16-byte block.
    pub fn decrypt_block(&self, block: &[u8; BLOCK_SIZE]) -> [u8; BLOCK_SIZE] {
        let rk = &self.round_keys;
        let mut x0 = u32::from_be_bytes([block[0], block[1], block[2], block[3]]);
        let mut x1 = u32::from_be_bytes([block[4], block[5], block[6], block[7]]);
        let mut x2 = u32::from_be_bytes([block[8], block[9], block[10], block[11]]);
        let mut x3 = u32::from_be_bytes([block[12], block[13], block[14], block[15]]);

        for i in (0..32).step_by(4) {
            x0 ^= t0(x1 ^ x2 ^ x3 ^ rk[31 - i]);
            x1 ^= t0(x2 ^ x3 ^ x0 ^ rk[30 - i]);
            x2 ^= t0(x3 ^ x0 ^ x1 ^ rk[29 - i]);
            x3 ^= t0(x0 ^ x1 ^ x2 ^ rk[28 - i]);
        }

        let mut out = [0u8; BLOCK_SIZE];
        out[0..4].copy_from_slice(&x3.to_be_bytes());
        out[4..8].copy_from_slice(&x2.to_be_bytes());
        out[8..12].copy_from_slice(&x1.to_be_bytes());
        out[12..16].copy_from_slice(&x0.to_be_bytes());
        out
    }

    /// Encrypt a buffer whose length is a multiple of 16.
    pub fn encrypt_blocks(&self, data: &[u8]) -> Vec<u8> {
        debug_assert_eq!(data.len() % BLOCK_SIZE, 0);
        let mut out = Vec::with_capacity(data.len());
        for chunk in data.as_chunks::<BLOCK_SIZE>().0 {
            let mut block = [0u8; BLOCK_SIZE];
            block.copy_from_slice(chunk);
            out.extend_from_slice(&self.encrypt_block(&block));
        }
        out
    }

    /// Decrypt a buffer whose length is a multiple of 16.
    pub fn decrypt_blocks(&self, data: &[u8]) -> Vec<u8> {
        debug_assert_eq!(data.len() % BLOCK_SIZE, 0);
        let mut out = Vec::with_capacity(data.len());
        for chunk in data.as_chunks::<BLOCK_SIZE>().0 {
            let mut block = [0u8; BLOCK_SIZE];
            block.copy_from_slice(chunk);
            out.extend_from_slice(&self.decrypt_block(&block));
        }
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn zero_key() -> [u8; 16] {
        [0u8; 16]
    }

    #[test]
    fn roundtrip_blocks() {
        let cipher = Sm4::new(&zero_key());
        for seed in 0u8..8 {
            let mut block = [0u8; 16];
            for (i, b) in block.iter_mut().enumerate() {
                *b = seed.wrapping_mul(31).wrapping_add(i as u8);
            }
            let encrypted = cipher.encrypt_block(&block);
            assert_ne!(encrypted, block);
            assert_eq!(cipher.decrypt_block(&encrypted), block);
        }
    }

    #[test]
    fn encrypt_decrypt_buffers() {
        let cipher = Sm4::new(&[7u8; 16]);
        let data: Vec<u8> = (0..64u8).collect();
        let enc = cipher.encrypt_blocks(&data);
        assert_eq!(enc.len(), data.len());
        assert_eq!(cipher.decrypt_blocks(&enc), data);
    }
}
