use hype_collections::Id;
use hype_syntax::NodeId;

use crate::program::def::DefId;
use crate::program::lazy::Lazy;
use crate::program::module::ModuleId;
use crate::program::ty::TyId;

pub(crate) type ImplId = Id<ImplBlock>;

/// An `impl` block: the functions of a type.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct ImplBlock {
    pub(crate) module: ModuleId,
    /// The block in the tree of the module's file.
    pub(crate) node: NodeId,
    pub(crate) mark: ImplMark,
    /// The type it is for, read once every module's names are known.
    pub(crate) target: Lazy<Owner>,
}

/// What an `impl` block is marked with, which says what type it may be for.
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
    /// `Array[T, N]`, under `@lang`, for every element type and length.
    Array,
}
