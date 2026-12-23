//! The effects a function uses, and how a type of a call says that a parameter of it is for one.

use collections::{Id, index};
use syntax::{Mutability, Node, UnaryOp, Visibility};

use crate::program::Program;
use crate::program::def::{DefId, DefKind, Parent};
use crate::program::generic_param::ParamOrigin;
use crate::program::module::ModuleId;
use crate::program::signature::Signature;
use crate::program::ty::{DynTy, ThreadMarks, TyId, TyKind, TysId};

/// The effects of a `uses` list, interned in the order of the effects' ids, each once.
pub(crate) type EffectsId = Id<[UsedEffect]>;

/// How a function is passed the implementation of an effect it uses.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub(crate) enum Passing {
    /// An external function is passed none.
    Nothing,
    /// By its type, the function compiled for each.
    Direct,
    /// Through a table: `uses dyn Fs`.
    Table,
}

/// An effect a function uses, and how it is passed the implementation.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub(crate) struct UsedEffect {
    pub(crate) def: DefId,
    pub(crate) passing: Passing,
}

impl Program {
    pub(crate) fn is_effect(&self, def: DefId) -> bool {
        self.defs[def].kind == DefKind::Effect
    }

    /// The effect a function is an operation of, as the effect declares it or an impl gives it.
    pub(crate) fn operation_of(&self, def: DefId) -> Option<DefId> {
        let owner = match self.defs[def].parent {
            Parent::Trait(owner) => owner,
            Parent::Impl(block) => self.impls[block].header()?.def,
            Parent::Module | Parent::Body(_) => return None,
        };
        self.is_effect(owner).then_some(owner)
    }

    /// Whether an effect is made for sharing between threads: each of its operations takes
    /// `self` by a shared reference. It is read as written, as a type may name the effect before
    /// any signature is known.
    pub(crate) fn is_shared_effect(&self, effect: DefId) -> bool {
        let mut operations = self.trait_items.iter().filter(|((of, _), _)| *of == effect);
        operations.all(|(_, &def)| {
            let ast = &self.asts[self.modules[self.defs[def].module].file];
            let Node::Fn { params, .. } = ast.node(self.defs[def].node) else {
                return true;
            };
            // One with no `self` is reported.
            let Some(&this) = ast.list(params).first() else {
                return true;
            };
            let Node::Param { mut ty, .. } = ast.node(this) else {
                unreachable!("a tree with no error holds whole parameters");
            };
            while let Node::Paren { inner } = ast.node(ty) {
                ty = inner;
            }
            matches!(
                ast.node(ty),
                Node::Unary {
                    op: UnaryOp::Ref,
                    ..
                }
            )
        })
    }

    /// Whether code of `module` calls the operation `def` of an effect: one marked `pub`, or of the
    /// module's own effect. Its types are seen as far as the effect, which any module implements.
    pub(crate) fn calls_operation(&self, def: DefId, module: ModuleId) -> bool {
        let declared = self.defs[def].module;
        let ast = &self.asts[self.modules[declared].file];
        let Node::Fn { visibility, .. } = ast.node(self.defs[def].node) else {
            unreachable!("an operation is a function");
        };
        visibility == Visibility::Public || declared == module
    }

    /// `&dyn effect`: what is passed for an effect used as a `dyn`. It has none of the marks of the
    /// [`effect_reference`](Self::effect_reference) a program writes, so a parameter of it is one
    /// for the effect. What is passed is copied, as a `&` is.
    pub(crate) fn effect_pair(&mut self, effect: DefId) -> TyId {
        self.effect_dyn(effect, ThreadMarks::NONE)
    }

    /// `&dyn effect` as a program writes it, of an effect made for sharing between threads: a value
    /// as any other, `Send` and `Sync` as each implementation is `Sync`.
    pub(crate) fn effect_reference(&mut self, effect: DefId) -> TyId {
        self.effect_dyn(effect, ThreadMarks::BOTH)
    }

    fn effect_dyn(&mut self, effect: DefId, threads: ThreadMarks) -> TyId {
        let pointee = self.types.intern(TyKind::Dyn(DynTy {
            def: effect,
            args: Self::NO_ARGS,
            threads,
        }));
        self.types.intern(TyKind::Ref {
            mutability: Mutability::Shared,
            pointee,
        })
    }

    /// The effect a parameter of the type `ty` is passed the pair of, where it is one for it.
    pub(crate) fn effect_of_pair(&self, ty: TyId) -> Option<DefId> {
        let TyKind::Ref { pointee, .. } = self.types[ty] else {
            return None;
        };
        match self.types[pointee] {
            TyKind::Dyn(DynTy {
                def,
                threads: ThreadMarks::NONE,
                ..
            }) if self.is_effect(def) => Some(def),
            _ => None,
        }
    }

    /// How many of the parameters of a `fn` type a call writes: those for its effects follow.
    pub(crate) fn fn_written_count(&self, params: TysId) -> u32 {
        let params = &self.ty_lists[params];
        let effects = params.iter().rev();
        let hidden = effects.take_while(|&&ty| self.effect_of_pair(ty).is_some());
        index::from_usize(params.len() - hidden.count())
    }

    /// How many of a function's parameters its declaration writes: those for its effects
    /// follow, in the order of its list of them.
    pub(crate) fn written_count(&self, signature: Signature) -> u32 {
        let hidden = self.passed_effects(signature.effects).count();
        index::from_usize(self.ty_lists[signature.params].len() - hidden)
    }

    /// The effect a function of `signature` is passed an implementation of as its parameter `nth`:
    /// `None` where that is one its declaration writes.
    pub(crate) fn passed_effect(&self, signature: Signature, nth: u32) -> Option<DefId> {
        let nth = nth.checked_sub(self.written_count(signature))?;
        let effect = self
            .passed_effects(signature.effects)
            .nth(index::to_usize(nth));
        Some(effect.expect("a parameter not written is an effect's"))
    }

    /// The effects of a list that a function is passed an implementation of, in the order of the
    /// parameters.
    pub(crate) fn passed_effects(&self, effects: EffectsId) -> impl Iterator<Item = DefId> + '_ {
        let passed = self.effects[effects].iter();
        let passed = passed.filter(|used| used.passing != Passing::Nothing);
        passed.map(|used| used.def)
    }

    /// How many generic parameters of a definition a program writes arguments for: those that
    /// stand for the implementations of its effects follow.
    pub(crate) fn written_generic_count(&self, def: DefId) -> u32 {
        let run = self.generics[def].clone();
        let params = &self.generic_params[index::to_usize(run.start)..index::to_usize(run.end)];
        let hidden = params
            .iter()
            .rev()
            .take_while(|param| param.origin == ParamOrigin::Effect);
        index::from_usize(params.len() - hidden.count())
    }
}
