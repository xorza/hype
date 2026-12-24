/// What a program may write and the compiler does not check yet.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Unbuilt {
    /// A closure, or a function's name, where no `fn` type is stated.
    FnUnstated,
    /// A `dyn` of one trait where a `dyn` of another is stated.
    DynOfOther,
    /// A `dyn` of a trait whose arguments hold a reference or a type parameter.
    DynArgs,
}

impl Unbuilt {
    pub(super) const fn phrase(self) -> &'static str {
        match self {
            Self::FnUnstated => "a closure or a function's name where nothing states a `fn` type",
            Self::DynOfOther => "a `dyn` taken as one of another trait",
            Self::DynArgs => "a `dyn` whose arguments hold a reference or a type parameter",
        }
    }
}
