//! Conversions between the 32 bits an index, a count or an offset is stored in and the `usize`
//! that slices take.

/// Lossless: no host of the compiler has a `usize` narrower than 32 bits.
pub const fn to_usize(index: u32) -> usize {
    index as usize
}

/// A length as a count of rows or bytes, which is also the index of the next one. Every container
/// of the compiler is bounded below 4 GiB, so a longer one is a broken bound of the caller's.
pub fn from_usize(len: usize) -> u32 {
    u32::try_from(len).expect("a count fits in 32 bits")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn both_ends_round_trip() {
        assert_eq!(to_usize(0), 0);
        assert_eq!(from_usize(to_usize(u32::MAX)), u32::MAX);
    }

    #[test]
    #[cfg(target_pointer_width = "64")]
    #[should_panic(expected = "a count fits in 32 bits")]
    fn a_length_past_32_bits_is_refused() {
        from_usize(to_usize(u32::MAX) + 1);
    }
}
