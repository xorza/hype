use core::fmt;
use core::num::NonZero;

/// A built-in number type, as a literal's suffix and a type's name spell it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum NumberType {
    Int(IntType),
    Float(FloatType),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum IntType {
    /// `i1` to `i64` and `u1` to `u64`.
    Bits {
        signedness: Signedness,
        width: BitWidth,
    },
    Isize,
    Usize,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Signedness {
    Signed,
    Unsigned,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum FloatType {
    F32,
    F64,
}

/// The bits of an integer type, from 1 to 64.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct BitWidth(NonZero<u8>);

impl BitWidth {
    pub const MAX: u8 = 64;

    pub const fn new(bits: u8) -> Option<Self> {
        if bits > Self::MAX {
            return None;
        }
        match NonZero::new(bits) {
            Some(bits) => Some(Self(bits)),
            None => None,
        }
    }

    pub const fn bits(self) -> u8 {
        self.0.get()
    }
}

impl IntType {
    /// A byte.
    pub const U8: Self = Self::Bits {
        signedness: Signedness::Unsigned,
        width: BitWidth::new(8).expect("8 bits is a width"),
    };
    pub const U32: Self = Self::Bits {
        signedness: Signedness::Unsigned,
        width: BitWidth::new(32).expect("32 bits is a width"),
    };
    pub const U64: Self = Self::Bits {
        signedness: Signedness::Unsigned,
        width: BitWidth::new(64).expect("64 bits is a width"),
    };

    /// The bits of a value: 64 for `isize` and `usize`, as every target is 64-bit.
    pub const fn bits(self) -> u8 {
        match self {
            Self::Bits { width, .. } => width.bits(),
            Self::Isize | Self::Usize => BitWidth::MAX,
        }
    }

    /// The type of as many bits with no sign.
    #[must_use]
    pub const fn unsigned(self) -> Self {
        match self {
            Self::Bits { width, .. } => Self::Bits {
                signedness: Signedness::Unsigned,
                width,
            },
            Self::Isize | Self::Usize => Self::Usize,
        }
    }

    pub const fn signedness(self) -> Signedness {
        match self {
            Self::Bits { signedness, .. } => signedness,
            Self::Isize => Signedness::Signed,
            Self::Usize => Signedness::Unsigned,
        }
    }
}

/// The type's name, as [`NumberType::from_name`] reads it.
impl fmt::Display for IntType {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Bits { signedness, width } => {
                let letter = match signedness {
                    Signedness::Signed => 'i',
                    Signedness::Unsigned => 'u',
                };
                write!(f, "{letter}{}", width.bits())
            }
            Self::Isize => f.write_str("isize"),
            Self::Usize => f.write_str("usize"),
        }
    }
}

impl fmt::Display for FloatType {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::F32 => "f32",
            Self::F64 => "f64",
        })
    }
}

impl fmt::Display for NumberType {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Int(ty) => ty.fmt(f),
            Self::Float(ty) => ty.fmt(f),
        }
    }
}

impl NumberType {
    /// The type `name` spells: `i7`, `u64`, `isize`, `usize`, `f32` or `f64`. A width has no
    /// leading zero, so each type has one name.
    pub fn from_name(name: &str) -> Option<Self> {
        match name {
            "isize" => return Some(Self::Int(IntType::Isize)),
            "usize" => return Some(Self::Int(IntType::Usize)),
            "f32" => return Some(Self::Float(FloatType::F32)),
            "f64" => return Some(Self::Float(FloatType::F64)),
            _ => {}
        }
        let (signedness, digits) = match name.split_at_checked(1)? {
            ("i", digits) => (Signedness::Signed, digits),
            ("u", digits) => (Signedness::Unsigned, digits),
            _ => return None,
        };
        // `parse` alone would take `+7` and `07`.
        if !digits.starts_with(|c: char| matches!(c, '1'..='9')) {
            return None;
        }
        let width = BitWidth::new(digits.parse().ok()?)?;
        Some(Self::Int(IntType::Bits { signedness, width }))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn bits(signedness: Signedness, bits: u8) -> NumberType {
        NumberType::Int(IntType::Bits {
            signedness,
            width: BitWidth::new(bits).unwrap(),
        })
    }

    #[test]
    fn every_number_type_has_one_name() {
        use Signedness::{Signed, Unsigned};
        let cases = [
            ("i1", Some(bits(Signed, 1))),
            ("u1", Some(bits(Unsigned, 1))),
            ("i7", Some(bits(Signed, 7))),
            ("u8", Some(bits(Unsigned, 8))),
            ("i32", Some(bits(Signed, 32))),
            ("i64", Some(bits(Signed, 64))),
            ("u64", Some(bits(Unsigned, 64))),
            ("isize", Some(NumberType::Int(IntType::Isize))),
            ("usize", Some(NumberType::Int(IntType::Usize))),
            ("f32", Some(NumberType::Float(FloatType::F32))),
            ("f64", Some(NumberType::Float(FloatType::F64))),
            // Past either end of the widths.
            ("i0", None),
            ("u0", None),
            ("i65", None),
            ("u128", None),
            ("u300", None),
            // A second spelling of a width.
            ("i08", None),
            ("u+8", None),
            ("i", None),
            ("u", None),
            ("", None),
            ("f16", None),
            ("f", None),
            ("i3x", None),
            ("I32", None),
            ("é", None),
            ("int", None),
        ];
        for (name, expected) in cases {
            assert_eq!(NumberType::from_name(name), expected, "{name:?}");
        }
    }

    #[test]
    fn a_width_is_1_to_64() {
        assert_eq!(BitWidth::new(0), None);
        assert_eq!(BitWidth::new(1).unwrap().bits(), 1);
        assert_eq!(BitWidth::new(64).unwrap().bits(), 64);
        assert_eq!(BitWidth::new(65), None);
        assert_eq!(size_of::<Option<BitWidth>>(), 1);
    }
}
