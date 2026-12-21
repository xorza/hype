use hype_collections::Id;
use hype_syntax::Safety;

use crate::program::ty::{TyId, TysId};

/// What a function's declaration states of its types.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Signature {
    pub(crate) params: TysId,
    pub(crate) ret: TyId,
    /// Whether its first parameter is the `self` of a method, so it is called on a value.
    pub(crate) has_receiver: bool,
    /// Whether it is called only in an `unsafe` block.
    pub(crate) safety: Safety,
    pub(crate) arity: Arity,
    /// The parameters the result lives no longer than, in their order: none where it holds
    /// no reference, or where it refers to the program's constant data.
    pub(crate) result_from: Id<[ResultSource]>,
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
}
