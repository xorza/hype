use core::fmt;

/// A check built into an operation that failed.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum PanicKind {
    /// A result its type does not hold, or a shift by a count its type has no bit for.
    Overflow,
    DivisionByZero,
    /// `char.from` of a number that is no character.
    NotChar,
    /// An index of an array or a slice past its last value.
    IndexOutOfBounds,
    /// A range of an array, a slice or a text that ends past its last value, or before it starts.
    RangeOutOfBounds,
    /// A range of a text that starts or ends inside a character.
    InsideCharacter,
    /// The heap had no more memory to give.
    OutOfMemory,
    /// A call of the library's `unreachable`.
    Unreachable,
    /// A call of the library's `not_implemented`.
    NotImplemented,
    /// A call of the library's `assert` with `false`.
    Assertion,
    /// A call of the library's `panic`, which wrote its whole line but the end.
    Message,
}

/// What a panic says failed.
impl fmt::Display for PanicKind {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::Overflow => "integer overflow",
            Self::DivisionByZero => "division by zero",
            Self::NotChar => "number is not a character",
            Self::IndexOutOfBounds => "index out of bounds",
            Self::RangeOutOfBounds => "slice bounds out of range",
            Self::InsideCharacter => "not at a character's edge",
            Self::OutOfMemory => "memory allocation failed",
            Self::Unreachable => "reached unreachable code",
            Self::NotImplemented => "not implemented",
            Self::Assertion => "assertion failed",
            Self::Message => "",
        })
    }
}
