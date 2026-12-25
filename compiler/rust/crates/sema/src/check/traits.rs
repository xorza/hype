//! What the checker reads of traits: the method a trait gives a type, a function named
//! through its trait, and the bounds of each call, held once the body's types are known.

use alloc::vec::Vec;

use collections::index;
use syntax::{NodeId, NodeList, TokenId};

use crate::check::body_tables::{Crossing, Hiding, Obligation};
use crate::check::{Checker, Inference};
use crate::program::Program;
use crate::program::def::{DefId, DefKind, Parent};
use crate::program::error::check_error::CheckError;
use crate::program::error::trait_error::TraitError;
use crate::program::error::{FieldsOwner, SemaError};
use crate::program::generic_param::GenericKind;
use crate::program::impl_block::ImplId;
use crate::program::lang::LangItem;
use crate::program::module::{Entity, ModuleId};
use crate::program::package::Symbol;
use crate::program::reported::Reported;
use crate::program::solve::Unmet;
use crate::program::trait_ref::TraitRef;
use crate::program::ty::{
    Arg, ArgsId, AssocTy, DynTy, ThreadMarks, ThreadTrait, TyId, TyKind, VarKind,
};
use crate::value::Value;

/// A trait that gives a method of the name looked up, with its arguments where a bound
/// states them.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) struct Candidate {
    pub(super) def: DefId,
    args: Option<ArgsId>,
}

