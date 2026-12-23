use collections::Id;
use syntax::{Mutability, NodeId, Safety};

use crate::program::def::DefId;
use crate::program::lazy::Lazy;
use crate::program::module::ModuleId;
use crate::program::trait_ref::TraitRef;
use crate::program::ty::TyId;

pub(crate) type ImplId = Id<ImplBlock>;

/// An `impl` block: the functions of a type, or a type's impl of a trait.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct ImplBlock {
    pub(crate) module: ModuleId,
    /// The block in the tree of the module's file; for an impl `@derive` stands for, the
    /// trait the marker names.
    pub(crate) node: NodeId,
    pub(crate) of: ImplOf,
}

/// What an `impl` block gives.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum ImplOf {
    /// The functions of a type or of an effect, with no trait.
    Type {
        mark: ImplMark,
        /// The type, read once every module's names are known.
        target: Lazy<Owner>,
    },
    /// An impl of a trait: written, or what `@derive(Trait)` on the struct or the enum
    /// `derived` stands for.
    Trait {
        derived: Option<DefId>,
        /// Whether it is an `unsafe impl`.
        safety: Safety,
        /// The trait and its arguments, the type first, read once every module's names are
        /// known.
        header: Lazy<TraitRef>,
    },
}

/// What an `impl` block of a type's functions is marked with, which says what type it may be
/// for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum ImplMark {
    /// No marker: a struct or an enum of its own module.
    Own,
    /// `@lang`: a built-in type, whose functions are the library's.
    Lang,
}

/// The type whose functions a block holds.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub(crate) enum Owner {
    /// A struct or an enum.
    Adt(DefId),
    /// A built-in type with no parameter, as `i32`, under `@lang`.
    Builtin(TyId),
    /// `Str`, under `@lang`.
    Str,
    /// `[T]`, under `@lang`, for every type of its values.
    Slice,
    /// `Array[T, N]`, under `@lang`, for every element type and length.
    Array,
    /// `*T` or `*mut T`, under `@lang`, for every type it points to.
    Ptr(Mutability),
    /// An effect, which is no type: its functions are called by its name, and have no `Self`.
    Effect(DefId),
}

impl ImplBlock {
    /// The header of an impl of a trait, read and without an error.
    pub(crate) const fn header(&self) -> Option<TraitRef> {
        match self.of {
            ImplOf::Trait {
                header: Lazy::Done(Ok(header)),
                ..
            } => Some(header),
            _ => None,
        }
    }
}
