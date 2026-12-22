use hype_collections::Id;
use hype_syntax::Safety;

use crate::program::effect::EffectsId;
use crate::program::ty::{PositionsId, TyId, TysId};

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
    /// The parameters `from` names, by which `result_from` is not the rule's: none where nothing
    /// is written.
    pub(crate) from: PositionsId,
    /// The parameters the result lives no longer than, in their order: none where it holds
    /// no reference, or where it refers to the program's constant data.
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

/// A parameter a function's result depends on, by its position.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub(crate) enum ResultSource {
    /// The result lives no longer than the borrow the parameter, a reference, is.
    Borrow(u32),
    /// The result lives no longer than what the parameter's type refers to: what a view
    /// refers to, through the reference to it or in it.
    Inner(u32),
    /// The result lives no longer than anything the parameter, given by value, refers to: of
    /// an impl's `self`, whose `Self` may be a reference.
    Whole(u32),
}

impl ResultSource {
    pub(crate) const fn param(self) -> u32 {
        match self {
            Self::Borrow(nth) | Self::Inner(nth) | Self::Whole(nth) => nth,
        }
    }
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
