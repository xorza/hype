use source::Location;
use syntax::{IntType, NodeId};

use crate::program::lazy::Lazy;
use crate::program::package::Symbol;
use crate::program::reported::Reported;
use crate::program::ty::{Marks, TyId};

/// A generic parameter of a function, a struct, an enum or an `impl` block.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct GenericParam {
    pub(crate) name: Symbol,
    pub(crate) kind: GenericKind,
    /// Its declaration, in the tree of its definition's file.
    pub(crate) node: NodeId,
    pub(crate) origin: ParamOrigin,
    /// How a struct's or an enum's fields hold it, found once every one's fields are read.
    pub(crate) held: Held,
}

/// What declares a generic parameter.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum ParamOrigin {
    /// A list of generic parameters, or a trait, whose `Self` it is.
    Written,
    /// `uses E` of its function: the type of the implementation, which no argument is
    /// written for. Those of a function stand after the ones written, in the order of the
    /// effects.
    Effect,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum GenericKind {
    /// A type parameter, with the type a type written without its argument takes, where the
    /// parameter has one: `A = Heap`.
    Ty {
        default: Option<TyDefault>,
        marks: Marks,
    },
    /// A `comptime` parameter, a value of an integer type: none where the type written is
    /// another, which is reported.
    Value(Result<IntType, Reported>),
}

impl GenericKind {
    /// Whether a parameter of this kind takes every argument that one of `other` does, as an
    /// impl's function has to of its trait's.
    pub(crate) fn takes_all_of(self, other: Self) -> bool {
        match (self, other) {
            (Self::Ty { marks, .. }, Self::Ty { marks: of, .. }) => marks.takes_all_of(of),
            (Self::Value(Ok(own)), Self::Value(Ok(of))) => own == of,
            // What is wrong with it is reported.
            (Self::Value(_), Self::Value(_)) => true,
            (Self::Ty { .. }, Self::Value(_)) | (Self::Value(_), Self::Ty { .. }) => false,
        }
    }
}

/// The type a parameter takes where a type is written without its argument: written at
/// `node`, read when first taken, in the scope of the parameters before it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct TyDefault {
    pub(crate) node: NodeId,
    pub(crate) ty: Lazy<TyId>,
}

/// A parameter of a struct or an enum marked `@exact`, by its place in `Program::generic_params`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct ExactParam {
    pub(crate) param: u32,
    pub(crate) at: Location,
}

/// How the fields of a struct or an enum hold a type parameter: what its argument's values
/// and regions are to the type's.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub(crate) struct Held {
    /// A field holds a value of it, by itself or in a struct, an enum or a tuple: a type that
    /// holds itself through it holds itself by value.
    pub(crate) by_value: bool,
    /// It stands behind a `&mut`, a `fn` takes it, it is marked `@exact` or no field uses it, so a
    /// region it has is one with the type's, as a `&mut T`'s is with `T`'s.
    pub(crate) invariant: bool,
    /// It stands behind a reference, which every region it has outlives.
    pub(crate) lent: bool,
    /// A field names it, not only as an argument that its type does not use.
    pub(crate) is_used: bool,
}

impl Held {
    /// How a field that is the parameter holds it.
    pub(crate) const BY_VALUE: Self = Self {
        by_value: true,
        invariant: false,
        lent: false,
        is_used: true,
    };

    /// What two fields hold of it together.
    pub(crate) const fn join(self, other: Self) -> Self {
        Self {
            by_value: self.by_value || other.by_value,
            invariant: self.invariant || other.invariant,
            lent: self.lent || other.lent,
            is_used: self.is_used || other.is_used,
        }
    }
}
