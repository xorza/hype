use hype_syntax::{FloatType, IntType};

use crate::value::Value;
use crate::value::layout::Layout;

/// What the bits of a value that fits a register stand for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Scalar {
    /// One byte, 0 or 1.
    Bool,
    /// Held extended to 64 bits as its type says, and stored in the low bytes of them.
    Int(IntType),
    /// Its bits, an `f32`'s in the low half.
    Float(FloatType),
    /// No bits: `()`, and `Never`, which has no value at all.
    Unit,
}

/// How a value of a type is held.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Repr {
    Scalar(Scalar),
    /// In memory alone, as its layout says: a struct.
    Aggregate,
}

impl Scalar {
    /// How many bytes it is stored in.
    pub const fn size(self) -> u64 {
        match self {
            Self::Bool => Layout::BOOL.size,
            Self::Int(ty) => Layout::int(ty).size,
            Self::Float(ty) => Layout::float(ty).size,
            Self::Unit => 0,
        }
    }

    /// The value the bits are.
    pub const fn value(self, bits: u64) -> Value {
        match self {
            Self::Bool => Value::Bool(bits != 0),
            Self::Int(ty) => Value::Int { ty, bits },
            Self::Float(ty) => Value::Float { ty, bits },
            Self::Unit => Value::Unit,
        }
    }
}

impl Value {
    /// What its bits stand for.
    pub const fn scalar(self) -> Scalar {
        match self {
            Self::Int { ty, .. } => Scalar::Int(ty),
            Self::Float { ty, .. } => Scalar::Float(ty),
            Self::Bool(_) => Scalar::Bool,
            Self::Unit => Scalar::Unit,
        }
    }

    /// Its bits, as a register holds them.
    pub const fn bits(self) -> u64 {
        match self {
            Self::Int { bits, .. } | Self::Float { bits, .. } => bits,
            Self::Bool(value) => value as u64,
            Self::Unit => 0,
        }
    }
}
