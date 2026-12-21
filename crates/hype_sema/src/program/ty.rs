use hype_collections::Id;
use hype_syntax::{FloatType, IntType, Mutability};

use crate::program::def::DefId;
use crate::program::package::Symbol;

pub type TyId = Id<TyKind>;
/// A list of types, interned: a function's parameters.
pub(crate) type TysId = Id<[TyId]>;
/// A tuple's fields, interned in the order of their names' text, so two tuples of one set of
/// fields are one type whatever order each was written in.
pub(crate) type TupleId = Id<[TupleField]>;

/// A type. Interned, so two types are equal exactly when their ids are.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum TyKind {
    Bool,
    Int(IntType),
    Float(FloatType),
    /// `()`
    Unit,
    /// The type with no value, taken wherever any type is expected.
    Never,
    /// UTF-8 text, which a reference reaches: its length is the reference's.
    Str,
    /// A struct or an enum.
    Adt {
        def: DefId,
    },
    /// A tuple of one field or more: `()` is `Unit`.
    Tuple(TupleId),
    /// `&T` or `&mut T`. One to an error is the error itself, so a type with something wrong
    /// in it is wrong whole.
    Ref {
        mutability: Mutability,
        pointee: TyId,
    },
    /// The type of a number literal that nothing has stated yet, inside one body's inference.
    Infer(InferVar),
    /// Where an error is already reported. It matches every type, so nothing more is.
    Error,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct InferVar {
    pub(crate) kind: LiteralKind,
    /// Its position among the variables of its body.
    pub(crate) index: u32,
}

/// What a number literal with no suffix can be.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub(crate) enum LiteralKind {
    /// No point and no exponent.
    Int,
    Float,
}

/// A field of a tuple.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct TupleField {
    pub(crate) name: Symbol,
    pub(crate) ty: TyId,
}
