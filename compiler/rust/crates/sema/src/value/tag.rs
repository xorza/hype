use syntax::IntType;

use crate::value::scalar::Scalar;
use crate::value::spare::Spare;

/// How an enum says which of its variants it holds.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Tag {
    /// By the variant's position, in an integer of its own, `offset` bytes from the enum's start.
    Stated {
        ty: IntType,
        offset: u64,
    },
    Hidden(HiddenTag),
}

/// What tells a variant: a number, and the scalar whose bytes it is.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TagValue {
    pub offset: u64,
    pub scalar: Scalar,
    pub number: u64,
}

impl Tag {
    /// What is written for an enum to hold `variant`, beside its fields: nothing where one of them has
    /// the tag in it.
    pub fn value(self, variant: u32) -> Option<TagValue> {
        match self {
            Self::Stated { ty, offset } => Some(TagValue {
                offset,
                scalar: Scalar::Int(ty),
                number: u64::from(variant),
            }),
            Self::Hidden(tag) => tag.number(variant).map(|number| TagValue {
                offset: tag.spare.offset,
                scalar: tag.spare.scalar,
                number,
            }),
        }
    }
}

/// A tag in a scalar of the one variant that has bytes, the holder: a number the scalar never is
/// there is another variant. As rustc's
/// [`TagEncoding::Niche`](https://doc.rust-lang.org/nightly/nightly-rustc/rustc_abi/enum.TagEncoding.html).
///
/// The others have the numbers in the order they are in after the holder, the first variant after
/// the last, so a number tells its variant with no table.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct HiddenTag {
    /// The scalar in the enum, and the first of the numbers taken.
    pub spare: Spare,
    pub holder: u32,
    /// How many variants there are: two at the least.
    pub variant_count: u32,
}

impl HiddenTag {
    /// What the scalar's bytes are where the enum holds `variant`, or `None` for the holder, whose
    /// own value they are.
    fn number(self, variant: u32) -> Option<u64> {
        assert!(variant < self.variant_count);
        let count = u64::from(self.variant_count);
        let nth = (u64::from(variant) + count - u64::from(self.holder) - 1) % count;
        (nth != count - 1).then(|| self.spare.first + nth)
    }

    /// The variant an enum holds whose scalar's bytes are `number`.
    pub(crate) fn variant(self, number: u64) -> u32 {
        let nth = number.wrapping_sub(self.spare.first) & Spare::mask(self.spare.scalar);
        let last = u64::from(self.variant_count) - 1;
        let variant = (nth.min(last) + u64::from(self.holder) + 1) % (last + 1);
        u32::try_from(variant).expect("below the count, which is a `u32`")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_number_tells_the_variant_it_was_given() {
        let tag = |holder| HiddenTag {
            spare: Spare::of(Scalar::Bool).unwrap(),
            holder,
            variant_count: 4,
        };
        // The numbers of the four variants, the holder's its own.
        let cases = [
            (0, [None, Some(2), Some(3), Some(4)]),
            (1, [Some(4), None, Some(2), Some(3)]),
            (3, [Some(2), Some(3), Some(4), None]),
        ];
        for (holder, numbers) in cases {
            let tag = tag(holder);
            for (variant, expected) in (0..).zip(numbers) {
                assert_eq!(tag.number(variant), expected);
                // Of the holder both of its values, and what is past the numbers taken.
                let numbers = expected.map_or([0, 1, 5, 255], |number| [number; 4]);
                for number in numbers {
                    assert_eq!(tag.variant(number), variant, "{number} of {holder}");
                }
            }
        }
        let missing = HiddenTag {
            spare: Spare::of_address(),
            holder: 0,
            variant_count: 2,
        };
        assert_eq!((missing.number(0), missing.number(1)), (None, Some(0)));
        assert_eq!((missing.variant(0), missing.variant(8)), (1, 0));
    }
}
