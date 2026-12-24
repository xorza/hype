use core::cmp::Reverse;

use syntax::Signedness;

use crate::value::layout::Layout;
use crate::value::scalar::Scalar;

/// A scalar inside the values of a type and numbers it never holds, by which an enum around the
/// type tells its other variants. As rustc's
/// [`Niche`](https://doc.rust-lang.org/nightly/nightly-rustc/rustc_abi/struct.Niche.html).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Spare {
    /// Where the scalar is.
    pub offset: u64,
    pub scalar: Scalar,
    /// The first of the numbers, which follow one another, as the scalar's bytes with zeros above.
    pub first: u64,
    /// How many there are: one at the least.
    pub count: u64,
}

impl Spare {
    /// What a scalar alone never is, or `None` where each number its bytes hold is a value.
    pub(crate) fn of(scalar: Scalar) -> Option<Self> {
        // The values are the numbers below `first`, and as many as `held` with those past the spare
        // ones, which stand for what is below zero.
        let (first, held) = match scalar {
            Scalar::Bool => (2, 2),
            Scalar::Char => {
                let past = u64::from(u32::from(char::MAX)) + 1;
                (past, past)
            }
            Scalar::Int(ty) => {
                if u64::from(ty.bits()) == 8 * scalar.size() {
                    return None;
                }
                let held = 1 << ty.bits();
                match ty.signedness() {
                    Signedness::Unsigned => (held, held),
                    Signedness::Signed => (held / 2, held),
                }
            }
            Scalar::Float(_) | Scalar::Pointer | Scalar::Unit => return None,
        };
        Some(Self {
            offset: 0,
            scalar,
            first,
            count: Self::mask(scalar) - held + 1,
        })
    }

    /// That of an address of a value, which is never zero.
    pub(crate) const fn of_address() -> Self {
        Self {
            offset: 0,
            scalar: Scalar::Pointer,
            first: 0,
            count: 1,
        }
    }

    /// What an integer that numbers `count` variants never is.
    pub(crate) fn of_position(scalar: Scalar, count: u64) -> Option<Self> {
        let every = Self {
            offset: 0,
            scalar,
            first: 0,
            count: Self::mask(scalar) + 1,
        };
        every.past(count)
    }

    /// In a value that has this one's at `offset`.
    pub(crate) const fn moved(self, offset: u64) -> Self {
        Self {
            offset: self.offset + offset,
            ..self
        }
    }

    /// What is left once the first `count` numbers are taken.
    pub(crate) fn past(self, count: u64) -> Option<Self> {
        (self.count > count).then(|| Self {
            first: self.first + count,
            count: self.count - count,
            ..self
        })
    }

    /// The one with the most numbers, of several the first.
    pub(crate) fn most(spares: impl Iterator<Item = Self>) -> Option<Self> {
        spares.min_by_key(|spare| Reverse(spare.count))
    }

    /// The largest number a scalar's bytes hold.
    pub(crate) const fn mask(scalar: Scalar) -> u64 {
        u64::MAX >> (8 * (Layout::POINTER.size - scalar.size()))
    }
}

#[cfg(test)]
mod tests {
    use syntax::{BitWidth, FloatType, IntType};

    use super::*;

    #[test]
    fn a_scalar_has_the_numbers_that_are_none_of_its_values() {
        let int = |signedness, bits| {
            Scalar::Int(IntType::Bits {
                signedness,
                width: BitWidth::new(bits).unwrap(),
            })
        };
        let (signed, unsigned) = (Signedness::Signed, Signedness::Unsigned);
        // (scalar, first, count)
        let cases = [
            (Scalar::Bool, Some((2, 254))),
            // 2^32 - 0x11_0000.
            (Scalar::Char, Some((0x11_0000, 0xffef_0000))),
            (int(unsigned, 7), Some((0x80, 0x80))),
            // From -64 to 63 is 0xc0 to 0xff and 0 to 0x3f.
            (int(signed, 7), Some((0x40, 0x80))),
            (int(unsigned, 1), Some((2, 254))),
            (int(signed, 1), Some((1, 254))),
            (int(unsigned, 9), Some((0x200, 0xfe00))),
            (int(unsigned, 63), Some((1 << 63, 1 << 63))),
            (int(signed, 33), Some((1 << 32, u64::MAX - (1 << 33) + 1))),
            (int(unsigned, 8), None),
            (int(signed, 64), None),
            (Scalar::Int(IntType::Usize), None),
            (Scalar::Float(FloatType::F32), None),
            (Scalar::Unit, None),
        ];
        for (scalar, expected) in cases {
            let found = Spare::of(scalar).map(|spare| (spare.first, spare.count));
            assert_eq!(found, expected, "{scalar:?}");
        }
    }

    #[test]
    fn numbers_are_taken_from_the_first_on() {
        let spare = Spare::of(Scalar::Bool).unwrap();
        let rest = spare.past(3).unwrap().moved(8);
        assert_eq!((rest.offset, rest.first, rest.count), (8, 5, 251));
        assert_eq!(spare.past(254), None);
        assert_eq!(Spare::of_address().past(1), None);
        let byte = Scalar::Int(IntType::U8);
        let tag = Spare::of_position(byte, 3).unwrap();
        assert_eq!((tag.first, tag.count), (3, 253));
        assert_eq!(Spare::of_position(byte, 256), None);

        let most = Spare::most([Spare::of_address(), spare, rest, spare.moved(1)].into_iter());
        assert_eq!(most, Some(spare));
    }
}
