/// Why a struct or an enum is must-close: its value is closed with an explicit call, which
/// ends by taking it apart with a pattern, and is never dropped.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum MustClose {
    /// It is marked `@must_close`.
    Marked,
    /// It holds a must-close value, in a field or a variant, and is closed when that is.
    Holds,
}
