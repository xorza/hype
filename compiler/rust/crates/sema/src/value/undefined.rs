use core::fmt;

/// What no checked program does, and `unsafe` code did, but for [`Self::Relocked`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Undefined {
    /// A read or a write past the value it is of.
    OutOfBounds,
    /// A read or a write through a reference whose target's storage ended.
    Dead,
    /// A write to the program's data, which a pointer to it may still be asked for.
    ReadOnly,
    /// A read of a byte nothing wrote.
    Unset,
    /// A read or a write through a pointer to a place of a smaller alignment than the value's.
    Misaligned,
    /// A part of a pointer read as one, or a value read or written through a pointer made of
    /// a number.
    NoPointer,
    /// A byte of a pointer read as a number or a text: the run has no address to give.
    PointerRead,
    /// A value its type has not: a `bool` other than 0 and 1, an enum's tag of no variant.
    Invalid,
    /// A free of what the heap did not give, or of another size or alignment than it gave.
    FreeMismatch,
    /// The distance of two pointers into two values, or not a whole number of values apart,
    /// or to values of no size.
    Apart,
    /// A copy between two places that share a byte.
    Overlap,
    /// A lock taken by the thread that holds it: no error of `unsafe` code, and it never returns.
    Relocked,
    /// A lock given up that nobody holds.
    NotLocked,
}

impl fmt::Display for Undefined {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::OutOfBounds => {
                "a value is read or written past its end, or a pointer moved past it"
            }
            Self::Dead => "a reference or a pointer is used after what it refers to ended",
            Self::ReadOnly => "the program's data, which never changes, is written to",
            Self::Unset => "a byte that was never written is read",
            Self::Misaligned => "a value is read or written where its alignment is not",
            Self::NoPointer => "bytes that hold no pointer are used as one",
            Self::PointerRead => "the bytes of a pointer are read as a number",
            Self::Invalid => "a value is read that its type does not have",
            Self::FreeMismatch => {
                "memory is freed that the heap did not give, or with another size or alignment \
                 than it was asked"
            }
            Self::Apart => {
                "the distance of two pointers is asked that do not point into one value a whole \
                 number of values apart"
            }
            Self::Overlap => "bytes are copied to a place that shares some with where they are",
            Self::Relocked => "a lock is taken again inside itself, which would wait for ever",
            Self::NotLocked => "a lock is given up that is not held",
        })
    }
}
