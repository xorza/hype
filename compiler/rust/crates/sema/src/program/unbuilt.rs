/// What a program may write and the compiler does not check yet.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Unbuilt {
    /// An expression of a form no value is written in, as a type.
    Expr,
    /// What a call calls: what is indexed, or is neither a name nor a place.
    Callee,
    /// A name before a dot of what has none of its own, or what is no name.
    BeforeDot,
    /// `Type`, the type of types.
    TypeName,
    /// A name for a type that has no name of its own, as a tuple's, where a value is.
    NamedType,
    /// A type, or a trait, written as neither a name nor a member of a module.
    TypeForm,
    /// A pattern of more than a name where a name alone is read yet, or of no pattern's form.
    PatternForm,
    /// A reference to a `fn` held by value, whose closure is reached through it.
    FnLent,
    /// `*x` of a reference to a value with no size.
    UnsizedPlace,
    /// `*mut x` of a value.
    PointerOf,
    /// `x.move` with no call.
    MoveUncalled,
    /// An item with its generic arguments, neither called nor before a dot.
    ItemArgs,
    /// A closure, or a function as one, in the body of a comptime value.
    ComptimeClosure,
    /// A function of another language, or one with generic parameters, given as a `fn`.
    FnValue,
    /// A closure, or a function's name, where no `fn` type is stated.
    FnUnstated,
    /// A marker of the program's own on what takes none.
    Marker,
    /// An item of a kind that its block or its type has none of.
    Member,
    /// A field's name that is no name.
    FieldName,
    /// An enum with no variant, which has no value.
    EmptyEnum,
    /// A bound of a type's parameter.
    TypeBound,
    /// An `impl` block of a type that has none, or of some arguments of one alone.
    Block,
    /// An associated type stated through another of its impl.
    AssocThroughAssoc,
    /// An associated type of a type that is no parameter.
    AssocOfType,
    /// An associated type in the header of an impl, whose bounds are read after it.
    AssocInHeader,
    /// A default that gives or takes a parameter through a `fn`, in the type of a field.
    DefaultHoldsFn,
    /// A comptime value as an argument in the type of a field.
    ComputedArg,
    /// A comptime value that holds a `fn`, a `dyn` or a reference into itself.
    HeldFn,
    /// A `dyn` of one trait where a `dyn` of another is stated.
    DynOfOther,
    /// A `dyn` of a trait whose arguments hold a reference or a type parameter.
    DynArgs,
}

impl Unbuilt {
    pub(super) const fn phrase(self) -> &'static str {
        match self {
            Self::Expr => "an expression of this form",
            Self::Callee => "a call of such an expression",
            Self::BeforeDot => "this before a dot",
            Self::TypeName => "the type `Type`",
            Self::NamedType => "a name for a type with no name of its own, where a value is",
            Self::TypeForm => "a type of this form",
            Self::PatternForm => "a pattern of this form",
            Self::FnLent => "a reference to a `fn` that is held by value",
            Self::UnsizedPlace => "a place of a value with no size",
            Self::PointerOf => "`*mut` before a value",
            Self::MoveUncalled => "`move` that is not called",
            Self::ItemArgs => "an item with its arguments as a value",
            Self::ComptimeClosure => "a closure in a comptime value",
            Self::FnValue => {
                "a function with generic parameters, or of another language, as a `fn`"
            }
            Self::FnUnstated => "a closure or a function's name where nothing states a `fn` type",
            Self::Marker => "a marker of the program's own here",
            Self::Member => "an item of this kind here",
            Self::FieldName => "a field's name of this form",
            Self::EmptyEnum => "an enum with no variant",
            Self::TypeBound => "a bound of a type's parameter",
            Self::Block => "an `impl` block of this type, or of some arguments of it alone",
            Self::AssocThroughAssoc => "an associated type stated through another",
            Self::AssocOfType => "an associated type of a type that is known",
            Self::AssocInHeader => "an associated type in the header of an impl",
            Self::DefaultHoldsFn => {
                "a default with a `fn` of the type's parameter, in the type of a field"
            }
            Self::ComputedArg => "a comptime value as an argument in the type of a field",
            Self::HeldFn => {
                "a comptime value that holds a `fn`, a `dyn` or a reference into itself"
            }
            Self::DynOfOther => "a `dyn` taken as one of another trait",
            Self::DynArgs => "a `dyn` whose arguments hold a reference or a type parameter",
        }
    }
}
