use syntax::{BitWidth, FloatType, IntType, Signedness};

use crate::value::Value;
use crate::value::layout::Layout;

/// What the bits of a value that fits a register stand for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Scalar {
    /// One byte, 0 or 1.
    Bool,
    /// Four bytes, its number.
    Char,
    /// Held extended to 64 bits as its type says, and stored in the low bytes of them.
    Int(IntType),
    /// Its bits, an `f32`'s in the low half.
    Float(FloatType),
    /// An address, which is 64 bits on every target there is: a reference.
    Pointer,
    /// No bits: `()`, and `Never`, which has no value at all.
    Unit,
}

/// How a value of a type is held.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Repr {
    Scalar(Scalar),
    /// Two scalars of a word each, the second [`Repr::PAIR_SECOND`] bytes in, as rustc's
    /// `ScalarPair`: a reference to a `Str`, its address and its length.
    Pair(Scalar, Scalar),
    /// In memory alone, as its layout says: a struct.
    Aggregate,
}

impl Repr {
    /// Where the second scalar of a pair is: a word after the first.
    pub const PAIR_SECOND: u64 = Layout::POINTER.size;
}

impl Scalar {
    /// The type of a character's number.
    pub const CHAR_NUMBER: IntType = IntType::Bits {
        signedness: Signedness::Unsigned,
        width: BitWidth::new(32).unwrap(),
    };

    /// The character whose number the bits are, or `None` where there is none.
    pub(crate) const fn char(bits: u64) -> Option<char> {
        if bits > char::MAX as u64 {
            return None;
        }
        char::from_u32(bits as u32)
    }

    /// How many bytes it is stored in.
    pub const fn size(self) -> u64 {
        match self {
            Self::Bool => Layout::BOOL.size,
            Self::Char => Layout::CHAR.size,
            Self::Int(ty) => Layout::int(ty).size,
            Self::Float(ty) => Layout::float(ty).size,
            Self::Pointer => Layout::POINTER.size,
            Self::Unit => 0,
        }
    }

    /// The value the bits are. An address is no value: where it points is the machine's.
    pub const fn value(self, bits: u64) -> Value {
        match self {
            Self::Bool => Value::Bool(bits != 0),
            Self::Char => Value::Char(Self::char(bits).expect("a `char` holds a character")),
            Self::Int(ty) => Value::Int { ty, bits },
            Self::Float(ty) => Value::Float { ty, bits },
            Self::Unit => Value::Unit,
            Self::Pointer => panic!("an address is no value"),
        }
    }
}

impl Value {
    /// What its bits stand for. A text is no scalar: it is where the program holds it.
    pub const fn scalar(self) -> Scalar {
        match self {
            Self::Int { ty, .. } => Scalar::Int(ty),
            Self::Float { ty, .. } => Scalar::Float(ty),
            Self::Bool(_) => Scalar::Bool,
            Self::Char(_) => Scalar::Char,
            Self::Unit => Scalar::Unit,
            Self::Str(_) => panic!("a text is no scalar"),
            Self::Param { .. } | Self::Named { .. } | Self::Infer { .. } => {
                panic!("a parameter is a value of an instance alone")
            }
        }
    }

    /// Its bits, as a register holds them.
    pub const fn bits(self) -> u64 {
        match self {
            Self::Int { bits, .. } | Self::Float { bits, .. } => bits,
            Self::Bool(value) => value as u64,
            Self::Char(value) => value as u64,
            Self::Unit => 0,
            Self::Str(_) => panic!("a text is no scalar"),
            Self::Param { .. } | Self::Named { .. } | Self::Infer { .. } => {
                panic!("a parameter is a value of an instance alone")
            }
        }
    }
}
