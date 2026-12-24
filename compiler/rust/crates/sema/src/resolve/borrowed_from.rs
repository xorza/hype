//! What `from` after the type of a result names: the parameters it borrows from, and the effects
//! whose implementations it refers to.

use alloc::vec::Vec;

use collections::{Id, index};
use syntax::{Node, NodeId, NodeList, TokenId};

use crate::program::Program;
use crate::program::def::DefId;
use crate::program::error::SemaError;
use crate::program::error::borrow_error::{BorrowError, FromWhy};
use crate::program::error::resolve_error::ResolveError;
use crate::program::reported::Reported;
use crate::program::result_source::{ResultOf, ResultSource};
use crate::program::ty::{TyId, TyKind};
use crate::resolve::Resolver;

/// What is written after the parameters of a `fn` type: its result, `()` where it has none, and
/// the names after `from`.
#[derive(Debug, Clone, Copy)]
pub(super) struct Returned {
    pub(super) ret: Option<NodeId>,
    pub(super) from: NodeList,
}

/// The parameters `from` may name.
#[derive(Debug, Clone, Copy)]
pub(super) struct FromParams<'a> {
    /// The name of each, `None` where a `fn` type has none.
    pub(super) names: &'a [Option<TokenId>],
    /// The effects whose implementations the caller passes, after them.
    pub(super) effects: &'a [DefId],
    /// The type of each parameter, and of what is passed for each effect.
    pub(super) tys: &'a [TyId],
    pub(super) of: FromOf,
}

/// Whose result `from` stands after, by what its `self` is.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum FromOf {
    /// A function with no `self`, or a method of a type, whose own says what it holds.
    Function,
    /// A trait's method, whose `self` may be a type that holds references.
    Trait,
    /// An operation of an effect, whose `self` no result refers to.
    Operation,
}