impl Checker<'_> {
    /// The method named at `name` that a trait gives the type `ty`, which has none of its
    /// own, with its generic arguments, `ty` its `Self`: for a parameter, a trait of its
    /// bounds; for another type, a trait in the module's scope with an impl for it, as
    /// Rust's [method lookup](https://doc.rust-lang.org/reference/expressions/method-call-expr.html)
    /// takes them. `None` where no trait gives one.
    pub(super) fn trait_method(
        &mut self,
        ty: TyId,
        name: TokenId,
        node: NodeId,
    ) -> Option<Result<(DefId, ArgsId), Reported>> {
        let symbol = self.names.symbol(name);
        let found = self.trait_candidates(ty, symbol);
        let first = *found.first()?;
        if let Some(second) = found.get(1) {
            let at = self.names.at_token(name);
            let (first, second) = (
                self.names.program.def_location(first.def),
                self.names.program.def_location(second.def),
            );
            return Some(Err(self.names.error(SemaError::Trait(
                TraitError::MethodAmbiguous { at, first, second },
            ))));
        }
        let def = *self
            .names
            .program
            .trait_items
            .get(&(first.def, symbol))
            .expect("a candidate has the method");
        let at = self.names.at_token(name);
        self.names.used(def, at);
        let trait_params = self.names.program.generics[first.def].clone();
        let mark = self.walk.arg_stack.len();
        let inference = if let Some(args) = first.args {
            let args = self.names.args_in_instance(args);
            let args = self.names.program.types.args[args].to_vec();
            self.walk.arg_stack.extend(args);
            Ok(Inference::None)
        } else {
            self.walk.arg_stack.push(Arg::Ty(ty));
            let rest = trait_params.start + 1..trait_params.end;
            self.push_args(first.def, rest, None, node)
        };
        Some(
            self.own_args(def, mark, inference, node)
                .map(|args| (def, args)),
        )
    }

    /// The traits that give the type `ty` a method `symbol`, as [`trait_method`](Self::trait_method)
    /// looks it up.
    pub(super) fn trait_candidates(&mut self, ty: TyId, symbol: Symbol) -> Vec<Candidate> {
        let module_id = self.names.module();
        let mut found: Vec<Candidate> = Vec::new();
        let is_bound = self.has_bound_method(ty, symbol);
        let bounds = self.bounds_on(ty);
        let program = &mut *self.names.program;
        let has_method = |program: &Program, def: DefId| {
            program
                .trait_items
                .get(&(def, symbol))
                .is_some_and(|&item| program.defs[item].kind == DefKind::Fn)
        };
        // A parameter has the functions of its bounds, and a `dyn` those of its trait, and
        // of every trait each builds on.
        let held = match program.types[ty] {
            TyKind::Param(_) | TyKind::Assoc(_) => Some(bounds),
            TyKind::Dyn(dyn_ty) => Some(Vec::from([program.dyn_trait_ref(ty, dyn_ty)])),
            _ if is_bound => Some(bounds),
            _ => None,
        };
        if let Some(held) = held {
            for TraitRef { def, args } in program.with_supertraits(&held) {
                if has_method(program, def) {
                    found.push(Candidate {
                        def,
                        args: Some(args),
                    });
                }
            }
        } else {
            let program = &*program;
            let given = traits_in_scope(program, module_id, symbol)
                .filter(|&def| program.is_given(def, ty))
                .map(|def| Candidate { def, args: None });
            found.extend(given);
        }
        found
    }

    /// Whether a trait in the module's scope may give the type `ty` a method `symbol`, once each of
    /// its arguments not known yet is: `false` where every one is known.
    pub(super) fn may_have_method(&mut self, ty: TyId, symbol: Symbol) -> bool {
        !self.fitting_impls(ty, symbol).is_empty()
    }

    /// As [`trait_method`](Self::trait_method), of a type named at `base` before the dot, which may
    /// leave arguments out: the impls that may be of it state each one that they agree on.
    pub(super) fn trait_method_of_type(
        &mut self,
        ty: TyId,
        base: NodeId,
        name: TokenId,
        node: NodeId,
    ) -> Option<Result<(DefId, ArgsId), Reported>> {
        if let Some(found) = self.trait_method(ty, name, node) {
            return Some(found);
        }
        let symbol = self.names.symbol(name);
        let fitting = self.fitting_impls(ty, symbol);
        let &own = fitting.first()?;
        if fitting.len() > 1 {
            let ty = self.resolved(ty);
            let program = &*self.names.program;
            // No other type is named with an argument left out.
            let TyKind::Adt { def, args } = program.types[ty] else {
                return None;
            };
            if let Some(name) = differing_arg(program, def, args, &fitting) {
                let at = self.names.at(base);
                let error = SemaError::Check(CheckError::CannotInfer { name, at });
                return Some(Err(self.names.error(error)));
            }
        }
        if !self.is_same(ty, own, self.names.at(base)) {
            return None;
        }
        let ty = self.resolved(ty);
        self.trait_method(ty, name, node)
    }

    /// The types of the impls that may give `ty` a method `symbol`, as
    /// [`may_have_method`](Self::may_have_method) asks it, each with arguments of its own that
    /// nothing states yet.
    fn fitting_impls(&mut self, ty: TyId, symbol: Symbol) -> Vec<TyId> {
        let mut fitting = Vec::new();
        if !self.names.program.types.facts(ty).holds_infer {
            return fitting;
        }
        let program = &*self.names.program;
        let blocks: Vec<(ImplId, TraitRef)> = traits_in_scope(program, self.names.module(), symbol)
            .flat_map(|def| program.impls_of(def))
            .collect();
        for (block, header) in blocks {
            if let Some(args) = self.fresh_args(block) {
                let program = &mut *self.names.program;
                let own = program.self_arg(header);
                let own = program.subst(own, args);
                if self.could_be(ty, own) {
                    fitting.push(own);
                }
            }
        }
        fitting
    }

    /// Arguments of the parameters of the impl `block` that nothing states: `None` where a
    /// parameter's type is an error.
    fn fresh_args(&mut self, block: ImplId) -> Option<ArgsId> {
        let mut args = Vec::new();
        for nth in self.names.program.impl_generics[block].clone() {
            let types = &mut self.names.program.types;
            let arg = match self.names.program.generic_params[index::to_usize(nth)].kind {
                GenericKind::Ty { .. } => Arg::Ty(self.body.infer.fresh(VarKind::Any, types)),
                GenericKind::Value(Ok(ty)) => {
                    Arg::Value(self.body.infer.fresh_value(ty, &mut types.values))
                }
                GenericKind::Value(Err(Reported(()))) => return None,
            };
            args.push(arg);
        }
        Some(self.names.program.types.args.intern(&args))
    }

    /// Whether a bound of `ty`, or a trait one builds on, is the trait `item`.
    pub(super) fn is_bounded_by(&mut self, ty: TyId, item: LangItem) -> bool {
        let bounds = self.bounds_on(ty);
        let program = &mut *self.names.program;
        let def = program.lang.get(item);
        let held = program.with_supertraits(&bounds);
        held.iter().any(|held| Some(held.def) == def)
    }

    /// Whether the body of one instance is being checked, and a bound its function states of `ty`
    /// gives a method `name`: the function means that one, whatever others the argument has.
    pub(super) fn has_bound_method(&mut self, ty: TyId, name: Symbol) -> bool {
        if !self.names.is_in_instance() {
            return false;
        }
        let bounds = self.bounds_on(ty);
        let program = &mut *self.names.program;
        let held = program.with_supertraits(&bounds);
        held.iter().any(|held| {
            let item = program.trait_items.get(&(held.def, name));
            item.is_some_and(|&item| program.defs[item].kind == DefKind::Fn)
        })
    }

    /// The bounds the function being checked states of `ty`, as a generic function sees them,
    /// and those of its trait where `ty` is an associated type: in the body of one instance, those
    /// of each parameter, and of each associated type of one, that stands for `ty`. An iterator by
    /// them is bounded by `IntoIterator` too.
    fn bounds_on(&mut self, ty: TyId) -> Vec<TraitRef> {
        let env = self.names.env();
        let mut bounds = Vec::new();
        if let TyKind::Assoc(assoc) = self.kind(ty) {
            self.names.program.assoc_bounds(assoc, &mut bounds);
        } else if self.names.is_in_instance() {
            self.assoc_bounds_on(ty, &mut bounds);
        }
        for nth in env {
            let mut bound = self.names.program.predicates[index::to_usize(nth)].trait_ref;
            if self.names.program.self_arg(bound) != ty {
                bound.args = self.names.args_in_instance(bound.args);
            }
            if self.names.program.self_arg(bound) == ty {
                bounds.push(bound);
            }
        }
        let into = self.names.program.iterator_bound(ty, &bounds);
        bounds.extend(into);
        bounds
    }

    /// Pushes to `out` the bounds of each associated type that stands for `ty` in the body of one
    /// instance: those of the traits its function's parameters are bounded by, and of the traits
    /// these associated types are bounded by in turn.
    fn assoc_bounds_on(&mut self, ty: TyId, out: &mut Vec<TraitRef>) {
        let env = self.names.env();
        let env = index::to_usize(env.start)..index::to_usize(env.end);
        let stated = &self.names.program.predicates[env];
        let stated: Vec<TraitRef> = stated.iter().map(|bound| bound.trait_ref).collect();
        let mut held = self.names.program.with_supertraits(&stated);
        // One in an associated type of itself, with an argument that grows, has no end.
        for nth in 0..Program::SUPERTRAITS_MAX {
            let Some(&next) = held.get(nth) else {
                return;
            };
            let program = &*self.names.program;
            let items: Vec<DefId> = program
                .trait_items
                .iter()
                .filter(|&(&(owner, _), &item)| {
                    owner == next.def && program.defs[item].kind == DefKind::AssocType
                })
                .map(|(_, &item)| item)
                .collect();
            for item in items {
                let args = next.args;
                let mut bounds = Vec::new();
                self.names
                    .program
                    .assoc_bounds(AssocTy { item, args }, &mut bounds);
                for bound in bounds {
                    let args = self.names.args_in_instance(bound.args);
                    let is_of = self.names.program.types.args[args][0] == Arg::Ty(ty);
                    if is_of {
                        let def = bound.def;
                        out.push(TraitRef { def, args });
                    }
                    for each in self.names.program.with_supertraits(&[bound]) {
                        if !held.contains(&each) {
                            held.push(each);
                        }
                    }
                }
            }
        }
    }

    /// `Eq.eq(a, b)`: the function named at `name` of the trait `def`, with the trait's
    /// arguments `written`, and its `Self` inferred from the call.
    pub(super) fn trait_call(
        &mut self,
        trait_def: DefId,
        written: Option<NodeList>,
        name: TokenId,
        node: NodeId,
    ) -> Result<(DefId, ArgsId), Reported> {
        let symbol = self.names.symbol(name);
        let at = self.names.at_token(name);
        let item = self
            .names
            .program
            .trait_items
            .get(&(trait_def, symbol))
            .copied();
        let Some(def) = item.filter(|&def| self.names.program.defs[def].kind == DefKind::Fn) else {
            let of = FieldsOwner::Def(trait_def);
            return Err(self
                .names
                .error(SemaError::Check(CheckError::NoMethod { of, at })));
        };
        self.names.used(def, at);
        let params = self.names.program.generics[trait_def].clone();
        let mark = self.walk.arg_stack.len();
        let inference = self
            .push_args(trait_def, params.start..params.start + 1, None, node)
            .and_then(|own| {
                let rest = self.push_args(trait_def, params.start + 1..params.end, written, node);
                if rest.is_err() {
                    self.walk.arg_stack.truncate(mark);
                }
                rest.map(|rest| own.or(rest))
            });
        self.own_args(def, mark, inference, node)
            .map(|args| (def, args))
    }

    /// The arguments of the trait's function `def`, those of its trait pushed to
    /// `arg_stack` since it was `mark` long, and a variable for each of its own after them.
    fn own_args(
        &mut self,
        def: DefId,
        mark: usize,
        inference: Result<Inference, Reported>,
        node: NodeId,
    ) -> Result<ArgsId, Reported> {
        let params = self.names.program.generics[def].clone();
        let pushed = index::from_usize(self.walk.arg_stack.len() - mark);
        let own = inference.and_then(|inference| {
            let rest = self.push_args(def, params.start + pushed..params.end, None, node);
            rest.map(|rest| inference.or(rest))
        });
        match own {
            Ok(inference) => Ok(self.take_args(def, mark, inference, node)),
            Err(reported) => {
                self.walk.arg_stack.truncate(mark);
                Err(reported)
            }
        }
    }

    /// Notes each bound of `def`, called at `node` with the arguments `args`, to hold once
    /// the body's types are known. One that nothing meets, whatever those not known yet are, is
    /// reported at once, as a number with no type would else be told of in its place.
    pub(super) fn oblige(&mut self, def: DefId, args: ArgsId, node: NodeId) {
        let is_open = self
            .resolved_args(args)
            .is_ok_and(|args| self.names.program.types.args_facts(args).holds_infer);
        for nth in self.names.program.bounds[def].clone() {
            let obligation = Obligation {
                bound: nth,
                callee: def,
                args,
                node,
            };
            if is_open
                && let Some(goal) = self.goal_of(&obligation)
                && !self.names.program.is_effect(goal.def)
            {
                let env = self.names.env();
                let program = &mut *self.names.program;
                if !program.may_hold(goal, &env)
                    && let Err(unmet) = program.solve(goal, env)
                {
                    self.bound_unmet(&obligation, unmet);
                    self.forget_args(args);
                    return;
                }
            }
            self.body.obligations.push(obligation);
        }
    }

    /// What the bound `obligation` asks, with the call's arguments as far as they are known: `None`
    /// where one is an error, which is reported, and where it asks for an effect, which what is in
    /// force for it implements, as its `with` is held to.
    fn goal_of(&mut self, obligation: &Obligation) -> Option<TraitRef> {
        let args = self.resolved_args(obligation.args).ok()?;
        let program = &mut *self.names.program;
        let TraitRef { def, args: asked } =
            program.predicates[index::to_usize(obligation.bound)].trait_ref;
        if program.is_effect(def) && obligation.callee != def {
            return None;
        }
        let args = program.subst_args(asked, args);
        Some(TraitRef { def, args })
    }

    /// Whether a bound of a call is the one a trait's function has by its trait, which the goal
    /// names.
    fn is_of_own_trait(&self, obligation: &Obligation) -> bool {
        let program = &*self.names.program;
        matches!(program.defs[obligation.callee].parent, Parent::Trait(_))
            && program.bounds[obligation.callee].start == obligation.bound
    }

    /// Reports that the bound `obligation` is not met, and where it is written, but for one the goal
    /// names.
    fn bound_unmet(&mut self, obligation: &Obligation, unmet: Unmet) {
        let program = &*self.names.program;
        let bound = program.predicates[index::to_usize(obligation.bound)];
        let is_with = obligation.callee == bound.trait_ref.def;
        let bound_at = (!is_with && !self.is_of_own_trait(obligation))
            .then(|| program.location(obligation.callee, bound.node));
        let at = self.names.at(obligation.node);
        self.names.unmet(unmet, at, bound_at);
    }

    /// Holds each bound noted of a call to the arguments the body gives it, where the bounds
    /// of the function being checked hold.
    pub(super) fn settle_obligations(&mut self) {
        let env = self.names.env();
        let obligations = core::mem::take(&mut self.body.obligations);
        for obligation in &obligations {
            let Some(goal) = self.goal_of(obligation) else {
                continue;
            };
            if let Err(unmet) = self.names.program.solve(goal, env.clone()) {
                self.bound_unmet(obligation, unmet);
            }
        }
        self.body.obligations = obligations;
        self.body.obligations.clear();
    }

    /// Holds each value hidden behind a `dyn` to implement its trait.
    pub(super) fn settle_hidings(&mut self) {
        let env = self.names.env();
        for nth in 0..self.body.hidings.len() {
            let Hiding { ty, dyn_ty, node } = self.body.hidings[nth];
            let ty = self.resolved(ty);
            // One with an argument that is an error is reported.
            let Ok(args) = self.resolved_args(dyn_ty.args) else {
                continue;
            };
            let program = &mut *self.names.program;
            let goal = program.dyn_trait_ref(ty, DynTy { args, ..dyn_ty });
            if let Err(unmet) = program.solve(goal, env.clone()) {
                let at = self.names.at(node);
                self.names.unmet(unmet, at, None);
            }
        }
        self.body.hidings.clear();
    }

    /// Notes that a value of `ty` is taken at `node` as one of a type that says `threads`.
    pub(super) fn crosses(&mut self, ty: TyId, threads: ThreadMarks, node: NodeId) {
        if threads != ThreadMarks::NONE {
            self.body.crossings.push(Crossing { ty, threads, node });
        }
    }

    /// Holds each value taken as one of a type that says `Send` or `Sync` to be so.
    pub(super) fn settle_crossings(&mut self) {
        let env = self.names.env();
        for nth in 0..self.body.crossings.len() {
            let Crossing { ty, threads, node } = self.body.crossings[nth];
            let ty = self.resolved(ty);
            for which in [ThreadTrait::Send, ThreadTrait::Sync] {
                let program = &mut *self.names.program;
                if threads.has(which)
                    && let Some(goal) = program.thread_goal(which, ty)
                    && let Err(unmet) = program.solve(goal, env.clone())
                {
                    let at = self.names.at(node);
                    self.names.unmet(unmet, at, None);
                    // What is in the way of one is most often in the way of the other.
                    break;
                }
            }
        }
        self.body.crossings.clear();
    }
}

