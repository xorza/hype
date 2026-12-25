use alloc::vec::Vec;
use core::slice;

use collections::{Id, IdList};

use crate::token::TokenId;

pub type NodeId = Id<Node>;
pub type NodeList = IdList<Node>;

/// A value a node holds, as the words it is stored in: a node's fields are written one after
/// another, and read back in the same order.
pub(crate) trait Field: Copy {
    fn write(self, words: &mut Vec<u32>);
    fn read(words: &mut slice::Iter<'_, u32>) -> Self;
    fn shown(self) -> Shown;
}

/// A node's field, as the dump prints it.
pub(crate) enum Shown {
    Token(Option<TokenId>),
    Node(Option<NodeId>),
    List(NodeList),
    Tag(&'static str),
}

fn next(words: &mut slice::Iter<'_, u32>) -> u32 {
    *words.next().expect("a node has a word for each field")
}

impl Field for TokenId {
    fn write(self, words: &mut Vec<u32>) {
        words.push(self.index());
    }

    fn read(words: &mut slice::Iter<'_, u32>) -> Self {
        Self::new(next(words))
    }

    fn shown(self) -> Shown {
        Shown::Token(Some(self))
    }
}

impl Field for NodeId {
    fn write(self, words: &mut Vec<u32>) {
        words.push(self.index());
    }

    fn read(words: &mut slice::Iter<'_, u32>) -> Self {
        Self::new(next(words))
    }

    fn shown(self) -> Shown {
        Shown::Node(Some(self))
    }
}

/// Zero for none, else the index + 1.
fn write_optional<T>(id: Option<Id<T>>, words: &mut Vec<u32>) {
    words.push(id.map_or(0, |id| id.index() + 1));
}

fn read_optional<T>(words: &mut slice::Iter<'_, u32>) -> Option<Id<T>> {
    next(words).checked_sub(1).map(Id::new)
}

impl Field for Option<TokenId> {
    fn write(self, words: &mut Vec<u32>) {
        write_optional(self, words);
    }

    fn read(words: &mut slice::Iter<'_, u32>) -> Self {
        read_optional(words)
    }

    fn shown(self) -> Shown {
        Shown::Token(self)
    }
}

impl Field for Option<NodeId> {
    fn write(self, words: &mut Vec<u32>) {
        write_optional(self, words);
    }

    fn read(words: &mut slice::Iter<'_, u32>) -> Self {
        read_optional(words)
    }

    fn shown(self) -> Shown {
        Shown::Node(self)
    }
}

impl Field for NodeList {
    fn write(self, words: &mut Vec<u32>) {
        words.extend([self.start(), self.len()]);
    }

    fn read(words: &mut slice::Iter<'_, u32>) -> Self {
        let start = next(words);
        Self::from_run(start, next(words))
    }

