//! Effects in a body: what each call of a function that uses one is passed for it, calls of an
//! effect's operations, and `with`.

use alloc::string::ToString;

use collections::index;
use syntax::{Mutability, NodeId, NodeList, TokenId};

use crate::check::body_tables::Obligation;
use crate::check::{Checker, Expect};
use crate::hir::{Binding, BindingId, Borrow, Expr, ExprId, Pat, Role};
use crate::program::audience::Audience;
use crate::program::def::{DefId, DefKind};
use crate::program::error::check_error::CheckError;
use crate::program::error::effect_error::{EffectCallee, EffectDynWhy, EffectError, EffectUser};
use crate::program::error::resolve_error::ResolveError;
use crate::program::error::{FieldsOwner, SemaError};
use crate::program::package::Symbol;
use crate::program::reported::Reported;
use crate::program::ty::{Arg, ArgsId, TyId, TyKind};
use crate::program::used_effect::{EffectsId, Passing};

/// An effect the code being checked may use, and the binding that holds what it passes for it:
/// a `&` to the implementation, or its pair.
#[derive(Debug, Clone, Copy)]
pub(super) struct InForce {
    effect: DefId,
    binding: BindingId,
}

impl Checker<'_> {
    /// Puts `effect` in force, with the implementation a binding of the type `ty`, new here, is
    /// passed. `token` is where an error would show the binding, which no name reaches.
    pub(super) fn enter_effect(&mut self, effect: DefId, ty: TyId, token: TokenId) -> BindingId {
        let binding = self.hidden(Role::Effect(effect), effect, ty, token);
        self.walk.in_force.push(InForce { effect, binding });
        binding
    }

    /// A binding no name in the source reaches, called as `effect` is where an error names it.
    fn hidden(&mut self, role: Role, effect: DefId, ty: TyId, token: TokenId) -> BindingId {
        let binding = self.body.bindings.push(Binding {
            name: self.names.program.defs[effect].name,
            ty,
            mutability: Mutability::Shared,
            role,
        });
        self.body.binding_tokens.push(token);
        binding
    }

    /// What a closure's field that holds `binding` is named: as the binding, and for an effect's
    /// its path, whose dot no binding's name has.
    pub(super) fn capture_name(&mut self, binding: BindingId) -> Symbol {
        let Binding { name, role, .. } = self.body.bindings[binding];
        match role {
            Role::Named => name,
            Role::Effect(effect) => {
                let program = &mut *self.names.program;
                let path = program.def_path(effect).to_string();
                program.symbols.intern(&path)
            }
            Role::Implementation(_) => unreachable!("a closure holds what is passed for it"),
            Role::Pattern => unreachable!("no name reaches the argument"),
        }
    }

    /// The binding that holds what the code being checked passes for `effect`, which `callee`,
    /// called at `node`, uses. Comptime code has none, whatever is around it.
    fn in_force(
        &mut self,
        effect: DefId,
        callee: EffectCallee,
        node: NodeId,
    ) -> Result<BindingId, Reported> {
        let function = self.body.function.expect("a body is being checked");
        let user = match self.names.program.defs[function].kind {
            DefKind::Comptime => EffectUser::Comptime,
            _ => EffectUser::Function(function),
        };
        let found = self
            .walk
            .in_force
            .iter()
            .rev()
            .find(|in_force| in_force.effect == effect);
        if let (EffectUser::Function(_), Some(in_force)) = (user, found) {
            return Ok(in_force.binding);
        }
        let at = self.names.at(node);
        Err(self
            .names
            .error(SemaError::Effect(EffectError::EffectUndeclared {
                effect,
                callee,
                user,
                at,
            })))
    }

    /// What the code being checked passes for `effect`, as an expression at `node`.
    fn effect_value(
        &mut self,
        effect: DefId,
        callee: EffectCallee,
        node: NodeId,
    ) -> Result<ExprId, Reported> {
        let binding = self.in_force(effect, callee, node)?;
        self.capture(binding, node);
        Ok(self.push(Expr::Binding(binding), self.body.bindings[binding].ty, node))
    }

    /// What the code being checked passes for `effect` as a pair, at `node`.
    fn effect_pair(
        &mut self,
        effect: DefId,
        callee: EffectCallee,
        node: NodeId,
    ) -> Result<ExprId, Reported> {
        let passed = self.effect_value(effect, callee, node)?;
        let pair = self.names.program.effect_pair(effect);
        Ok(if self.ty(passed) == pair {
            passed
        } else {
            self.push(Expr::Unsize(passed), pair, node)
        })
    }

    /// Pushes to the arguments of a call at `node` what it is passed for `effect` as a pair.
    pub(super) fn pass_pair(
        &mut self,
        effect: DefId,
        callee: EffectCallee,
        node: NodeId,
    ) -> Result<(), Reported> {
        let passed = self.effect_pair(effect, callee, node)?;
        self.walk.stack.push(passed);
        Ok(())
    }

    /// `Fs`, the name of an effect at `node` where a value is: a reference to what is in force for
    /// it, which lives as long as that.
    pub(super) fn effect_reference(&mut self, effect: DefId, node: NodeId) -> ExprId {
        if !self.names.program.is_shared_effect(effect) {
            let (why, at) = (EffectDynWhy::Changed, self.names.at(node));
            self.names.error(SemaError::Effect(EffectError::EffectDyn {
                effect,
                why,
                at,
            }));
            return self.error_expr(node);
        }
        match self.effect_pair(effect, EffectCallee::Reference, node) {
            Ok(pair) => {
                let ty = self.names.program.effect_reference(effect);
                self.push(Expr::Unmark(pair), ty, node)
            }
            Err(Reported(())) => self.error_expr(node),
        }
    }

    /// Holds a call at `node` of the operation `def` of `effect`, named at `name`, to be of one the
    /// module being checked sees.
    fn sees_operation(&mut self, def: DefId, name: TokenId) -> Result<(), Reported> {
        let program = &*self.names.program;
        let module = program.defs[def].module;
        let visibility = program.operation_visibility(def);
        if program.sees(self.names.module(), module, visibility) {
            return Ok(());
        }
        let at = self.names.at_token(name);
        let declared = program.def_location(def);
        let seen = program.audience(module, visibility);
        Err(self.names.error(SemaError::Resolve(ResolveError::Unseen {
            at,
            declared,
            seen,
        })))
    }

    /// Holds a call at `node` of the operation `def` of `effect`, named at `name`, on a reference to
    /// an implementation: the code uses the effect, whoever's the implementation is.
    pub(super) fn operation_on_reference(
        &mut self,
        def: DefId,
        effect: DefId,
        name: TokenId,
        node: NodeId,
    ) -> Result<(), Reported> {
        self.sees_operation(def, name)?;
        self.in_force(effect, EffectCallee::Function(def), node)?;
        Ok(())
    }

    /// Pushes to the arguments of a call of `def` at `node`, whose generic arguments are
    /// `instance`, what it is passed for each of its `effects`, the first the parameter
    /// `first`: under `impl` this states the generic argument the effect has.
    pub(super) fn pass_effects(
        &mut self,
        def: DefId,
        effects: EffectsId,
        instance: ArgsId,
        first: u32,
        node: NodeId,
    ) {
        let callee = EffectCallee::Function(def);
        let mut param = index::to_usize(first);
        for nth in 0..self.names.program.effects[effects].len() {
            let used = self.names.program.effects[effects][nth];
            let result = match used.passing {
                Passing::Nothing => {
                    // What is not passed is not captured either.
                    let found = self.in_force(used.def, callee, node);
                    if found.is_ok() {
                        continue;
                    }
                    found.map(|_| ())
                }
                Passing::Table => self.pass_pair(used.def, callee, node),
                Passing::Direct => self.effect_value(used.def, callee, node).map(|passed| {
                    let signature = self.names.program.signature(def);
                    let declared = self.names.program.types.lists[signature.params][param];
                    let declared = self.declared(declared, instance);
                    let found = self.ty(passed);
                    // It is inferred here alone, or forgotten for what is told of another.
                    if !self.is_same(found, declared, self.names.at(node)) {
                        self.names.program.assert_reported();
                    }
                    self.walk.stack.push(passed);
                }),
            };
            param += 1;
            if result == Err(Reported(())) {
                self.forget_args(instance);
            }
        }
    }

    /// `Clock.now()`: a call of the operation named at `name` of `effect`, on what is in force
    /// for it.
    pub(super) fn operation(
        &mut self,
        effect: DefId,
        written: Option<NodeList>,
        name: TokenId,
        args: NodeList,
        node: NodeId,
    ) -> ExprId {
        let Ok((def, instance, receiver)) = self.operation_receiver(effect, written, name, node)
        else {
            self.arguments_alone(args);
            return self.error_expr(node);
        };
        self.call_function(def, Some(receiver), instance, args, node, Expect::None)
    }

    fn operation_receiver(
        &mut self,
        effect: DefId,
        written: Option<NodeList>,
        name: TokenId,
        node: NodeId,
    ) -> Result<(DefId, ArgsId, ExprId), Reported> {
        if written.is_some() {
            let at = self.names.at(node);
            return Err(self
                .names
                .error(SemaError::Resolve(ResolveError::NotGeneric { at })));
        }
        let symbol = self.names.symbol(name);
        let at = self.names.at_token(name);
        let Some(&def) = self.names.program.trait_items.get(&(effect, symbol)) else {
            let of = FieldsOwner::Def(effect);
            return Err(self
                .names
                .error(SemaError::Check(CheckError::NoMethod { of, at })));
        };
        self.sees_operation(def, name)?;
        self.names.used(def, at);
        let signature = self.names.signature(def)?;
        let passed = self.effect_value(effect, EffectCallee::Function(def), node)?;
        let implementation = self.ty(passed);
        let implementation = self.names.program.pointee(implementation);
        // One with parameters of its own, or with no reference to an implementation, is no
        // operation, and is reported.
        if self.names.program.generics[def].len() != 1 || !signature.has_receiver {
            self.names.program.assert_reported();
            return Err(Reported(()));
        }
        let instance = [Arg::Ty(implementation)];
        let instance = self.names.program.types.args.intern(&instance);
        let this = self.names.program.types.lists[signature.params][0];
        let this = self.declared(this, instance);
        let receiver = match self.kind(this) {
            TyKind::Ref { .. } if self.ty(passed) == this => passed,
            TyKind::Ref { .. } => self.push(Expr::Implementation(passed), this, node),
            _ => {
                self.names.program.assert_reported();
                return Err(Reported(()));
            }
        };
        Ok((def, instance, receiver))
    }

    /// `with Clock = value { … }`: the block, with `value`, which lives as long, what
    /// `Clock` is in it.
    pub(super) fn with(
        &mut self,
        effect: NodeId,
        value: NodeId,
        body: NodeId,
        node: NodeId,
        expect: Expect,
    ) -> ExprId {
        let effect = self.names.effect_named(effect, Audience::Module);
        let value_node = value;
        let value = self.expr(value, Expect::None);
        let ty = self.known_or_assoc(self.body.tys[value], value_node);
        // A block that has no implementation would say so at each call in it.
        let (Ok(effect), true) = (effect, ty != self.error) else {
            return self.error_expr(node);
        };
        let args = self.names.program.types.args.intern(&[Arg::Ty(ty)]);
        let bound = self.names.program.effect_bounds.get(&effect);
        self.body.obligations.push(Obligation {
            bound: *bound.expect("an effect has its bound"),
            callee: effect,
            args,
            node: value_node,
        });
        let token = self.names.first_token(node);
        let outer = self.walk.in_force.len();
        let mark = self.walk.stack.len();
        let kept = self.hidden(Role::Implementation(effect), effect, ty, token);
        let place = self.push(Expr::Binding(kept), ty, value_node);
        let ty = self.names.reference(Mutability::Shared, ty);
        let borrow = Borrow::Shared;
        let lent = self.push(Expr::Ref { borrow, place }, ty, value_node);
        let passed = self.enter_effect(effect, ty, token);
        self.let_hidden(passed, lent, value_node);
        let stmts = self.take_list(mark);
        let tail = self.infer_expr(body, expect);
        self.walk.in_force.truncate(outer);
        let ty = self.ty(tail);
        let tail = Some(tail);
        let block = self.push(Expr::Block { stmts, tail }, ty, node);
        self.held(value, kept, block, node)
    }

    /// Pushes the statement that gives `binding`, which no name reaches, its value.
    fn let_hidden(&mut self, binding: BindingId, value: ExprId, node: NodeId) {
        let ty = self.body.bindings[binding].ty;
        let pat = self.push_pat(Pat::Binding(binding), ty, node);
        let statement = self.push(Expr::Let { pat, value }, self.unit, node);
        self.walk.stack.push(statement);
    }
}
