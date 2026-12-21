use core::fmt;

/// What no checked program does, and `unsafe` code did.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Undefined {
    /// A read or a write past the value it is of.
    OutOfBounds,
    /// A read or a write through a reference whose target's storage ended.
    Dead,
    /// A read of a byte nothing wrote.
    Unset,
}

impl fmt::Display for Undefined {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::OutOfBounds => "a value is read or written past its end",
            Self::Dead => "a reference is used after what it refers to ended",
            Self::Unset => "a byte that was never written is read",
        })
    }
}
