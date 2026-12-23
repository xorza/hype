//! What the result of a function or a `fn` type lives no longer than, and the rule of `DESIGN.md`
//! that says it where no `from` does.

use alloc::vec;
use alloc::vec::Vec;

use collections::Id;

use crate::program::Program;
use crate::program::def::DefId;
use crate::program::ty::TyId;

/// A parameter a result depends on, by its position.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub(crate) enum ResultSource {
    /// The result lives no longer than the parameter: than the borrow a reference is, and than
    /// anything a value of another type refers to.
    Param(u32),
    /// The result lives no longer than what the value behind the parameter, a reference, refers
    /// to, and may outlive the reference: what `inner(self)` names.
    Inner(u32),
}

/// Whose result it is, by which the rule goes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum ResultOf {
    /// A function's with no `self`, or a `fn` type's: the one parameter that holds a reference.
    Function,
    /// A method's: its `self`, whatever else it takes.
    Method,
    /// An operation's of an effect: the one that holds a reference but its `self`, the
    /// implementation, which the next operation may change.
    Operation,
}

impl ResultSource {
    pub(crate) const fn param(self) -> u32 {
        match self {
            Self::Param(nth) | Self::Inner(nth) => nth,
        }
    }

    /// The same of the parameter at `nth`.
    pub(crate) const fn at(self, nth: u32) -> Self {
        match self {
            Self::Param(_) => Self::Param(nth),
            Self::Inner(_) => Self::Inner(nth),
        }
    }
}

impl Program {
    /// The sources of a result that refers to nothing lent: the first list, as
    /// [`check_into`](Self::check_into) interns it first.
    pub(crate) const NO_SOURCES: Id<[ResultSource]> = Id::new(0);

    /// Whose result that of the function `def` is, with a `self` or not.
    pub(crate) fn result_of(&self, def: DefId, has_receiver: bool) -> ResultOf {
        match has_receiver {
            false => ResultOf::Function,
            true if self.operation_of(def).is_some() => ResultOf::Operation,
            true => ResultOf::Method,
        }
    }

    /// The parameters that a result of the type `ret` may be meant to depend on, of a declaration
    /// that writes the parameters `params`: none where it holds no reference, and else a method's
    /// `self`, or each parameter that holds a reference by its type as it is written. A type
    /// parameter counts for nothing, whatever is put in for it. Where they are several, the rule
    /// says nothing, and `from` names them.
    pub(crate) fn sources_meant(
        &self,
        params: &[TyId],
        ret: TyId,
        of: ResultOf,
    ) -> Vec<ResultSource> {
        if self.region_count(ret) == 0 {
            return Vec::new();
        }
        let first = match of {
            ResultOf::Method => return vec![ResultSource::Param(0)],
            ResultOf::Function => 0,
            ResultOf::Operation => 1,
        };
        let params = (0..).zip(params).skip(first);
        params
            .filter(|&(_, &ty)| self.region_count(ty) > 0)
            .map(|(nth, _)| ResultSource::Param(nth))
            .collect()
    }

    /// Whether a declaration with no `from` says that its result depends on `sources`.
    pub(crate) fn is_by_rule(
        &self,
        sources: &[ResultSource],
        params: &[TyId],
        ret: TyId,
        of: ResultOf,
    ) -> bool {
        sources.len() <= 1 && self.sources_meant(params, ret, of) == sources
    }

    /// The parameters a closure's function depends on by `sources`, those of its `fn` type: one
    /// further each, after its captures.
    pub(crate) fn past_captures(&mut self, sources: Id<[ResultSource]>) -> Id<[ResultSource]> {
        let past: Vec<ResultSource> = self.closure_sources(sources).collect();
        self.result_sources.intern(&past)
    }

    /// What [`Self::past_captures`] finds, before it is kept.
    pub(crate) fn closure_sources(
        &self,
        sources: Id<[ResultSource]>,
    ) -> impl Iterator<Item = ResultSource> + '_ {
        let sources = self.result_sources[sources].iter();
        sources.map(|source| source.at(source.param() + 1))
    }
}