/// The traits in the scope of the module `module_id` that have a function `symbol`. No effect is one,
/// whose operations are called through its name alone.
fn traits_in_scope(
    program: &Program,
    module_id: ModuleId,
    symbol: Symbol,
) -> impl Iterator<Item = DefId> + '_ {
    let functions = &program.trait_functions;
    let first = functions.partition_point(|&(name, _)| name < symbol);
    functions[first..]
        .iter()
        .take_while(move |each| each.0 == symbol)
        .map(|&(_, def)| def)
        .filter(move |&def| {
            let is_in_scope = program.defs[def].module == module_id
                || program.modules[module_id]
                    .imports
                    .values()
                    .any(|import| import.target == Ok(Entity::Def(def)));
            is_in_scope && !program.is_effect(def)
        })
}

/// The parameter of `def`, a struct or an enum with the arguments `args`, of the first of them not
/// known that the types `fitting` do not all state alike.
fn differing_arg(program: &Program, def: DefId, args: ArgsId, fitting: &[TyId]) -> Option<Symbol> {
    let types = &program.types;
    let is_open = |arg: Arg| match arg {
        Arg::Ty(ty) => types.facts(ty).holds_infer,
        Arg::Value(value) => matches!(types.values[value], Value::Infer { .. }),
    };
    let stated = |own: TyId, nth: usize| match types[own] {
        TyKind::Adt { args, .. } => Some(types.args[args][nth]),
        _ => None,
    };
    let nth = types.args[args]
        .iter()
        .enumerate()
        .position(|(nth, &arg)| {
            let first = stated(fitting[0], nth);
            let is_alike = first.is_some_and(|first| !is_open(first))
                && fitting.iter().all(|&own| stated(own, nth) == first);
            is_open(arg) && !is_alike
        })?;
    let start = index::to_usize(program.generics[def].start);
    Some(program.generic_params[start + nth].name)
}
