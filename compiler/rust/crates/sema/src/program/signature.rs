use collections::Id;
use syntax::Safety;

use crate::program::result_source::ResultSource;
use crate::program::ty::{PositionsId, TyId, TysId};
use crate::program::used_effect::EffectsId;

/// What a function's declaration states of its types.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Signature {
    /// Those written, then one for each effect it is passed the implementation of, in the
    /// order of `effects`: `&T` of its generic parameter under `impl`, `&dyn E` under `dyn`.
    pub(crate) params: TysId,
    pub(crate) ret: TyId,
    /// Whether its first parameter is the `self` of a method, so it is called on a value.
    pub(crate) has_receiver: bool,
    /// Whether it is called only in an `unsafe` block.
    pub(crate) safety: Safety,
    pub(crate) arity: Arity,
    pub(crate) effects: EffectsId,
    /// The parameters the result lives no longer than, in their order: none where it holds
    /// no reference, or where it refers to the program's constant data. They are settled by the
    /// types the declaration writes, and stay as arguments are put in for its parameters.
    pub(crate) result_from: Id<[ResultSource]>,
    /// The regions of the result of a closure that are of no parameter of its own, but of what
    /// it captures by reference, as its `fn` type says: none of any other function's.
    pub(crate) given: PositionsId,
}

/// Whether a call gives a function exactly its parameters, or more past them.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Arity {
    Fixed,
    /// `...` after the last parameter, of an external function: each argument past the
    /// parameters is a number or a raw pointer, of its own type.
    Variadic,
}

/// What the trait's own signature states of the result of an impl's function.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct ImplResult {
    /// Its type by it, in the trait's own parameters.
    pub(crate) declared: TyId,
    /// What a region of what the impl gives for an associated type or a parameter there
    /// depends on, as a caller that knows the trait alone holds it to: what the type that
    /// implements it refers to, where the function takes a `self`.
    pub(crate) from: Id<[ResultSource]>,
}
