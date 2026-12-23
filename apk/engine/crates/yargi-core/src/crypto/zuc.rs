//! ZUC-128 stream cipher (as implemented by `gmalg`, used to obfuscate the PAK
//! footer).
//! Only the keystream generator is needed: the PAK footer is XOR-ed with the
//! first sixteen 32-bit words produced with the fixed `ZUC_KEY`/`ZUC_IV` pair.

use crate::constants::{ZUC_D, ZUC_IV, ZUC_KEY, ZUC_KEYSTREAM_WORDS, ZUC_S0, ZUC_S1};

/// ZUC-128 keystream generator.
/// The reference implementation keeps a 16-word LFSR and two 32-bit state
/// registers; we use a ring buffer for the LFSR to avoid per-word reallocation.
#[derive(Debug, Clone)]
pub struct Zuc {
    /// Ring buffer holding the 16 LFSR words; `head` points at logical word 0.
    lfsr: [u32; 16],
    head: usize,
    r1: u32,
    r2: u32,
}

#[inline]
fn bs(x: u32) -> u32 {
    ((ZUC_S0[((x >> 24) & 0xFF) as usize] as u32) << 24)
        | ((ZUC_S1[((x >> 16) & 0xFF) as usize] as u32) << 16)
        | ((ZUC_S0[((x >> 8) & 0xFF) as usize] as u32) << 8)
        | (ZUC_S1[(x & 0xFF) as usize] as u32)
}

#[inline]
fn l1(x: u32) -> u32 {
    x ^ x.rotate_left(2) ^ x.rotate_left(10) ^ x.rotate_left(18) ^ x.rotate_left(24)
}

#[inline]
fn l2(x: u32) -> u32 {
    x ^ x.rotate_left(8) ^ x.rotate_left(14) ^ x.rotate_left(22) ^ x.rotate_left(30)
}

impl Zuc {
    /// Create a ZUC-128 instance for a 16 byte key and 16 byte IV.
    /// The first keystream word is discarded during initialisation, matching
    /// the reference implementation.
    pub fn new(key: &[u8; 16], iv: &[u8; 16]) -> Self {
        let mut this = Zuc {
            lfsr: [0u32; 16],
            head: 0,
            r1: 0,
            r2: 0,
        };
        for i in 0..16 {
            this.lfsr[i] = ((key[i] as u32) << 23) | ((ZUC_D[i]) << 8) | (iv[i] as u32);
        }
        for _ in 0..32 {
            let x0 = this.word(15) >> 15 << 16 | (this.word(14) & 0xFFFF);
            let x1 = ((this.word(11) & 0xFFFF) << 16) | (this.word(9) >> 15);
            let x2 = ((this.word(7) & 0xFFFF) << 16) | (this.word(5) >> 15);
            let w = this.f(x0, x1, x2);
            this.lfsr_work(w >> 1);
        }
        // Discard the first word.
        let _ = this.generate_word();
        this
    }

    #[inline]
    fn word(&self, index: usize) -> u32 {
        self.lfsr[(self.head + index) & 15]
    }

    #[inline]
    fn set_word(&mut self, index: usize, value: u32) {
        self.lfsr[(self.head + index) & 15] = value;
    }

    #[inline]
    fn lfsr_work(&mut self, u: u32) {
        // The reference computes this sum with arbitrary precision and reduces
        // modulo 2^31-1; a u64 accumulator is wide enough (five 31-bit terms
        // shifted by at most 21 bits plus a 32-bit input).
        let sum = ((self.word(15) as u64) << 15)
            + ((self.word(13) as u64) << 17)
            + ((self.word(10) as u64) << 21)
            + ((self.word(4) as u64) << 20)
            + ((self.word(0) as u64) << 8)
            + (self.word(0) as u64)
            + (u as u64);
        let reduced = sum % 0x7FFF_FFFF;
        let value = if reduced == 0 {
            0x7FFF_FFFF
        } else {
            reduced as u32
        };
        // Overwrite logical word 0 and advance the ring.
        self.set_word(0, value);
        self.head = (self.head + 1) & 15;
    }

    #[inline]
    fn f(&mut self, x0: u32, x1: u32, x2: u32) -> u32 {
        let w = (x0 ^ self.r1).wrapping_add(self.r2);
        let w1 = self.r1.wrapping_add(x1);
        let w2 = self.r2 ^ x2;
        self.r1 = bs(l1(((w1 & 0xFFFF) << 16) ^ (w2 >> 16)));
        self.r2 = bs(l2(((w2 & 0xFFFF) << 16) ^ (w1 >> 16)));
        w
    }

    /// Produce the next 32-bit keystream word.
    pub fn generate_word(&mut self) -> u32 {
        let x0 = self.word(15) >> 15 << 16 | (self.word(14) & 0xFFFF);
        let x1 = ((self.word(11) & 0xFFFF) << 16) | (self.word(9) >> 15);
        let x2 = ((self.word(7) & 0xFFFF) << 16) | (self.word(5) >> 15);
        let x3 = ((self.word(2) & 0xFFFF) << 16) | (self.word(0) >> 15);
        let z = self.f(x0, x1, x2) ^ x3;
        self.lfsr_work(0);
        z
    }

    /// Produce `n` keystream words.
    pub fn generate_words<const N: usize>(&mut self) -> [u32; N] {
        let mut out = [0u32; N];
        for slot in out.iter_mut() {
            *slot = self.generate_word();
        }
        out
    }
}

/// The sixteen footer keystream words for the fixed key/IV pair.
pub fn zuc_keystream() -> [u32; ZUC_KEYSTREAM_WORDS] {
    Zuc::new(&ZUC_KEY, &ZUC_IV).generate_words::<ZUC_KEYSTREAM_WORDS>()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keystream_is_deterministic() {
        let a = zuc_keystream();
        let b = zuc_keystream();
        assert_eq!(a, b);
        // The constants are fixed: a regression here means the port drifted.
        assert_eq!(a[0], 0xA6D1_7AB4);
    }

    #[test]
    fn different_iv_changes_stream() {
        let a = Zuc::new(&ZUC_KEY, &ZUC_IV).generate_words::<4>();
        let mut iv = ZUC_IV;
        iv[0] ^= 1;
        let b = Zuc::new(&ZUC_KEY, &iv).generate_words::<4>();
        assert_ne!(a, b);
    }
}
