use syntax::NodeId;

use crate::program::def::DefId;
use crate::program::impl_block::ImplId;
use crate::program::ty::{ArgsId, TyId};

/// A trait with an argument for each of its parameters, `Self` the first: what a bound asks of
/// a type, and what an impl gives one.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub(crate) struct TraitRef {
    pub(crate) def: DefId,
    pub(crate) args: ArgsId,
}

/// A bound a definition or an `impl` block states of its parameters: `T: Eq` and `Self: Eq` of
/// a trait's own are `Eq[T]` and `Eq[Self]`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Bound {
    pub(crate) trait_ref: TraitRef,
    /// Where it is written, in the tree of the file of what states it.
    pub(crate) node: NodeId,
}

/// An associated type that its trait, `trait_def`, bounds.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct BoundedAssoc {
    pub(crate) trait_def: DefId,
    pub(crate) item: DefId,
}

/// A bound that names no trait, which is reported: what it would give the type `ty` is not known.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct UnreadBound {
    pub(crate) of: BoundsOf,
    pub(crate) ty: TyId,
}

/// What states a bound.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum BoundsOf {
    Def(DefId),
    Impl(ImplId),
}
