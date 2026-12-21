use core::fmt;

/// A check built into an operation that failed.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum PanicKind {
    /// A result its type does not hold, or a shift by a count its type has no bit for.
    Overflow,
    DivisionByZero,
}

/// What a panic says failed.
impl fmt::Display for PanicKind {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::Overflow => "integer overflow",
            Self::DivisionByZero => "division by zero",
        })
    }
}