impl Resolver<'_> {
    /// What `from` names for a result of the type `ret`, in the order of the parameters, none of
    /// them for `static`: `None` where nothing is written.
    pub(super) fn named_sources(
        &mut self,
        from: NodeList,
        params: FromParams<'_>,
        ret: TyId,
    ) -> Result<Option<Id<[ResultSource]>>, Reported> {
        if from.is_empty() {
            return Ok(None);
        }
        if self.program.types[ret] != TyKind::Error && self.program.region_count(ret) == 0 {
            let at = self.at_run(self.nth(from, 0), self.nth(from, from.len() - 1));
            let why = FromWhy::NoResult;
            return Err(self.error(SemaError::Borrow(BorrowError::From { why, at })));
        }
        let mut sources: Vec<(ResultSource, NodeId)> =
            Vec::with_capacity(index::to_usize(from.len()));
        for nth in 0..from.len() {
            let written = self.nth(from, nth);
            let at = self.at(written);
            let (node, names_inner) = match self.node(written) {
                Node::Static if from.len() == 1 => return Ok(Some(Program::NO_SOURCES)),
                Node::Static => {
                    let why = FromWhy::StaticBeside;
                    return Err(self.error(SemaError::Borrow(BorrowError::From { why, at })));
                }
                Node::Inner { param } => (param, true),
                _ => (written, false),
            };
            let Some(position) = self.position_named(params, node) else {
                let name = self.symbol(self.first_token(node));
                let why = FromWhy::NoParam(name);
                return Err(self.error(SemaError::Borrow(BorrowError::From { why, at })));
            };
            let param = index::from_usize(position);
            let is_param = |(source, _): &&(ResultSource, NodeId)| source.param() == param;
            if let Some(&(_, first)) = sources.iter().find(is_param) {
                let first = self.at(first);
                return Err(
                    self.error(SemaError::Resolve(ResolveError::WrittenTwice { at, first }))
                );
            }
            if let Some(why) = self.refused(params, node, names_inner, position) {
                return Err(self.error(SemaError::Borrow(BorrowError::From { why, at })));
            }
            let source = if names_inner {
                ResultSource::Inner(param)
            } else {
                ResultSource::Param(param)
            };
            sources.push((source, written));
        }
        sources.sort_unstable_by_key(|(source, _)| source.param());
        let sources: Vec<ResultSource> = sources.iter().map(|&(source, _)| source).collect();
        Ok(Some(self.program.result_sources.intern(&sources)))
    }

    /// The parameter or the effect of the name at `node`, by its position.
    fn position_named(&self, params: FromParams<'_>, node: NodeId) -> Option<usize> {
        let name = self.token_text(self.first_token(node));
        let written =
            |&token: &Option<TokenId>| token.is_some_and(|token| self.token_text(token) == name);
        params.names.iter().position(written).or_else(|| {
            let is_named = |&effect: &DefId| self.program.name(effect) == name;
            let mut effects = params.effects.iter().copied();
            let nth = effects.position(|effect| is_named(&effect))?;
            // Two of one name, of two modules, are told apart by no word here.
            (!effects.any(|effect| is_named(&effect))).then_some(params.names.len() + nth)
        })
    }

    /// Why no result borrows from the parameter at `position`, named at `node`, by `inner` where
    /// `names_inner`, where one does not.
    fn refused(
        &mut self,
        params: FromParams<'_>,
        node: NodeId,
        names_inner: bool,
        position: usize,
    ) -> Option<FromWhy> {
        if let Some(nth) = position.checked_sub(params.names.len()) {
            let effect = params.effects[nth];
            return if names_inner {
                Some(FromWhy::InnerEffect(effect))
            } else {
                (!self.program.is_shared_effect(effect)).then_some(FromWhy::Effect(effect))
            };
        }
        let is_self = position == 0 && self.token_text(self.first_token(node)) == "self";
        if is_self && params.of == FromOf::Operation {
            return Some(FromWhy::Implementation);
        }
        let is_of_trait = is_self && params.of == FromOf::Trait;
        let ty = params.tys[position];
        match self.program.types[ty] {
            TyKind::Error => None,
            TyKind::Ref { .. } if !names_inner => None,
            TyKind::Ref { pointee, .. } => {
                (!is_of_trait && !self.may_refer(pointee)).then_some(FromWhy::NoReference(pointee))
            }
            _ if names_inner => {
                let name = self.symbol(self.first_token(node));
                Some(FromWhy::InnerByValue(name))
            }
            _ => (!is_of_trait && !self.may_refer(ty)).then_some(FromWhy::NoReference(ty)),
        }
    }

    /// Whether a value of the type may refer to anything: it holds a reference, or a value of a
    /// type parameter, which may be one.
    fn may_refer(&self, ty: TyId) -> bool {
        let mut may = self.program.region_count(ty) > 0;
        self.program.params_in(ty, &mut |_| may = true);
        may
    }

    /// What the result of the type `ret` of a declaration depends on, which writes parameters of
    /// the types `written`: `named`, what `from` names, and the parameters that may be meant where
    /// none is written. One that says what the rule of `DESIGN.md` for `of` does is an error.
    pub(super) fn declared_sources(
        &mut self,
        from: NodeList,
        named: Option<Id<[ResultSource]>>,
        written: &[TyId],
        ret: TyId,
        of: ResultOf,
    ) -> Result<Id<[ResultSource]>, Reported> {
        let meant = self.program.sources_meant(written, ret, of);
        let is_known = meant.len() <= 1;
        let meant = self.program.result_sources.intern(&meant);
        match named {
            None => Ok(meant),
            Some(named) if is_known && named == meant => {
                let at = self.at_run(self.nth(from, 0), self.nth(from, from.len() - 1));
                let why = FromWhy::Known;
                Err(self.error(SemaError::Borrow(BorrowError::From { why, at })))
            }
            Some(named) => Ok(named),
        }
    }

    /// Reports a declaration of the parameters `params` and the result `returned`, which writes no
    /// `from`, where `sources`, the parameters that may be meant, are several. Gives back whether
    /// it did: nothing else is wrong with its result then.
    pub(super) fn reports_several(
        &mut self,
        params: NodeList,
        returned: Returned,
        sources: Id<[ResultSource]>,
    ) -> bool {
        let is_said = !returned.from.is_empty() || self.program.result_sources[sources].len() <= 1;
        let Some(ret) = returned.ret.filter(|_| !is_said) else {
            return false;
        };
        self.error(SemaError::Borrow(BorrowError::SeveralSources {
            file: self.file,
            params,
            ret,
            sources,
        }));
        true
    }

    /// What the result of a `fn` type depends on, of the parameters `names`,
    /// the effects `effects`, the types `tys` of both and the result `ret`: each parameter that
    /// has a name is one `from` names.
    pub(super) fn fn_from(
        &mut self,
        from: NodeList,
        names: &[Option<TokenId>],
        effects: &[DefId],
        tys: &[TyId],
        ret: TyId,
    ) -> Result<Id<[ResultSource]>, Reported> {
        let params = FromParams {
            names,
            effects,
            tys,
            of: FromOf::Function,
        };
        let named = self.named_sources(from, params, ret)?;
        let sources = named.map_or(&[][..], |named| &self.program.result_sources[named]);
        let is_named = |nth: u32| sources.iter().any(|source| source.param() == nth);
        let mut unnamed = (0..).zip(names).filter(|&(nth, _)| !is_named(nth));
        if let Some(name) = unnamed.find_map(|(_, &name)| name) {
            let at = self.at_token(name);
            let why = FromWhy::Unnamed;
            return Err(self.error(SemaError::Borrow(BorrowError::From { why, at })));
        }
        let written = &tys[..names.len()];
        self.declared_sources(from, named, written, ret, ResultOf::Function)
    }
}
