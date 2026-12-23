//! What `from` after the type of a result names: the parameters it borrows from, and the effects
//! whose implementations it refers to.

use alloc::vec::Vec;

use collections::{Id, index};
use syntax::{Node, NodeId, NodeList, TokenId};

use crate::program::Program;
use crate::program::def::DefId;
use crate::program::error::{FromWhy, SemaError};
use crate::program::reported::Reported;
use crate::program::signature::ResultSource;
use crate::program::ty::{FnTy, PositionsId, ThreadMarks, TyId, TyKind};
use crate::resolve::Resolver;

/// What is written after the parameters of a `fn` type: its result, `()` where it has none, and
/// the names after `from`.
#[derive(Debug, Clone, Copy)]
pub(super) struct Returned {
    pub(super) ret: Option<NodeId>,
    pub(super) from: NodeList,
}

/// What `from` names.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) struct FromNamed {
    /// The positions of the parameters: none where nothing is written.
    pub(super) params: PositionsId,
    /// Whether the first is named by `inner(self)`.
    pub(super) is_inner: bool,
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
    /// The parameters that `from` names for a result of the type `ret`.
    pub(super) fn named_sources(
        &mut self,
        from: NodeList,
        params: FromParams<'_>,
        ret: TyId,
    ) -> Result<FromNamed, Reported> {
        let mut is_inner = false;
        if from.is_empty() {
            return Ok(FromNamed {
                params: Program::NO_POSITIONS,
                is_inner,
            });
        }
        if self.program.types[ret] != TyKind::Error && self.program.region_count(ret) == 0 {
            let at = self.at_run(self.nth(from, 0), self.nth(from, from.len() - 1));
            let why = FromWhy::NoResult;
            return Err(self.error(SemaError::From { why, at }));
        }
        let mut positions: Vec<(u32, NodeId)> = Vec::with_capacity(index::to_usize(from.len()));
        for nth in 0..from.len() {
            let node = self.nth(from, nth);
            let at = self.at(node);
            let (node, names_inner) = match self.node(node) {
                Node::Inner { param } => (param, true),
                _ => (node, false),
            };
            let name = self.token_text(self.first_token(node));
            let written = |&token: &Option<TokenId>| {
                token.is_some_and(|token| self.token_text(token) == name)
            };
            let position = params.names.iter().position(written).or_else(|| {
                let is_named = |&effect: &DefId| self.program.name(effect) == name;
                let mut effects = params.effects.iter().copied();
                let nth = effects.position(|effect| is_named(&effect))?;
                // Two of one name, of two modules, are told apart by no word here.
                (!effects.any(|effect| is_named(&effect))).then_some(params.names.len() + nth)
            });
            let Some(position) = position else {
                let name = self.symbol(self.first_token(node));
                let why = FromWhy::NoParam(name);
                return Err(self.error(SemaError::From { why, at }));
            };
            if let Some(nth) = position.checked_sub(params.names.len())
                && !self.program.is_shared_effect(params.effects[nth])
            {
                let why = FromWhy::Effect(params.effects[nth]);
                return Err(self.error(SemaError::From { why, at }));
            }
            let is_self = position == 0 && name == "self";
            let ty = params.tys[position];
            let position = index::from_usize(position);
            if let Some(&(_, first)) = positions.iter().find(|&&(other, _)| other == position) {
                let first = self.at(first);
                return Err(self.error(SemaError::WrittenTwice { at, first }));
            }
            let why = match params.of {
                FromOf::Operation if is_self => Some(FromWhy::Implementation),
                _ if names_inner && !is_self => Some(FromWhy::InnerOther),
                of => match self.program.types[ty] {
                    TyKind::Ref { pointee, .. } if names_inner => {
                        let is_known = of != FromOf::Trait && !self.may_refer(pointee);
                        is_known.then_some(FromWhy::NoReference(pointee))
                    }
                    TyKind::Ref { .. } | TyKind::Error => None,
                    _ if names_inner => Some(FromWhy::InnerByValue),
                    _ if of == FromOf::Trait && is_self || self.may_refer(ty) => None,
                    _ => Some(FromWhy::NoReference(ty)),
                },
            };
            if let Some(why) = why {
                return Err(self.error(SemaError::From { why, at }));
            }
            is_inner |= names_inner;
            positions.push((position, node));
        }
        positions.sort_unstable_by_key(|&(position, _)| position);
        let positions: Vec<u32> = positions.iter().map(|&(position, _)| position).collect();
        Ok(FromNamed {
            params: self.program.positions.intern(&positions),
            is_inner,
        })
    }

    /// Whether a value of the type may refer to anything: it holds a reference, or a value of a
    /// type parameter, which may be one.
    fn may_refer(&self, ty: TyId) -> bool {
        let mut may = self.program.region_count(ty) > 0;
        self.program.params_in(ty, &mut |_| may = true);
        may
    }

    /// What `sources`, a function's by what `from` names, is, where the rule of `DESIGN.md` says
    /// `by_rule`: an error where that is the same.
    pub(super) fn beside_the_rule(
        &mut self,
        from: NodeList,
        sources: Id<[ResultSource]>,
        by_rule: Id<[ResultSource]>,
    ) -> Result<Id<[ResultSource]>, Reported> {
        if sources != by_rule {
            return Ok(sources);
        }
        let at = self.at_run(self.nth(from, 0), self.nth(from, from.len() - 1));
        let why = FromWhy::Known;
        Err(self.error(SemaError::From { why, at }))
    }

    /// What `from` names in a `fn` type of the parameters `names`, the effects `effects`, the types
    /// `tys` of both and the result `ret`: each parameter that has a name is one it names.
    pub(super) fn fn_from(
        &mut self,
        from: NodeList,
        names: &[Option<TokenId>],
        effects: &[DefId],
        tys: &[TyId],
        ret: TyId,
    ) -> Result<PositionsId, Reported> {
        let params = FromParams {
            names,
            effects,
            tys,
            of: FromOf::Function,
        };
        let positions = self.named_sources(from, params, ret)?.params;
        for (nth, name) in (0..).zip(names) {
            if let &Some(name) = name
                && !self.program.positions[positions].contains(&nth)
            {
                let at = self.at_token(name);
                let why = FromWhy::Unnamed;
                return Err(self.error(SemaError::From { why, at }));
            }
        }
        if !from.is_empty() {
            let fn_ty = FnTy {
                params: self.program.ty_lists.intern(tys),
                ret,
                from: positions,
                given: Program::NO_POSITIONS,
                threads: ThreadMarks::NONE,
            };
            let sources = self.program.function_result_from(fn_ty, 0);
            let from_rule = FnTy {
                from: Program::NO_POSITIONS,
                ..fn_ty
            };
            let by_rule = self.program.function_result_from(from_rule, 0);
            self.beside_the_rule(from, sources, by_rule)?;
        }
        Ok(positions)
    }
}
