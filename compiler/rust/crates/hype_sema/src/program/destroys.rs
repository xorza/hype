/// Why ending a value of a struct or an enum may run a destructor, for some arguments at the
/// least.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Destroys {
    /// An impl of `Destroy` is written for it: no part of it is moved out, and it is not
    /// copied.
    Own,
    /// It holds a value whose ending may run one, in a field or a variant.
    Holds,
}
