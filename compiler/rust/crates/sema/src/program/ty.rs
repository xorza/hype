use collections::Id;
use syntax::{FloatType, IntType, Mutability};

use crate::program::def::DefId;
use crate::program::package::Symbol;
use crate::program::result_source::ResultSource;
use crate::value::ValueId;

pub type TyId = Id<TyKind>;
/// A list of types, interned: a function's parameters.
pub(crate) type TysId = Id<[TyId]>;
/// A tuple's fields, interned in the order of their names' text, so two tuples of one set of
/// fields are one type whatever order each was written in.
pub(crate) type TupleId = Id<[TupleField]>;
/// The arguments of a generic definition, interned: a type's or an instance's.
pub type ArgsId = Id<[Arg]>;
/// Positions in a row, in their order. Interned.
pub(crate) type PositionsId = Id<[u32]>;

/// A type. Interned, so two types are equal exactly when their ids are.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum TyKind {
    Bool,
    /// A character, one of Unicode's scalar values.
    Char,
    Int(IntType),
    Float(FloatType),
    /// `()`
    Unit,
    /// The type with no value, taken wherever any type is expected.
    Never,
    /// UTF-8 text, which a reference reaches: its length is the reference's.
    Str,
    /// A struct or an enum, with an argument for each of its generic parameters.
    Adt {
        def: DefId,
        args: ArgsId,
    },
    /// A tuple of one field or more: `()` is `Unit`.
    Tuple(TupleId),
    /// `Array[T, N]`: `len` values of `elem`, one after another. `len` is a `usize`: a
    /// number, a value parameter of the body being read, or one being inferred.
    Array {
        elem: TyId,
        len: ValueId,
    },
    /// `[T]`: any number of values of `elem`, one after another, which a reference reaches:
    /// their number is the reference's.
    Slice(TyId),
    /// `&T` or `&mut T`. One to an error is the error itself, so a type with something wrong
    /// in it is wrong whole.
    Ref {
        mutability: Mutability,
        pointee: TyId,
    },
    /// `*T` or `*mut T`: an address, copied, which owns nothing and holds no loan. What it
    /// points to is read and written in `unsafe` code alone.
    Ptr {
        mutability: Mutability,
        pointee: TyId,
    },
    /// `dyn Trait`: a value of any type that implements the trait, which a reference reaches
    /// with the trait's functions for that type.
    Dyn(DynTy),
    /// `fn(A) -> R`: a closure of any captures, or a function, that takes `A` and returns
    /// `R`. A reference reaches it with the code for its captures, as a `dyn`; held by value
    /// it is two words, where its captures are and that code, and whoever holds it owns the
    /// captures where their writer keeps them, to call it once.
    Fn(FnTy),
    /// The value a closure, `def`, makes of what it captures: a struct of its captures, which
    /// `Program::closure_captures` gives as a tuple, and of no other type.
    Closure(ClosureTy),
    /// A generic parameter of the declaration or the body being read.
    Param(ParamTy),
    /// `T.Output`: the type an impl of a trait gives an associated type, where its arguments
    /// say no impl yet, as under a bound. One whose arguments name an impl is that impl's.
    Assoc(AssocTy),
    /// A type that nothing has stated yet, inside one body's inference: a number literal's,
    /// or a generic argument to be inferred.
    Infer(InferVar),
    /// Where an error is already reported. It matches every type, so nothing more is.
    Error,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct InferVar {
    pub(crate) kind: VarKind,
    /// Its position among the variables of its body.
    pub(crate) index: u32,
}

/// What a type nothing has stated yet can be.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub(crate) enum VarKind {
    /// An integer type: a number literal's with no point and no exponent.
    Int,
    /// A float type: one with either.
    Float,
    /// Any type: a generic argument's.
    Any,
}

/// The trait of a `dyn Trait`, `def`, with the arguments of its parameters after `Self`, which
/// is the type the value has.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct DynTy {
    pub(crate) def: DefId,
    pub(crate) args: ArgsId,
    pub(crate) threads: ThreadMarks,
}

impl DynTy {
    /// The `dyn` with no marks of threads, whose tables are its own too.
    pub(crate) const fn unmarked(self) -> Self {
        Self {
            threads: ThreadMarks::NONE,
            ..self
        }
    }
}

