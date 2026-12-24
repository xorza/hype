use core::ops::Range;

use syntax::{FloatType, IntType, Signedness};

/// The bits, doubled so that the sign is gone, of each finite `f64` that is an infinity as the `f32`
/// nearest it. The first is 2^128 - 2^103, halfway from the largest `f32` to what would follow it.
pub(crate) const PAST_F32: Range<u64> = 0x8fdf_ffff_e000_0000..0xffe0_0000_0000_0000;

/// Between which floats lies each one that is an integer of a type with its fraction dropped.
/// A bound is the bits of a float of the type converted from, which holds it exactly.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct FloatBounds {
    pub(crate) least: Least,
    /// The first float past the integers.
    pub(crate) end: u64,
}

/// The bound below.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Least {
    /// The least float that converts.
    Included(u64),
    /// The greatest that does not.
    Excluded(u64),
}

impl FloatBounds {
    pub(crate) fn new(from: FloatType, to: IntType) -> Self {
        let width = i32::from(to.bits());
        match to.signedness() {
            // One below the least integer, where a float holds it: a float between the two
            // drops to the least.
            Signedness::Signed if width <= Self::precision(from) => Self {
                least: Least::Excluded(Self::bits(from, -Self::power(width - 1) - 1.0)),
                end: Self::pow2(from, width - 1),
            },
            // Where it does not, a float below the least is a whole number below it.
            Signedness::Signed => Self {
                least: Least::Included(Self::bits(from, -Self::power(width - 1))),
                end: Self::pow2(from, width - 1),
            },
            Signedness::Unsigned => Self {
                least: Least::Excluded(Self::bits(from, -1.0)),
                end: Self::pow2(from, width),
            },
        }
    }

    /// The bits of `2^exponent` as a float of the type `ty`, for the exponents of an integer's
    /// width.
    pub(crate) fn pow2(ty: FloatType, exponent: i32) -> u64 {
        Self::bits(ty, Self::power(exponent))
    }

    fn power(exponent: i32) -> f64 {
        debug_assert!((0..=64).contains(&exponent));
        f64::from_bits(u64::try_from(1023 + exponent).expect("a positive exponent") << 52)
    }

    /// The bits of a float's significand, the one before its point among them: the widest
    /// whole numbers it holds all of.
    const fn precision(ty: FloatType) -> i32 {
        match ty {
            FloatType::F32 => 24,
            FloatType::F64 => 53,
        }
    }

    /// The bits of `value` as a float of the type `ty` holds them, which holds it exactly.
    fn bits(ty: FloatType, value: f64) -> u64 {
        match ty {
            FloatType::F32 => {
                #[expect(
                    clippy::cast_possible_truncation,
                    reason = "the bound is a whole number an `f32` holds exactly"
                )]
                let narrow = value as f32;
                debug_assert_eq!(f64::from(narrow), value);
                u64::from(narrow.to_bits())
            }
            FloatType::F64 => value.to_bits(),
        }
    }
}

#[cfg(test)]
mod tests {
    use syntax::BitWidth;

    use super::*;

    #[test]
    fn a_bound_is_a_float_of_the_type_converted_from() {
        let int = |signedness, bits| IntType::Bits {
            signedness,
            width: BitWidth::new(bits).unwrap(),
        };
        let bits_32 = |value: f32| u64::from(value.to_bits());
        // An `i24` has 24 bits, which an `f32` holds all of; of an `i25`'s 25 it holds -2^24
        // and not -2^24 - 1.
        let cases = [
            (
                FloatType::F32,
                int(Signedness::Signed, 24),
                Least::Excluded(bits_32(-8_388_609.0)),
                bits_32(8_388_608.0),
            ),
            (
                FloatType::F32,
                int(Signedness::Signed, 25),
                Least::Included(bits_32(-16_777_216.0)),
                bits_32(16_777_216.0),
            ),
            (
                FloatType::F64,
                int(Signedness::Signed, 25),
                Least::Excluded((-16_777_217.0_f64).to_bits()),
                16_777_216.0_f64.to_bits(),
            ),
            (
                FloatType::F64,
                int(Signedness::Unsigned, 64),
                Least::Excluded((-1.0_f64).to_bits()),
                // 2^64, whose exponent is held 1023 above it.
                (1023 + 64) << 52,
            ),
            (
                FloatType::F32,
                int(Signedness::Unsigned, 8),
                Least::Excluded(bits_32(-1.0)),
                bits_32(256.0),
            ),
        ];
        for (from, to, least, end) in cases {
            assert_eq!(FloatBounds::new(from, to), FloatBounds { least, end });
        }
        assert_eq!(FloatBounds::pow2(FloatType::F32, 0), bits_32(1.0));
        assert_eq!(FloatBounds::pow2(FloatType::F64, 1), 2.0_f64.to_bits());
    }
}
