/// What a program may write and the compiler does not check yet.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Unbuilt {
    /// What a call calls: what is indexed, or is neither a name nor a place.
    Callee,
    /// A pattern of more than a name where a name alone is read yet, or of no pattern's form.
    PatternForm,
    /// A closure, or a function as one, in the body of a comptime value.
    ComptimeClosure,
    /// A function of another language, or one with generic parameters, given as a `fn`.
    FnValue,
    /// A closure, or a function's name, where no `fn` type is stated.
    FnUnstated,
    /// An item of a kind that its block or its type has none of.
    Member,
    /// A bound of a type's parameter.
    TypeBound,
    /// An `impl` block of a type that has none, or of some arguments of one alone.
    Block,
    /// An associated type stated through another of its impl.
    AssocThroughAssoc,
    /// A comptime value as an argument in the type of a field.
    ComputedArg,
    /// A `dyn` of one trait where a `dyn` of another is stated.
    DynOfOther,
    /// A `dyn` of a trait whose arguments hold a reference or a type parameter.
    DynArgs,
}

impl Unbuilt {
    pub(super) const fn phrase(self) -> &'static str {
        match self {
            Self::Callee => "a call of such an expression",
            Self::PatternForm => "a pattern of this form",
            Self::ComptimeClosure => "a closure in a comptime value",
            Self::FnValue => {
                "a function with generic parameters, or of another language, as a `fn`"
            }
            Self::FnUnstated => "a closure or a function's name where nothing states a `fn` type",
            Self::Member => "an item of this kind here",
            Self::TypeBound => "a bound of a type's parameter",
            Self::Block => "an `impl` block of this type, or of some arguments of it alone",
            Self::AssocThroughAssoc => "an associated type stated through another",
            Self::ComputedArg => "a comptime value as an argument in the type of a field",
            Self::DynOfOther => "a `dyn` taken as one of another trait",
            Self::DynArgs => "a `dyn` whose arguments hold a reference or a type parameter",
        }
    }
}