/// What a `fn` type says beside the types it takes and returns: two that differ in it are two
/// types, whatever is put in for their parameters.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub(crate) struct FnHead {
    /// The parameters the result lives no longer than, as a `Signature` has them.
    pub(crate) result_from: Id<[ResultSource]>,
    pub(crate) threads: ThreadMarks,
}

/// What a `fn` type takes and returns.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct FnTy {
    pub(crate) head: FnHead,
    pub(crate) params: TysId,
    pub(crate) ret: TyId,
    /// The regions of the result that an argument put in for a type parameter brought: they are
    /// the same at each call, and none is of what the call is given. Each other one the type's
    /// declaration writes, so it is of the call's arguments, as Rust's
    /// `for<'a> Fn(&'a A) -> &'a B` parts them.
    pub(crate) given: PositionsId,
    /// The regions of the parameters that such an argument brought, counted among those of all of
    /// them in their order. What a call gives there the closure may keep, so it lives as long as
    /// the type says. Each other one is of a reference the declaration writes, which stands for
    /// any and may end with the call.
    pub(crate) given_params: PositionsId,
}

/// What a type that hides the value behind it says of threads at its end: `+ Send`, `+ Sync`.
/// Each value taken as one of the type is so.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub(crate) struct ThreadMarks {
    pub(crate) is_send: bool,
    pub(crate) is_sync: bool,
}

impl ThreadMarks {
    pub(crate) const NONE: Self = Self {
        is_send: false,
        is_sync: false,
    };

    pub(crate) const BOTH: Self = Self {
        is_send: true,
        is_sync: true,
    };

    pub(crate) const fn has(self, which: ThreadTrait) -> bool {
        match which {
            ThreadTrait::Send => self.is_send,
            ThreadTrait::Sync => self.is_sync,
        }
    }

    /// Whether these are all that `others` are.
    pub(crate) const fn cover(self, others: Self) -> bool {
        (self.is_send || !others.is_send) && (self.is_sync || !others.is_sync)
    }
}

/// The two traits of the library that a type implements by what it holds.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub(crate) enum ThreadTrait {
    /// A value moves to another thread.
    Send,
    /// Two threads share a `&` to a value.
    Sync,
}

/// A closure, `def`, in an instance of the function it is written in, whose arguments are
/// `args`: what its captures' types are written with.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct ClosureTy {
    pub(crate) def: DefId,
    pub(crate) args: ArgsId,
}

/// An associated type of a trait, `item`, for the trait's arguments `args`, `Self` the first.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct AssocTy {
    pub(crate) item: DefId,
    pub(crate) args: ArgsId,
}

/// A generic parameter, by its position among its definition's: a function of an `impl`
/// block has the block's first, then its own. Its name is what a type prints.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct ParamTy {
    pub(crate) index: u32,
    pub(crate) name: Symbol,
    pub(crate) marks: Marks,
}

/// What a type parameter takes that one with no mark refuses.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub(crate) struct Marks {
    pub(crate) closing: Closing,
    pub(crate) sizing: Sizing,
}

impl Marks {
    /// Those of a parameter with no mark.
    pub(crate) const NONE: Self = Self {
        closing: Closing::Dropped,
        sizing: Sizing::Sized,
    };

    /// Whether these take every type that `other` do.
    pub(crate) fn takes_all_of(self, other: Self) -> bool {
        (self.closing == Closing::MustClose || other.closing == Closing::Dropped)
            && (self.sizing == Sizing::Unsized || other.sizing == Sizing::Sized)
    }
}

/// Whether a type parameter takes a type whose values have no size it states, `Str`, `[T]`,
/// `dyn Trait` or `fn(…)`: one marked `@unsized` does, and the generic body reaches its values
/// through a reference or a pointer alone.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub(crate) enum Sizing {
    Sized,
    Unsized,
}

/// Whether a type parameter takes a must-close type: one marked `@must_close` does, and its
/// values are held to the rule a must-close value is in the generic body.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub(crate) enum Closing {
    Dropped,
    MustClose,
}

/// An argument of a generic definition: a type for a type parameter, a value for a
/// `comptime` one.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Arg {
    Ty(TyId),
    Value(ValueId),
}

/// A field of a tuple.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct TupleField {
    pub(crate) name: Symbol,
    pub(crate) ty: TyId,
}