    fn shown(self) -> Shown {
        Shown::List(self)
    }
}

/// An enum with no data, stored as its variant's position.
macro_rules! tags {
    ($(#[$doc:meta])* $name:ident { $($(#[$variant_doc:meta])* $variant:ident),* $(,)? }) => {
        $(#[$doc])*
        #[repr(u8)]
        #[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
        pub enum $name { $($(#[$variant_doc])* $variant),* }

        impl $name {
            const ALL: &[Self] = &[$(Self::$variant),*];
        }

        impl Field for $name {
            fn write(self, words: &mut Vec<u32>) {
                words.push(u32::from(self as u8));
            }

            fn read(words: &mut slice::Iter<'_, u32>) -> Self {
                Self::ALL[collections::index::to_usize(next(words))]
            }

            fn shown(self) -> Shown {
                Shown::Tag(match self { $(Self::$variant => stringify!($variant)),* })
            }
        }
    };
}

tags! {
    /// Who may name an item, a field or a function.
    Visibility {
        /// Its module.
        Private,
        /// `pub(parent)`: the module above its own, and all under it.
        Parent,
        /// `pub`: its package.
        Package,
        /// `export`: every package.
        Exported,
    }
}

tags! {
    /// Whether a function may wait, and is called with `.await()`.
    Asyncness {
        Plain,
        /// `async fn`
        Async,
    }
}

tags! {
    /// What runs a `test "…"` or a `bench "…"`, and is built for that alone.
    TestKind {
        /// `hype test`
        Test,
        /// `hype bench`
        Bench,
    }
}

impl TestKind {
    /// The kind that `word` starts, which is a word there and in a condition.
    pub fn of_word(word: &str) -> Option<Self> {
        match word {
            "test" => Some(Self::Test),
            "bench" => Some(Self::Bench),
            _ => None,
        }
    }

    pub const fn word(self) -> &'static str {
        match self {
            Self::Test => "test",
            Self::Bench => "bench",
        }
    }
}

tags! {
    /// Whether a function is called only in an `unsafe` block, or a trait implemented by an
    /// `unsafe impl` alone.
    Safety {
        Safe,
        /// `unsafe fn`, `unsafe trait`
        Unsafe,
    }
}

tags! {
    /// Whose code a function is.
    Linkage {
        Own,
        /// `extern`: a function of another language's library.
        Extern,
    }
}

tags! {
    /// How an effect of a `uses` list is written.
    EffectForm {
        /// `uses Fs`
        Plain,
        /// `uses dyn Fs`
        Dyn,
    }
}

tags! {
    Mutability { Shared, Mutable }
}

tags! {
    /// How a closure holds what it uses from around it.
    Capture {
        ByRef,
        /// `move`
        ByValue,
    }
}

tags! {
    UnaryOp {
        Neg,
        Not,
        /// `*x`: through a reference or a pointer, or the type of a raw pointer.
        Deref,
        /// `*mut T`
        DerefMut,
        Ref,
        RefMut,
    }
}

tags! {
    /// Whether a range holds its end.
    RangeLimits {
        /// `a..b`
        HalfOpen,
        /// `a..=b`
        Closed,
    }
}

tags! {
    BinaryOp {
        Mul, Div, Rem, Add, Sub, Shl, Shr, BitAnd, BitXor, BitOr,
        Eq, Ne, Lt, Le, Gt, Ge,
        And, Or,
        Assign, AddAssign, SubAssign, MulAssign, DivAssign, RemAssign,
        BitAndAssign, BitOrAssign, BitXorAssign, ShlAssign, ShrAssign,
    }
}

impl BinaryOp {
    pub const fn is_comparison(self) -> bool {
        matches!(
            self,
            Self::Eq | Self::Ne | Self::Lt | Self::Le | Self::Gt | Self::Ge
        )
    }
}

/// Declares `Node` and, from the one list, its kind and how a node is stored and read back.
macro_rules! nodes {
    ($($(#[$doc:meta])* $name:ident $({ $($(#[$field_doc:meta])* $field:ident: $ty:ty),* $(,)? })?),* $(,)?) => {
        /// One node of a tree, decoded. [`Ast::node`](crate::ast::Ast::node) builds it from the
        /// columns; nothing stores it. A node with no field is its tokens alone.
        #[derive(Debug, Clone, Copy, PartialEq, Eq)]
        pub enum Node {
            $($(#[$doc])* $name $({ $($(#[$field_doc])* $field: $ty),* })?),*
        }

        #[repr(u8)]
        #[derive(Debug, Clone, Copy, PartialEq, Eq)]
        pub(crate) enum NodeKind { $($name),* }

        impl NodeKind {
            pub(crate) const fn name(self) -> &'static str {
                match self { $(Self::$name => stringify!($name)),* }
            }
        }

        impl Node {
            pub(crate) const fn kind(&self) -> NodeKind {
                match self { $(Self::$name { .. } => NodeKind::$name),* }
            }

            pub(crate) fn write(&self, words: &mut Vec<u32>) {
                match *self {
                    $(Self::$name $({ $($field),* })? => { $($($field.write(words);)*)? })*
                }
            }

            pub(crate) fn read(kind: NodeKind, words: &[u32]) -> Self {
                let mut words = words.iter();
                let node = match kind {
                    $(NodeKind::$name => Self::$name $({ $($field: Field::read(&mut words)),* })?),*
                };
                debug_assert!(words.next().is_none());
                node
            }

            /// Each field with its name, in the order declared.
            pub(crate) fn fields(&self, mut visit: impl FnMut(&'static str, Shown)) {
                match *self {
                    $(Self::$name $({ $($field),* })? => {
                        $($(visit(stringify!($field), $field.shown());)*)?
                    })*
                }
            }
        }
    };
}

nodes! {
    /// A source file: the `//!` lines at its top, the condition of `@when(…) module` below them,
    /// and its items.
    File { docs: NodeList, when: Option<NodeId>, items: NodeList },
    /// A line of documentation, a `///` or a `//!` one. Those of an item, a field or a variant
    /// are its `docs`, and stand before its first token.
    Doc,
    /// A manifest: its lines.
    Manifest { entries: NodeList },
    /// `key = value`, a line of a manifest. `key` is a name or a keyword, as `unsafe`.
    Entry { key: TokenId, value: NodeId },

    /// `@derive(Copy)`, `@Skip`: what follows the `@`.
    Attribute { value: NodeId },
    /// `@when(condition)`: where what follows is there.
    When { condition: NodeId },
    /// A function with a body, or without one in a trait, an effect or after `extern`.
    Fn {
        docs: NodeList,
        attributes: NodeList,
        when: Option<NodeId>,
        visibility: Visibility,
        asyncness: Asyncness,
        safety: Safety,
        linkage: Linkage,
        /// The text between the quotes after `extern`: the library that holds the function.
        library: Option<TokenId>,
        name: TokenId,
        generics: NodeList,
        params: NodeList,
        /// The `...` after the last parameter, which takes more arguments.
        variadic: Option<TokenId>,
        ret: Option<NodeId>,
        /// What `from` names: the parameters the result borrows from, or `static`.
        from: NodeList,
        uses: NodeList,
        body: Option<NodeId>,
    },
    /// `test "a row is read" fn(heap: Heap) { }`, or `test "a row is read" { }`, or `bench` in the
    /// place of `test`. `name` is the text between the quotes.
    Test {
        kind: TestKind,
        docs: NodeList,
        attributes: NodeList,
        when: Option<NodeId>,
        asyncness: Asyncness,
        name: TokenId,
        params: NodeList,
        ret: Option<NodeId>,
        uses: NodeList,
        body: NodeId,
    },
    /// `inner(self)` after `from`: what the parameter named `param` refers to, and not the
    /// parameter itself.
    Inner { param: NodeId },
    /// `static` after `from`: nothing the caller lent.
    Static,
    /// `impl Fs` or `dyn Out` after `uses`, or `Out` alone. `effect` is its path.
    UsedEffect { form: EffectForm, effect: NodeId },
    /// `mut n: i32`, a parameter of a function.
    Param { mutability: Mutability, name: TokenId, ty: NodeId },
    /// `T`, `T: Shape`, `T: Eq + Show`, `A = Heap` or `@must_close T`, a generic parameter
    /// that is a type: `bound` is what follows the colon, traits joined by `+`.
    TypeParam {
        attributes: NodeList,
        name: TokenId,
        bound: Option<NodeId>,
        default: Option<NodeId>,
    },
    /// `comptime N: usize`, a generic parameter that is a value.
    ValueParam { name: TokenId, ty: NodeId },
    Struct {
        docs: NodeList,
        attributes: NodeList,
        when: Option<NodeId>,
        visibility: Visibility,
        name: TokenId,
        generics: NodeList,
        members: NodeList,
    },
    /// `pub name: String = "x"`, in a struct or a variant. `name` is an expression, a plain name
    /// outside a `comptime for`.
    FieldDecl { docs: NodeList, attributes: NodeList, visibility: Visibility, name: NodeId, ty: NodeId, default: Option<NodeId> },
    /// The braces of a `comptime if` or `comptime for` in a struct, and the members inside.
    Members { members: NodeList },
    Enum {
        docs: NodeList,
        attributes: NodeList,
        when: Option<NodeId>,
        visibility: Visibility,
        name: TokenId,
        generics: NodeList,
        variants: NodeList,
    },
    Variant { docs: NodeList, attributes: NodeList, name: TokenId, fields: NodeList },
    /// `trait Ord: Eq { … }`: `bounds` is what follows the colon, traits joined by `+`. Each impl
    /// of an `unsafe trait` is an `unsafe impl`.
    Trait {
        docs: NodeList,
        attributes: NodeList,
        when: Option<NodeId>,
        visibility: Visibility,
        safety: Safety,
        name: TokenId,
        generics: NodeList,
        bounds: Option<NodeId>,
        items: NodeList,
    },
    /// `type Output` or `@unsized type Output: Eq + Show` in a trait, where `bounds` is what follows
    /// the colon, and `type Output = Vec2` in an `impl` of one. `type` is no keyword: a name, before
    /// another.
    AssocType {
        docs: NodeList,
        attributes: NodeList,
        name: TokenId,
        bounds: Option<NodeId>,
        ty: Option<NodeId>,
    },
    Effect {
        docs: NodeList,
        attributes: NodeList,
        when: Option<NodeId>,
        visibility: Visibility,
        name: TokenId,
        items: NodeList,
    },
    /// `impl[T] Trait for Type { … }`, or without `Trait for`, and `unsafe impl`.
    Impl {
        docs: NodeList,
        attributes: NodeList,
        when: Option<NodeId>,
        safety: Safety,
        generics: NodeList,
        implemented: Option<NodeId>,
        ty: NodeId,
        items: NodeList,
    },
    /// `unsafe extern "libc.so.6" let stdout: *mut u8`: a variable of another language's library, which
    /// `mut` in the place of `let` says may be written.
    ExternLet {
        docs: NodeList,
        attributes: NodeList,
        when: Option<NodeId>,
        visibility: Visibility,
        safety: Safety,
        /// The text between the quotes after `extern`.
        library: Option<TokenId>,
        mutability: Mutability,
        name: TokenId,
        ty: NodeId,
    },
    /// `use world.map`, or `use world.{map, Tile}`, whose `names` stand after `path` each. With no
    /// braces there are none. The path is a `Name`, or `Field`s of one.
    Use { path: NodeId, names: NodeList },

    /// `let pattern: ty = value`, `mut pattern = value`, or a pattern alone whose names have a word
    /// each. A name that changes is a `MutBind`, wherever its `mut` stands, and another a `Name`.
    Let { pattern: NodeId, ty: Option<NodeId>, value: NodeId },
    /// `comptime N = 64_usize`
    ComptimeLet {
        docs: NodeList,
        attributes: NodeList,
        when: Option<NodeId>,
        visibility: Visibility,
        name: TokenId,
        ty: Option<NodeId>,
        value: NodeId,
    },
    Defer { value: NodeId },

    /// A name.
    Name,
    Int,
    Float,
    Char,
    True,
    False,
    /// A string or a block: `StrText`, `LineEnd` and `Subst` pieces between its quotes.
    Str { pieces: NodeList },
    StrText,
    /// A line end of a block that its text has.
    LineEnd,
    /// `${value:spec}`
    Subst { value: NodeId, spec: Option<TokenId> },
    /// `()`
    Unit,
    /// `(inner)`
    Paren { inner: NodeId },
    /// `(w: 800, h: 600)`, `(a:, b: mut c)`
    Tuple { fields: NodeList },
    /// `x: 0`, in a tuple or among arguments. The value of `x:` alone is the `Name` at the same
    /// token, as it is short for `x: x`.
    Labeled { name: TokenId, value: NodeId },
    /// `..`, last in a pattern's fields: those it leaves out.
    Rest,
    /// The braces of a `comptime if` or `comptime for` in the value of a struct or a variant, and
    /// the fields inside.
    Fields { fields: NodeList },
    /// `f.name: 0`, a field in such braces. `name` is an expression, or a plain name, and `x:`
    /// alone is as in a `Labeled`.
    FieldValue { name: NodeId, value: NodeId },
    /// The braces of a `comptime if` or `comptime for` among the arms of a `match`, and the arms
    /// inside.
    Arms { arms: NodeList },
    /// `[1, 2, 3]`, or the slice type `[u8]`.
    Array { items: NodeList },
    Block { statements: NodeList },
    Unsafe { body: NodeId },
    If { condition: NodeId, then: NodeId, otherwise: Option<NodeId> },
    /// `value is pattern`
    Is { value: NodeId, pattern: NodeId },
    /// `match a, b { … }`: what is matched, and the arms.
    Match { scrutinees: NodeList, arms: NodeList },
    /// `Some(a), None if a > 0 => a`: a pattern for each value matched, and the condition after
    /// `if`.
    Arm { patterns: NodeList, guard: Option<NodeId>, value: NodeId },
    /// `.Circle` in a pattern: a variant of the type of what is matched.
    VariantName { name: TokenId },
    While { condition: NodeId, body: NodeId },
    Loop { body: NodeId },
    For { pattern: NodeId, iterable: NodeId, body: NodeId },
    /// `comptime if …`, `comptime for …` or `comptime match …`: `inner` is the `If`, the `For` or
    /// the `Match`.
    Comptime { inner: NodeId },
    /// `with Fs = value { … }`
    With { effect: NodeId, value: NodeId, body: NodeId },
    /// `async move |x| x`
    Closure { asyncness: Asyncness, capture: Capture, params: NodeList, body: NodeId },
    ClosureParam { pattern: NodeId, ty: Option<NodeId> },
    Return { value: Option<NodeId> },
    Break,
    Continue,
    Fail { value: NodeId },
    /// `value.await()`: a wait for the `async` call `value`.
    Await { value: NodeId },
    Unary { op: UnaryOp, operand: NodeId },
    /// `dyn Shape + Send`: a trait's object, and the names after each `+` at its end.
    Dyn { ty: NodeId, marks: NodeList },
    Binary { op: BinaryOp, lhs: NodeId, rhs: NodeId },
    /// `start..end` or `start..=end`. In the brackets of an index either end may be left out.
    Range { start: Option<NodeId>, end: Option<NodeId>, limits: RangeLimits },
    /// `value else otherwise`
    Else { value: NodeId, otherwise: NodeId },
    /// `value catch name { … }`, with no `name` where it is `_`, which drops the error.
    Catch { value: NodeId, name: Option<TokenId>, handler: NodeId },
    /// `value?`
    Try { value: NodeId },
    /// `f(a)`, or `Point(x: 0)`: a call, a struct value or a pattern of one.
    Call { callee: NodeId, args: NodeList },
    /// `a[b]`: an index or generic arguments.
    Bracket { base: NodeId, args: NodeList },
    /// `a.b`: a field, a method, a variant or a module's member. `name` is a name or `move`.
    Field { base: NodeId, name: TokenId },
    /// `fn(&T) -> bool uses dyn Out + Sync`, the type of a closure, and `async fn(A) -> R`.
    /// `marks` are the names after each `+` at its end.
    FnType {
        asyncness: Asyncness,
        /// A type each, or a `Param` where `from` names it.
        params: NodeList,
        ret: Option<NodeId>,
        from: NodeList,
        uses: NodeList,
        marks: NodeList,
    },
    /// `extern fn(*u8, usize) -> i32`, the type of a function called as C's are.
    ExternFnType {
        params: NodeList,
        ret: Option<NodeId>,
    },
    /// `fn(heap: Heap) -> T { … }`, the value of a `comptime` binding: what its function returns.
    /// `signature` is a `FnType`.
    ComptimeFn { signature: NodeId, body: NodeId },
    /// `mut name`, in a pattern, or a name in brackets that a `mut` stands before.
    MutBind { name: TokenId },
    /// `_`, in a pattern.
    Wildcard,
    /// Where no tree could be built; the error is in the list.
    Error,
}
