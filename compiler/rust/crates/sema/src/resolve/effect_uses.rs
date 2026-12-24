//! What the resolver reads of effects: the `uses` lists, what an operation is declared as, and
//! the implementations a program starts with.

use alloc::vec::Vec;

use collections::index;
use syntax::{EffectForm, Mutability, Node, NodeId, NodeList};

use crate::program::audience::Audience;
use crate::program::def::{DefId, DefKind};
use crate::program::error::SemaError;
use crate::program::error::effect_error::{EffectError, EffectFormWhy, OperationWhy};
use crate::program::error::trait_error::DynWhy;
use crate::program::generic_param::GenericParam;
use crate::program::impl_block::{ImplId, ImplOf};
use crate::program::reported::Reported;
use crate::program::signature::Signature;
use crate::program::trait_ref::{Bound, TraitRef};
use crate::program::ty::{Arg, TyId, TyKind};
use crate::program::used_effect::{EffectsId, Passing, UsedEffect};
use crate::resolve::{Resolver, Wanted};

/// What a `uses` list is written on, which says how its effects may be written.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum UsesOf {
    Fn,
    ExternFn,
    FnTy,
}

impl Resolver<'_> {
    /// The effect named at `node`, which an item that `audience` sees names only where it is
    /// seen as far.
    pub(crate) fn effect_named(
        &mut self,
        node: NodeId,
        audience: Audience,
    ) -> Result<DefId, Reported> {
        self.trait_written(node, audience, Wanted::Effect, &mut Vec::new())
    }

    /// The effects of the list `uses` of `of`, in the order written, each once.
    pub(super) fn used_effects(
        &mut self,
        uses: NodeList,
        of: UsesOf,
        audience: Audience,
    ) -> Result<Vec<UsedEffect>, Reported> {
        let mut found: Vec<UsedEffect> = Vec::with_capacity(index::to_usize(uses.len()));
        let mut result = Ok(());
        for nth in 0..uses.len() {
            let node = self.nth(uses, nth);
            let Node::UsedEffect { form, effect } = self.node(node) else {
                unreachable!("a list of effects holds effects");
            };
            let at = self.at(node);
            let passing = match (of, form) {
                (UsesOf::Fn, EffectForm::Plain) => Passing::Direct,
                (UsesOf::Fn | UsesOf::FnTy, EffectForm::Dyn) => Passing::Table,
                (UsesOf::ExternFn, EffectForm::Plain) => Passing::Nothing,
                (UsesOf::ExternFn, EffectForm::Dyn) => {
                    let why = EffectFormWhy::Extern;
                    result =
                        Err(self.error(SemaError::Effect(EffectError::EffectForm { why, at })));
                    Passing::Nothing
                }
                (UsesOf::FnTy, EffectForm::Plain) => {
                    let why = EffectFormWhy::FnTy;
                    result =
                        Err(self.error(SemaError::Effect(EffectError::EffectForm { why, at })));
                    Passing::Table
                }
            };
            match self.effect_named(effect, audience) {
                Ok(def) if found.iter().any(|used| used.def == def) => {
                    result = Err(self.error(SemaError::Effect(EffectError::EffectTwice { at })));
                }
                Ok(def) => found.push(UsedEffect { def, passing }),
                Err(reported) => result = Err(reported),
            }
        }
        result.map(|()| found)
    }

    /// Reads the effects of the function `def`, that `audience` sees, and the bound of each
    /// generic parameter that stands for an implementation: those of the function's run from
    /// `first` on, which take the order of the effects here, before any type names one.
    pub(super) fn read_uses(
        &mut self,
        def: DefId,
        uses: NodeList,
        first: u32,
        audience: Audience,
        bounds: &mut Vec<Bound>,
    ) {
        if uses.is_empty() {
            return;
        }
        let of = match self.program.defs[def].kind {
            DefKind::ExternFn => UsesOf::ExternFn,
            _ => UsesOf::Fn,
        };
        let effects = self.used_effects(uses, of, audience);
        let run = self.program.generics[def].clone();
        let hidden = index::to_usize(run.start + first)..index::to_usize(run.end);
        let mut effects = match effects {
            Ok(effects) => effects,
            Err(reported) => {
                self.program.uses.insert(def, Err(reported));
                return;
            }
        };
        let is_impl = |used: &&UsedEffect| used.passing == Passing::Direct;
        let params = &mut self.program.generic_params[hidden];
        let written = effects.iter().filter(is_impl).map(|used| used.def);
        let mut ordered: Vec<(DefId, GenericParam)> = written.zip(params.iter().copied()).collect();
        ordered.sort_unstable_by_key(|&(effect, _)| effect);
        for (param, (_, next)) in params.iter_mut().zip(ordered) {
            *param = next;
        }
        effects.sort_unstable_by_key(|used| used.def);
        let read = self.program.effects.intern(&effects);
        self.program.uses.insert(def, Ok(read));
        for (nth, used) in (first..).zip(effects.iter().filter(is_impl)) {
            let node = self.program.generic_params[index::to_usize(run.start + nth)].node;
            bounds.push(self.effect_bound(used.def, nth, node));
        }
    }

    /// That the parameter `nth` of the scope implements `effect`, as `node` states.
    fn effect_bound(&mut self, effect: DefId, nth: u32, node: NodeId) -> Bound {
        let implementation = self.effect_param(nth);
        let args = self.program.types.args.intern(&[Arg::Ty(implementation)]);
        Bound {
            trait_ref: TraitRef { def: effect, args },
            node,
        }
    }

    /// The generic parameter `nth` of the scope, one that stands for an implementation.
    fn effect_param(&mut self, nth: u32) -> TyId {
        match self.param_arg(nth) {
            Ok(Arg::Ty(ty)) => ty,
            _ => unreachable!("an implementation is a type"),
        }
    }

    /// Keeps the bound a value given to a `with` of each effect is held to: that its type
    /// implements the effect. It is none of the effect's own, which bounds nothing.
    pub(super) fn effect_bounds(&mut self) {
        for def in self.program.defs.ids() {
            if !self.program.is_effect(def) {
                continue;
            }
            self.enter_function_scope(def);
            let bound = self.effect_bound(def, 0, self.program.defs[def].node);
            let run = self.program.keep_bounds(&[bound]);
            self.program.effect_bounds.insert(def, run.start);
        }
    }

    /// Adds to `tys`, what the function `def` takes by its declaration, what it is passed for
    /// each of `effects`.
    pub(super) fn effect_params_of(&mut self, def: DefId, effects: EffectsId, tys: &mut Vec<TyId>) {
        let mut nth = self.program.written_generic_count(def);
        for slot in 0..self.program.effects[effects].len() {
            let UsedEffect { def, passing } = self.program.effects[effects][slot];
            tys.push(match passing {
                Passing::Nothing => continue,
                Passing::Direct => {
                    let implementation = self.effect_param(nth);
                    nth += 1;
                    self.reference(Mutability::Shared, implementation)
                }
                Passing::Table => self.program.effect_pair(def),
            });
        }
    }

    /// Holds the operation `def` of an effect, of `signature`, to what every implementation is
    /// called with, by its type or through a table.
    pub(super) fn operation_form(&mut self, def: DefId, signature: Signature) {
        let program = &mut *self.program;
        let at = program.def_location(def);
        let effect = program.operation_of(def).expect("an effect's operation");
        let params = &program.types.lists[signature.params];
        let why = if program.has_default(def) {
            Some(OperationWhy::Body)
        } else if signature.has_receiver && program.is_self(params[0]) {
            Some(OperationWhy::ByValue)
        } else {
            // One a table cannot hold is refused under `impl` too: either kind of function
            // calls the other.
            match program.dyn_why(effect, def, signature) {
                Some(DynWhy::Generic) => Some(OperationWhy::Generic),
                Some(DynWhy::NoSelf) => Some(OperationWhy::NoSelf),
                Some(DynWhy::SelfType) => Some(OperationWhy::SelfType),
                // One that declares an effect is reported for that.
                Some(DynWhy::Effect) | None => None,
            }
        };
        if let Some(why) = why {
            self.error(SemaError::Effect(EffectError::OperationForm { why, at }));
        }
    }

    /// Reads whether the impl `block` of `header` is marked `@default`: one of an effect, on a
    /// type with no fields, which a program makes with nothing. An effect has one at most.
    pub(super) fn effect_default(&mut self, block: ImplId, header: TraitRef) {
        let node = self.program.impls[block].node;
        let ImplOf::Trait { derived: None, .. } = self.program.impls[block].of else {
            return;
        };
        let Node::Impl { attributes, .. } = self.node(node) else {
            unreachable!("a written block's node is its `impl`");
        };
        if attributes.is_empty() {
            return;
        }
        let at = self.at(self.nth(attributes, 0));
        let self_ty = self.program.self_arg(header);
        let has_no_field = match self.program.types[self_ty] {
            TyKind::Adt { def, .. } => {
                self.program.defs[def].kind == DefKind::Struct
                    && self.program.generics[def].is_empty()
                    && self
                        .program
                        .adt_fields(def)
                        .is_some_and(|run| run.is_empty())
            }
            _ => false,
        };
        if !self.program.is_effect(header.def) || !has_no_field {
            self.error(SemaError::Effect(EffectError::DefaultForm { at }));
            return;
        }
        if let Some(&first) = self.program.effect_defaults.get(&header.def) {
            let first = self.program.header_location(first);
            self.error(SemaError::Effect(EffectError::DefaultTwice { at, first }));
            return;
        }
        let known = self.program.condition_of(header.def);
        let needed = self.program.condition_of_impl(block);
        if !self.program.conditions.implies(known, needed) {
            self.error(SemaError::Effect(EffectError::WhenOfDefault { at }));
            return;
        }
        self.program.effect_defaults.insert(header.def, block);
    }
}
