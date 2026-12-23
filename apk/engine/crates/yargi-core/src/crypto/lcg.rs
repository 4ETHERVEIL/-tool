//! The 32-bit LCG used to derive the block permutation for SM4-encrypted entries.

/// Minimal reimplementation of the reference Python `_LCG` class.
/// All arithmetic follows the original signed 32-bit wrapping semantics.
#[derive(Debug, Clone)]
pub struct Lcg {
    state: i32,
}

impl Lcg {
    /// Create a generator with the given seed.
    pub fn new(seed: i32) -> Self {
        Lcg { state: seed }
    }

    /// Produce the next pseudo-random word.
    #[allow(clippy::should_implement_trait)]
    pub fn next(&mut self) -> i32 {
        let x1 = wrap(self.state as i64 * 1_103_515_245);
        self.state = wrap(x1 as i64 + 12345);
        let x2 = if self.state < 0 {
            wrap(x1 as i64 + 77880)
        } else {
            self.state
        };
        // Python: (x2 >> 16 & 0xFFFFFFFF) % 32767
        let shifted = (x2 >> 16) as i64;
        let masked = shifted & 0xFFFF_FFFF;
        (masked % 32767) as i32
    }
}

/// Python's `wrap()`: reduce into the signed 32-bit range, keeping the sign bit.
fn wrap(value: i64) -> i32 {
    let unsigned = (value as u64) & 0xFFFF_FFFF;
    if unsigned & 0x8000_0000 == 0 {
        unsigned as i32
    } else {
        (unsigned.wrapping_add(0x8000_0000) & 0xFFFF_FFFF).wrapping_sub(0x8000_0000) as i32
    }
}

/// True when stored blocks of this encryption method are permuted.
/// This is the legacy v11/v12 rule from the reference tool: SM4 methods 2, 4 and
/// everything with the high bits set (32..=222). Methods 16/17/18 are stored in
/// logical order.
pub fn uses_block_permutation(encryption_method: u32) -> bool {
    encryption_method == crate::constants::EM_SM4_2
        || encryption_method == crate::constants::EM_SM4_4
        || encryption_method & crate::constants::EM_SM4_NEW_MASK != 0
}

/// Map logical block indices to stored block indices.
/// For SM4-family encryption the reference implementation shuffles the blocks
/// with an LCG permutation and then stores the inverse mapping. Extracting or
/// repacking without applying this mapping produces a corrupt file.
pub fn generate_block_indices(n: usize, encryption_method: u32) -> Vec<usize> {
    if n == 0 {
        return Vec::new();
    }
    if !uses_block_permutation(encryption_method) {
        return (0..n).collect();
    }

    let mut permutation: Vec<usize> = Vec::with_capacity(n);
    let mut lcg = Lcg::new(n as i32);
    while permutation.len() != n {
        let x = lcg.next().rem_euclid(n as i32) as usize;
        if !permutation.contains(&x) {
            permutation.push(x);
        }
    }

    let mut inverse = vec![0usize; n];
    for (i, &x) in permutation.iter().enumerate() {
        inverse[x] = i;
    }
    inverse
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn wrap_matches_python() {
        assert_eq!(wrap(0), 0);
        assert_eq!(wrap(1), 1);
        assert_eq!(wrap(-1), -1);
        assert_eq!(wrap(0x7FFF_FFFF), 0x7FFF_FFFF);
        assert_eq!(wrap(0x8000_0000), i32::MIN);
        assert_eq!(wrap(0xFFFF_FFFF), -1);
        assert_eq!(wrap(0x1_0000_0000), 0);
    }

    #[test]
    fn identity_for_plain_methods() {
        for method in [0, 1, 16, 17, 18, 31] {
            assert_eq!(generate_block_indices(5, method), vec![0, 1, 2, 3, 4]);
        }
    }

    #[test]
    fn permutation_is_bijective() {
        for n in 1..=40usize {
            for method in [2u32, 4, 32, 33, 40, 55] {
                let perm = generate_block_indices(n, method);
                assert_eq!(perm.len(), n);
                let mut sorted = perm.clone();
                sorted.sort_unstable();
                assert_eq!(sorted, (0..n).collect::<Vec<_>>(), "n={n} method={method}");
            }
        }
    }

    #[test]
    fn permutation_matches_reference_small_cases() {
        // Values cross-checked against the reference Python implementation.
        assert_eq!(generate_block_indices(2, 55), vec![0, 1]);
        assert_eq!(generate_block_indices(4, 55), vec![3, 0, 1, 2]);
        assert_eq!(generate_block_indices(5, 55), vec![0, 1, 2, 3, 4]);
    }
}
