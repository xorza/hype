use core::hash::{Hash, Hasher};

/// rustc's Fx hash: fast, and no defence against chosen keys, which a compiler's tables do not
/// need. No table iterates in its order, so nothing the compiler prints depends on it.
#[derive(Debug, Default, Clone, Copy)]
pub(crate) struct FxHasher {
    hash: u64,
}

impl FxHasher {
    const SEED: u64 = 0x51_7c_c1_b7_27_22_0a_95;

    const fn add(&mut self, word: u64) {
        self.hash = (self.hash.rotate_left(5) ^ word).wrapping_mul(Self::SEED);
    }
}

impl Hasher for FxHasher {
    /// Eight bytes a word, little-endian, the last word padded with zeros.
    fn write(&mut self, bytes: &[u8]) {
        let (words, rest) = bytes.as_chunks::<8>();
        for &word in words {
            self.add(u64::from_le_bytes(word));
        }
        if !rest.is_empty() {
            let mut word = [0; 8];
            word[..rest.len()].copy_from_slice(rest);
            self.add(u64::from_le_bytes(word));
        }
    }

    fn write_u8(&mut self, n: u8) {
        self.add(u64::from(n));
    }

    fn write_u16(&mut self, n: u16) {
        self.add(u64::from(n));
    }

    fn write_u32(&mut self, n: u32) {
        self.add(u64::from(n));
    }

    fn write_u64(&mut self, n: u64) {
        self.add(n);
    }

    fn write_usize(&mut self, n: usize) {
        // Lossless: no host of the compiler has a `usize` wider than 64 bits.
        self.add(n as u64);
    }

    fn finish(&self) -> u64 {
        self.hash
    }
}

pub(crate) fn hash<T: Hash + ?Sized>(value: &T) -> u64 {
    let mut hasher = FxHasher::default();
    value.hash(&mut hasher);
    hasher.finish()
}

/// The slot a hash starts its probe at, in a table of `slots`, a power of two above one. The high
/// bits: Fx's last step is a multiplication, which mixes upward and leaves the low bits weak.
pub(crate) const fn home(hash: u64, slots: usize) -> usize {
    debug_assert!(slots.is_power_of_two());
    debug_assert!(slots > 1);
    // Fits: the result is below `slots`.
    (hash >> (u64::BITS - slots.trailing_zeros())) as usize
}

#[cfg(test)]
mod tests {
    use super::*;

    const SEED: u64 = FxHasher::SEED;

    fn step(hash: u64, word: u64) -> u64 {
        (hash.rotate_left(5) ^ word).wrapping_mul(SEED)
    }

    #[test]
    fn one_word_is_one_step() {
        // From zero: (0 rotl 5 ^ 1) * SEED = SEED.
        let mut hasher = FxHasher::default();
        hasher.write_u64(1);
        assert_eq!(hasher.finish(), 0x51_7c_c1_b7_27_22_0a_95);

        // A second word: (SEED rotl 5 ^ 2) * SEED mod 2^64.
        //   SEED rotl 5      = 0x2f_98_36_e4_e4_41_52_aa
        //   ^ 2              = 0x2f_98_36_e4_e4_41_52_a8
        //   * SEED mod 2^64  = 0x6a_4b_e6_7f_f9_8f_ab_c8
        hasher.write_u64(2);
        assert_eq!(SEED.rotate_left(5), 0x2f_98_36_e4_e4_41_52_aa);
        assert_eq!(hasher.finish(), 0x6a_4b_e6_7f_f9_8f_ab_c8);
    }

    #[test]
    fn every_width_hashes_as_its_value() {
        let expected = step(0, 0xab);
        let mut hashers = [FxHasher::default(); 5];
        hashers[0].write_u8(0xab);
        hashers[1].write_u16(0xab);
        hashers[2].write_u32(0xab);
        hashers[3].write_u64(0xab);
        hashers[4].write_usize(0xab);
        for hasher in hashers {
            assert_eq!(hasher.finish(), expected);
        }
    }

    #[test]
    fn bytes_are_little_endian_words_with_a_padded_tail() {
        let mut hasher = FxHasher::default();
        hasher.write(&[]);
        assert_eq!(hasher.finish(), 0);

        let mut hasher = FxHasher::default();
        hasher.write(&[1, 2, 3, 4, 5, 6, 7, 8]);
        assert_eq!(hasher.finish(), step(0, 0x08_07_06_05_04_03_02_01));

        // Eleven bytes: one whole word, then three bytes padded to a word.
        let mut hasher = FxHasher::default();
        hasher.write(&[1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11]);
        assert_eq!(
            hasher.finish(),
            step(step(0, 0x08_07_06_05_04_03_02_01), 0x0b_0a_09)
        );
    }

    #[test]
    fn home_is_the_high_bits() {
        assert_eq!(home(0, 8), 0);
        assert_eq!(home(u64::MAX, 8), 7);
        // The top three bits of 0b101… are 5.
        assert_eq!(home(0b101 << 61, 8), 5);
        assert_eq!(home(0b101 << 61, 2), 1);
        assert_eq!(home(u64::MAX, 1 << 20), (1 << 20) - 1);
    }
}
