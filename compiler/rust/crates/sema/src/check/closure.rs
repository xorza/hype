//! Closures, plain functions given where a `fn` is taken, and calls through a `fn`.

use alloc::format;
use alloc::vec::Vec;
use core::mem;
use core::ops::Range;

use collections::{IdList, index};
use source::Location;
use syntax::{Capture as Written, Mutability, Node, NodeId, NodeList, Safety, Visibility};

use crate::check::body_tables::PutOff;
use crate::check::flow::Flow;
use crate::check::walk::Called;
use crate::check::{Change, Checker, Expect, Reach, StatedArgs, Use};
use crate::hir::{
    Binding, BindingId, Borrow, Capture, CaptureBy, ClosureBody, Env, Expr, ExprId, Role,
};
use crate::program::Program;
use crate::program::audience::Audience;
use crate::program::def::{Def, DefId, DefKind, Parent};
use crate::program::error::SemaError;
use crate::program::error::borrow_error::BorrowError;
use crate::program::error::check_error::CheckError;
use crate::program::error::effect_error::EffectCallee;
use crate::program::error::place_error::{CaptureWhy, PlaceError};
use crate::program::error::resolve_error::Expected;
use crate::program::lazy::Lazy;
use crate::program::package::Symbol;
use crate::program::reported::Reported;
use crate::program::result_source::{ResultOf, ResultSource};
use crate::program::signature::{Arity, Signature};
use crate::program::ty::{
    ArgsId, ClosureTy, FnHead, FnTy, ThreadMarks, TupleField, TyId, TyKind, TysId, VarKind,
};
use crate::program::used_effect::{Passing, UsedEffect};

/// A closure whose body is being checked.
#[derive(Debug)]
pub(super) struct ClosureFrame {
    /// Its first binding: one declared before it is of the code around it, and is captured.
    first: u32,
    env: Env,
    env_by: EnvBy,
    written: Written,
    /// What it captures so far, which joins the body's `captures` once it is whole.
    captures: Vec<Capture>,
}

impl ClosureFrame {
    fn captured(&mut self, binding: BindingId) -> Option<&mut Capture> {
        let mut captures = self.captures.iter_mut();
        captures.find(|capture| capture.binding == binding)
    }
}

/// What says how a closure is given its captures.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum EnvBy {
    /// The `fn` it is taken as.
    Place,
    /// Its own body, by what it does with them, as far as it is checked.
    Body,
}

/// A `fn` type a closure is given to: how, and the `fn`.
#[derive(Debug, Clone, Copy)]
struct Taken {
    env: Env,
    fn_ty: FnTy,
    /// The type of the place: `&fn`, `&mut fn` or `fn`; `None` where the closure is a value of
    /// its own type.
    ty: Option<TyId>,
}

impl Checker<'_> {
    /// `|p| …` or `move |p| …`, as what `expect` states of a `&fn`, a `&mut fn` and a `fn`, or as a
    /// value of its own type, whose parameters state theirs and whose body says how it is called.
    pub(super) fn closure(
        &mut self,
        node: NodeId,
        written: Written,
        params: NodeList,
        body: NodeId,
        expect: Expect,
    ) -> ExprId {
        if self.is_error_taken(expect) {
            return self.error_expr(node);
        }
        let stated = self.fn_taken(expect);
        if let Some(taken) = stated {
            let declared = self.names.program.fn_written_count(taken.fn_ty.params);
            if declared != params.len() {
                let at = self.names.at(node);
                self.names
                    .error(SemaError::Check(CheckError::ClosureParams {
                        expected: declared,
                        found: params.len(),
                        at,
                    }));
                return self.error_expr(node);
            }
        }
        let (ret, env, env_by) = if let Some(taken) = stated {
            let ret = self.stated_result(taken.fn_ty.ret, body);
            (ret, taken.env, EnvBy::Place)
        } else {
            let types = &mut self.names.program.types;
            let ret = self.body.infer.fresh(VarKind::Any, types);
            (ret, Env::Shared, EnvBy::Body)
        };
        let first = self.body.bindings.len();
        let first_expr = self.body.exprs.len();
        let outer = self.enter_closure(
            ClosureFrame {
                first,
                env,
                env_by,
                written,
                captures: Vec::new(),
            },
            ret,
        );
        let scope = self.names.locals_mark();
        let mut taken_apart = Vec::new();
        let names = self.walk.pat_names.len();
        for nth in 0..params.len() {
            let Node::ClosureParam { pattern, ty } = self.names.node(self.names.nth(params, nth))
            else {
                unreachable!("a closure's parameters are its own");
            };
            let declared = stated.map(|taken| {
                self.names.program.types.lists[taken.fn_ty.params][index::to_usize(nth)]
            });
            let declared = self.closure_param(pattern, ty, declared);
            let token = self.names.first_token(pattern);
            let (name, mutability) = match self.names.node(pattern) {
                Node::Name => (token, Mutability::Shared),
                Node::MutBind { name } => (name, Mutability::Mutable),
                node => {
                    let param = self.push_binding(token, declared, Mutability::Shared);
                    if node != Node::Wildcard {
                        let binding = &mut self.body.bindings[param];
                        binding.name = self.names.node_symbol(pattern);
                        binding.role = Role::Pattern;
                        taken_apart.push((pattern, param));
                    }
                    continue;
                }
            };
            // One of a name bound before it is reported, and hides it.
            let _reported = self.bound_beside(name);
            self.declare(name, declared, mutability);
        }
        let in_force = self.walk.in_force.len();
        if let Some(taken) = stated {
            self.enter_fn_effects(taken.fn_ty, node);
        }
        let params = first..self.body.bindings.len();
        let stmts = self.take_apart(&taken_apart);
        self.walk.pat_names.truncate(names);
        let expect = if ret == self.unit {
            Expect::Discard
        } else {
            Expect::Returned(ret)
        };
        let mut root = self.expr(body, expect);
        // A `Never` fits any type, and here no other says which.
        let [given, wanted] = [self.ty(root), self.resolved(ret)];
        if self.kind(given) == TyKind::Never
            && let TyKind::Infer(_) = self.kind(wanted)
        {
            let at = self.names.at(body);
            self.is_same(given, wanted, at);
        }
        if !stmts.is_empty() {
            let ty = self.ty(root);
            let tail = Some(root);
            root = self.push(Expr::Block { stmts, tail }, ty, body);
        }
        self.names.leave(scope);
        self.walk.in_force.truncate(in_force);
        let frame = self.leave_closure(outer);
        let taken = match stated {
            Some(taken) => taken,
            None => Taken {
                env: self.env_found(&frame, first_expr),
                fn_ty: self.fn_found(params.clone(), ret),
                ty: None,
            },
        };
        self.closure_value(node, taken, frame, params, root)
    }

    /// The type of a closure's parameter, bound by `pattern`: what its `fn` has declared, which the
    /// type written at `ty` is held to, or else that alone.
    fn closure_param(
        &mut self,
        pattern: NodeId,
        ty: Option<NodeId>,
        declared: Option<TyId>,
    ) -> TyId {
        let written = ty.map(|ty| (self.names.ty(ty, Audience::Module), self.names.at(ty)));
        match (declared, written) {
            (Some(declared), Some((written, at))) => {
                if !self.fits(written, declared, at) {
                    self.names.error(SemaError::Check(CheckError::Mismatch {
                        expected: declared,
                        found: written,
                        at,
                    }));
                }
                declared
            }
            (Some(ty), None) | (None, Some((ty, _))) => ty,
            (None, None) => {
                let at = self.names.at(pattern);
                self.names
                    .error(SemaError::Check(CheckError::ClosureParamType { at }));
                self.error
            }
        }
    }

    /// How a closure that no `fn` states is given its captures: by value where its body, the
    /// expressions from `first_expr` on, moves one out, and else as what it changes says.
    fn env_found(&self, frame: &ClosureFrame, first_expr: u32) -> Env {
        let gives_away = |expr: Expr| {
            let Expr::Move(mut place) = expr else {
                return false;
            };
            while let Expr::Field { base, .. } = self.body.exprs[place] {
                place = base;
            }
            let Expr::Binding(binding) = self.body.exprs[place] else {
                return false;
            };
            let mut captures = frame.captures.iter();
            captures.any(|capture| capture.binding == binding)
        };
        let mut body = (first_expr..self.body.exprs.len()).map(ExprId::new);
        if body.any(|expr| gives_away(self.body.exprs[expr])) {
            Env::Owned
        } else {
            frame.env
        }
    }

    /// The `fn` type of a closure that no place states one of, of the parameters `params`: a
    /// result that holds a reference depends on each parameter that does, and where none does on
    /// what the closure captures.
    fn fn_found(&mut self, params: Range<u32>, ret: TyId) -> FnTy {
        let params = self.param_tys(params);
        let found = self.resolved(ret);
        let program = &mut *self.names.program;
        let params_written = &program.types.lists[params];
        let sources = program.sources_meant(params_written, found, ResultOf::Function);
        FnTy {
            head: FnHead {
                result_from: program.result_sources.intern(&sources),
                threads: ThreadMarks::NONE,
            },
            params,
            // The references of a type put in for a variable are given.
            ret: if sources.is_empty() { ret } else { found },
            given: Program::NO_POSITIONS,
            given_params: Program::NO_POSITIONS,
        }
    }

    /// The types of the bindings `params`, as far as they are known.
    fn param_tys(&mut self, params: Range<u32>) -> TysId {
        let tys: Vec<TyId> = params
            .map(|binding| self.resolved(self.body.bindings[BindingId::new(binding)].ty))
            .collect();
        self.names.program.types.lists.intern(&tys)
    }

    /// The statements that take the arguments of a closure's parameters apart, each by its pattern.
    fn take_apart(&mut self, params: &[(NodeId, BindingId)]) -> IdList<Expr> {
        let mark = self.walk.stack.len();
        for &(pattern, param) in params {
            let ty = self.body.bindings[param].ty;
            let place = self.push(Expr::Binding(param), ty, pattern);
            // No name reaches the argument, so it is given to the pattern whole.
            let value = self.taken(place);
            let statement = self.let_beside(pattern, value, ty, pattern);
            self.walk.stack.push(statement);
        }
        self.take_list(mark)
    }

    /// A function, `def`, named where a value is, as what `expect` states of a `&fn`, a `&mut fn`
    /// and a `fn`, or as a value of its own type: a closure that captures nothing and calls it.
    pub(super) fn function_value(&mut self, def: DefId, node: NodeId, expect: Expect) -> ExprId {
        if self.is_error_taken(expect) {
            return self.error_expr(node);
        }
        let stated = self.fn_taken(expect);
        let Ok(signature) = self.names.signature(def) else {
            return self.error_expr(node);
        };
        if signature.safety == Safety::Unsafe {
            let at = self.names.at(node);
            self.names
                .error(SemaError::Check(CheckError::UnsafeFnValue { at }));
            return self.error_expr(node);
        }
        let Ok(generics) = self.item_args(def, StatedArgs::None, node) else {
            return self.error_expr(node);
        };
        // What each uses is not held to the other's here: the closure passes the function what
        // its type is given and what is in force, and says where it has neither.
        let count = index::to_usize(self.names.program.written_count(signature));
        let threads = stated.map_or(ThreadMarks::NONE, |taken| taken.fn_ty.head.threads);
        let found = self.fn_of(signature, generics, threads);
        let is_lent_by_effects = stated.is_none() && self.is_lent_by_effects(signature);
        let taken = stated.unwrap_or_else(|| {
            let mut fn_ty = self.written_fn(found, count);
            if is_lent_by_effects {
                let types = &mut self.names.program.types;
                fn_ty.ret = self.body.infer.fresh(VarKind::Any, types);
            }
            Taken {
                env: Env::Shared,
                fn_ty,
                ty: None,
            }
        });
        let expected_count = self.names.program.fn_written_count(taken.fn_ty.params);
        let expected = self.written_fn(taken.fn_ty, index::to_usize(expected_count));
        let written = self.written_fn(found, count);
        let mut is_open = false;
        if !self.takes_and_returns(written, expected, &mut is_open) {
            self.forget_args(generics);
            return self.other_fn(found, taken.fn_ty, node);
        }
        if is_open {
            // What the types take and return alone is compared again.
            let written = FnTy {
                params: written.params,
                ret: written.ret,
                ..expected
            };
            let put_off = PutOff {
                found: self.names.intern(TyKind::Fn(written)),
                expected: self.names.intern(TyKind::Fn(expected)),
                at: self.names.at(node),
            };
            self.body.put_off.push(put_off);
        }
        if !is_lent_by_effects {
            // What the function gives back of what it is lent, the type taken says is none of it.
            let given = self.settled_given(taken.fn_ty.ret, taken.fn_ty.given);
            let program = &*self.names.program;
            if !program.positions[given].is_empty()
                && !program.result_sources[signature.result_from].is_empty()
            {
                let at = self.names.at(node);
                self.names
                    .error(SemaError::Borrow(BorrowError::FnGivesArgument {
                        function: def,
                        at,
                    }));
                self.forget_args(generics);
                return self.error_expr(node);
            }
            if !self.borrows_within(signature, taken.fn_ty) {
                self.forget_args(generics);
                return self.other_fn(found, taken.fn_ty, node);
            }
        }
        let first = self.body.bindings.len();
        let frame = ClosureFrame {
            first,
            env: taken.env,
            env_by: EnvBy::Place,
            written: Written::ByRef,
            captures: Vec::new(),
        };
        let mark = self.walk.stack.len();
        for nth in 0..count {
            let ty = self.names.program.types.lists[written.params][nth];
            let name = self.names.param_name(def, index::from_usize(nth));
            let binding = self.hidden_binding(name, ty, Mutability::Shared, node);
            let arg = self.push(Expr::Binding(binding), ty, node);
            self.walk.stack.push(arg);
        }
        let in_force = self.walk.in_force.len();
        self.enter_fn_effects(taken.fn_ty, node);
        let params = first..self.body.bindings.len();
        self.walk.closure_frames.push(frame);
        let first = index::from_usize(count);
        self.pass_effects(def, signature.effects, generics, first, node);
        let frame = self.walk.closure_frames.pop().expect("pushed above");
        self.walk.in_force.truncate(in_force);
        let args = self.take_list(mark);
        self.oblige(def, generics, node);
        let call = Expr::Call {
            callee: def,
            generics,
            args,
        };
        let root = self.push(call, found.ret, node);
        self.closure_value(node, taken, frame, params, root)
    }

    /// The `fn` type of a function of `signature` with the generic arguments `generics`, each effect
    /// it is passed a `dyn` in the order a `fn` type has them.
    fn fn_of(&mut self, signature: Signature, generics: ArgsId, threads: ThreadMarks) -> FnTy {
        let program = &mut *self.names.program;
        let count = program.written_count(signature);
        let mut effects: Vec<DefId> = program.passed_effects(signature.effects).collect();
        effects.sort_unstable();
        let mut params = program.types.lists[signature.params][..index::to_usize(count)].to_vec();
        params.extend(effects.iter().map(|&effect| program.effect_pair(effect)));
        let mut sources = program.result_sources[signature.result_from].to_vec();
        for source in &mut sources {
            if let Some(passed) = program.passed_effect(signature, source.param()) {
                let nth = effects.iter().position(|&effect| effect == passed);
                let nth = index::from_usize(nth.expect("one of those passed"));
                *source = source.at(count + nth);
            }
        }
        sources.sort_unstable_by_key(|source| source.param());
        let fn_ty = FnTy {
            head: FnHead {
                result_from: program.result_sources.intern(&sources),
                threads,
            },
            params: program.types.lists.intern(&params),
            ret: signature.ret,
            given: signature.given,
            given_params: Program::NO_POSITIONS,
        };
        let ty = self.names.intern(TyKind::Fn(fn_ty));
        let ty = self.declared(ty, generics);
        let TyKind::Fn(fn_ty) = self.kind(ty) else {
            unreachable!("a `fn` type with its arguments put in is one");
        };
        fn_ty
    }

    /// Reports the function named at `node`, of the type `found`, where `expected` is taken.
    fn other_fn(&mut self, found: FnTy, expected: FnTy, node: NodeId) -> ExprId {
        let at = self.names.at(node);
        let error = SemaError::Check(CheckError::Mismatch {
            expected: self.names.intern(TyKind::Fn(expected)),
            found: self.names.intern(TyKind::Fn(found)),
            at,
        });
        self.names.error(error);
        self.error_expr(node)
    }

    /// Whether the result of a function of `signature` depends on what it is passed for its effects,
    /// and on that alone: a closure of no stated type that calls it captures that, and its result is
    /// of what it captures.
    fn is_lent_by_effects(&self, signature: Signature) -> bool {
        let program = &*self.names.program;
        let sources = &program.result_sources[signature.result_from];
        let is_effect =
            |source: &ResultSource| program.passed_effect(signature, source.param()).is_some();
        !sources.is_empty() && sources.iter().all(is_effect)
    }

    /// Whether the result of a function of `signature` depends on no more than the type `fn_ty`
    /// it is taken as says: what a parameter refers to outlives the parameter.
    fn borrows_within(&self, signature: Signature, fn_ty: FnTy) -> bool {
        let program = &*self.names.program;
        let mut sources = program.result_sources[signature.result_from].iter();
        let said = &program.result_sources[fn_ty.head.result_from];
        let params = &program.types.lists[fn_ty.params];
        sources.all(|source| {
            // What each is passed for an effect stands where its own list has it.
            let param = match program.passed_effect(signature, source.param()) {
                None => Some(source.param()),
                Some(effect) => {
                    let is_passed = |&ty: &TyId| program.effect_of_pair(ty) == Some(effect);
                    params.iter().position(is_passed).map(index::from_usize)
                }
            };
            param.is_some_and(|param| {
                said.contains(&ResultSource::Param(param)) || said.contains(&source.at(param))
            })
        })
    }

    /// Puts the effects the type `fn_ty` of a closure at `node` names in force, each what the
    /// closure's caller passes, after the parameters declared.
    fn enter_fn_effects(&mut self, fn_ty: FnTy, node: NodeId) {
        let token = self.names.first_token(node);
        let first = index::to_usize(self.names.program.fn_written_count(fn_ty.params));
        for nth in first..self.names.program.types.lists[fn_ty.params].len() {
            let ty = self.names.program.types.lists[fn_ty.params][nth];
            let effect = self.names.program.effect_of_pair(ty);
            self.enter_effect(effect.expect("counted as one"), ty, token);
        }
    }

    /// `fn_ty` with the first `count` of its parameters alone, and of its result's sources those.
    fn written_fn(&mut self, fn_ty: FnTy, count: usize) -> FnTy {
        let program = &mut *self.names.program;
        let written = program.types.lists[fn_ty.params][..count].to_vec();
        let mut sources = program.result_sources[fn_ty.head.result_from].to_vec();
        sources.retain(|source| index::to_usize(source.param()) < count);
        FnTy {
            head: FnHead {
                result_from: program.result_sources.intern(&sources),
                ..fn_ty.head
            },
            params: program.types.lists.intern(&written),
            ..fn_ty
        }
    }

    /// Whether the place is of a type that is reported, and says nothing more.
    fn is_error_taken(&mut self, expect: Expect) -> bool {
        expect
            .ty()
            .is_some_and(|ty| self.resolved(ty) == self.error)
    }

    /// A binding that no name of the program reaches, of what is written at `node`.
    fn hidden_binding(
        &mut self,
        name: Symbol,
        ty: TyId,
        mutability: Mutability,
        node: NodeId,
    ) -> BindingId {
        let token = self.names.first_token(node);
        self.body.binding_tokens.push(token);
        self.body.bindings.push(Binding {
            name,
            ty,
            mutability,
            role: Role::Named,
        })
    }

    /// The `fn` type `expect` states, and how a closure is given to it, where it states one.
    fn fn_taken(&mut self, expect: Expect) -> Option<Taken> {
        // A `Box[fn]` is called as a `&fn` is, any number of times.
        if let Expect::Boxed { fn_ty, .. } = expect {
            return Some(Taken {
                env: Env::Shared,
                fn_ty,
                ty: None,
            });
        }
        let ty = self.resolved(expect.ty()?);
        let (env, fn_ty) = match self.kind(ty) {
            TyKind::Ref {
                mutability,
                pointee,
            } => match self.kind(pointee) {
                TyKind::Fn(fn_ty) => (
                    match mutability {
                        Mutability::Shared => Env::Shared,
                        Mutability::Mutable => Env::Mutable,
                    },
                    fn_ty,
                ),
                _ => return None,
            },
            TyKind::Fn(fn_ty) => (Env::Owned, fn_ty),
            _ => return None,
        };
        Some(Taken {
            env,
            fn_ty,
            ty: Some(ty),
        })
    }

    /// Starts the body of the closure `frame`, which `return`, `?` and `fail` in it leave with a
    /// `ret`, and gives where the check stands in the body around it.
    fn enter_closure(&mut self, frame: ClosureFrame, ret: TyId) -> Flow {
        self.walk.closure_frames.push(frame);
        mem::replace(&mut self.flow, Flow::new(Some(ret)))
    }

    fn leave_closure(&mut self, outer: Flow) -> ClosureFrame {
        debug_assert!(self.flow.loops.is_empty());
        debug_assert_eq!(self.flow.defer_loops, None);
        self.flow = outer;
        self.walk
            .closure_frames
            .pop()
            .expect("a closure is being checked")
    }

    /// The closure whose body `root` is, of the parameters `params`, as a value of the
    /// `fn` it is taken as: a struct of what it captures, given by reference or by value.
    fn closure_value(
        &mut self,
        node: NodeId,
        taken: Taken,
        mut frame: ClosureFrame,
        params: Range<u32>,
        root: ExprId,
    ) -> ExprId {
        // In the order of the fields of the tuple of them, by name.
        let program = &*self.names.program;
        frame
            .captures
            .sort_unstable_by(|a, b| program.symbols[a.name].cmp(&program.symbols[b.name]));
        let mark = self.walk.stack.len();
        for (field, capture) in (0..).zip(&frame.captures) {
            let &Capture {
                binding, by, node, ..
            } = capture;
            let ty = self.resolved(self.body.bindings[binding].ty);
            let place = self.push(Expr::Binding(binding), ty, node);
            let value = match by {
                CaptureBy::Ref | CaptureBy::Mut => {
                    let (mutability, borrow) = match by {
                        CaptureBy::Ref => (Mutability::Shared, Borrow::Shared),
                        _ => (Mutability::Mutable, Borrow::Mutable),
                    };
                    let ty = self.names.reference(mutability, ty);
                    self.push(Expr::Ref { borrow, place }, ty, node)
                }
                // The closure or the arm around this one may have it, and may not give it away.
                CaptureBy::Value if self.allowed(ty, self.names.at(node), Use::Captured) => {
                    self.taken(place)
                }
                CaptureBy::Value => self.error_expr(node),
            };
            let init = self.push(Expr::Init { field, value }, ty, node);
            self.walk.stack.push(init);
        }
        let inits = self.take_list(mark);
        self.closure_of(node, taken, frame.captures, inits, params, root)
    }

    /// The closure whose body `root` is, as [`closure_value`](Self::closure_value) gives it, with
    /// each of `captures` set by its place in `inits`.
    fn closure_of(
        &mut self,
        node: NodeId,
        taken: Taken,
        mut captures: Vec<Capture>,
        inits: IdList<Expr>,
        params: Range<u32>,
        root: ExprId,
    ) -> ExprId {
        let owner = self.body.function.expect("a body is being checked");
        let def = self.closure_def(owner, node);
        let closure_ty = match self.identity_args(owner) {
            Ok(args) => self.names.intern(TyKind::Closure(ClosureTy { def, args })),
            Err(Reported(())) => self.error,
        };
        let value = self.push(Expr::Struct { inits }, closure_ty, node);
        // One of its own type is held to what it is taken as, where it is.
        if taken.ty.is_some() {
            self.crosses(closure_ty, taken.fn_ty.head.threads, node);
        }
        let value = match (taken.ty, taken.env) {
            (None, _) => value,
            (Some(taken_ty), Env::Shared | Env::Mutable) => {
                let (mutability, borrow) = match taken.env {
                    Env::Shared => (Mutability::Shared, Borrow::Shared),
                    _ => (Mutability::Mutable, Borrow::Mutable),
                };
                let ty = self.names.reference(mutability, closure_ty);
                let reference = self.push(
                    Expr::Ref {
                        borrow,
                        place: value,
                    },
                    ty,
                    node,
                );
                self.push(Expr::Unsize(reference), taken_ty, node)
            }
            (Some(taken_ty), Env::Owned) => self.push(Expr::Own(value), taken_ty, node),
        };
        let start = index::from_usize(self.body.captures.len());
        self.body.captures.append(&mut captures);
        let captures = start..index::from_usize(self.body.captures.len());
        self.body.closures.push(ClosureBody {
            def,
            ty: closure_ty,
            root,
            params,
            captures,
            env: taken.env,
            ret: taken.fn_ty.ret,
            result_from: taken.fn_ty.head.result_from,
            given: taken.fn_ty.given,
        });
        self.keep_captures(self.body.closures.len() - 1);
        value
    }

    /// Declares the closure written at `node` of the function `owner`, in the scope of its
    /// generic parameters and their bounds.
    fn closure_def(&mut self, owner: DefId, node: NodeId) -> DefId {
        let program = &mut *self.names.program;
        let name = format!("{{closure#{}}}", self.body.closures.len());
        let name = program.symbols.intern(&name);
        let module = program.defs[owner].module;
        let def = program.push_def(Def {
            kind: DefKind::Closure,
            name,
            module,
            node,
            visibility: Visibility::Private,
            parent: Parent::Body(owner),
        });
        let generics = program.generics[owner].clone();
        let row = program.generics.push(generics);
        debug_assert_eq!(row, def);
        let bounds = program.bounds[owner].clone();
        let row = program.bounds.push(bounds);
        debug_assert_eq!(row, def);
        // Checked with its function, which says how it ends.
        program.bodies[def] = Lazy::Running;
        self.body.closure_defs.push(def);
        def
    }

    /// The closure `def` of the body.
    fn closure_body(&self, def: DefId) -> ClosureBody {
        let mut closures = self.body.closures.iter();
        let closure = closures.find(|closure| closure.def == def);
        closure
            .expect("a closure's type is of the body it is written in")
            .clone()
    }

    /// The `fn` type of a closure of the body, as far as its types are known.
    fn fn_of_closure(&mut self, closure: &ClosureBody) -> FnTy {
        FnTy {
            head: FnHead {
                result_from: closure.result_from,
                threads: ThreadMarks::NONE,
            },
            params: self.param_tys(closure.params.clone()),
            ret: closure.ret,
            given: closure.given,
            given_params: Program::NO_POSITIONS,
        }
    }

    /// Holds the closure `def`, of the type `closure_ty`, given as `env` says at `node`, to the
    /// `fn_ty` it is taken as. What it is not is reported.
    pub(super) fn closure_as(
        &mut self,
        ClosureTy { def, .. }: ClosureTy,
        closure_ty: TyId,
        fn_ty: FnTy,
        env: Env,
        node: NodeId,
    ) {
        self.crosses(closure_ty, fn_ty.head.threads, node);
        let closure = self.closure_body(def);
        let at = self.names.at(node);
        let found = self.fn_of_closure(&closure);
        if !self.is_fn_of_closure(found, fn_ty, at) {
            let ret = self.resolved(found.ret);
            let found = FnTy { ret, ..found };
            let ty = self.names.intern(TyKind::Fn(found));
            if !self.names.program.types.facts(ty).holds_error {
                let _reported = self.other_fn(found, fn_ty, node);
            }
            return;
        }
        match (closure.env, env) {
            (Env::Shared, _)
            | (Env::Mutable, Env::Mutable | Env::Owned)
            | (Env::Owned, Env::Owned) => {}
            (Env::Mutable, Env::Shared) => {
                self.names
                    .error(SemaError::Place(PlaceError::ClosureLentChanges { at }));
            }
            (Env::Owned, Env::Shared | Env::Mutable) => {
                self.names
                    .error(SemaError::Place(PlaceError::ClosureLentOnce { at }));
            }
        }
    }

    /// Whether a closure of the `fn` type `found` is one of `expected`.
    fn is_fn_of_closure(&mut self, found: FnTy, expected: FnTy, at: Location) -> bool {
        let count = self.names.program.types.lists[found.params].len();
        self.names.program.types.lists[expected.params].len() == count
            && (0..count).all(|nth| {
                let lists = &self.names.program.types.lists;
                let (found, expected) = (lists[found.params][nth], lists[expected.params][nth]);
                self.is_same(found, expected, at)
            })
            && self.is_same(found.ret, expected.ret, at)
            && found.head.result_from == expected.head.result_from
            && self.settled_given(found.ret, found.given)
                == self.settled_given(expected.ret, expected.given)
    }

    /// `closure`, a value of a closure's own type where a `fn` is taken, as that `fn`; `None`
    /// where the two are not these.
    pub(super) fn closure_given(
        &mut self,
        closure: ExprId,
        found: TyId,
        expected: TyId,
    ) -> Option<ExprId> {
        let (TyKind::Closure(closure_ty), TyKind::Fn(fn_ty)) =
            (self.kind(found), self.kind(expected))
        else {
            return None;
        };
        let node = self.node(closure);
        self.closure_as(closure_ty, found, fn_ty, Env::Owned, node);
        let body = self.closure_body(closure_ty.def);
        Some(if body.env == Env::Owned {
            self.push(Expr::Own(closure), expected, node)
        } else {
            self.called_once(closure, &body, expected, fn_ty)
        })
    }

    /// `closure`, whose function `body` is lent its captures, as a `fn` of the type `expected`,
    /// which its function owns: another closure, which holds it and calls it.
    fn called_once(
        &mut self,
        closure: ExprId,
        body: &ClosureBody,
        expected: TyId,
        fn_ty: FnTy,
    ) -> ExprId {
        let node = self.node(closure);
        let name = self.names.program.symbols.intern("closure");
        let held = self.hidden_binding(name, body.ty, Mutability::Mutable, node);
        let first = self.body.bindings.len();
        let mark = self.walk.stack.len();
        for param in body.params.clone() {
            let Binding { name, ty, .. } = self.body.bindings[BindingId::new(param)];
            let param = self.hidden_binding(name, ty, Mutability::Shared, node);
            let arg = self.push(Expr::Binding(param), ty, node);
            self.walk.stack.push(arg);
        }
        let params = first..self.body.bindings.len();
        let args = self.take_list(mark);
        let place = self.push(Expr::Binding(held), body.ty, node);
        let callee = self.closure_called(place, body);
        let root = self.push(Expr::CallFn { callee, args }, body.ret, node);
        let init = Expr::Init {
            field: 0,
            value: closure,
        };
        let init = self.push(init, body.ty, node);
        let mark = self.walk.stack.len();
        self.walk.stack.push(init);
        let inits = self.take_list(mark);
        let captures = Vec::from([Capture {
            binding: held,
            by: CaptureBy::Value,
            node,
            name,
        }]);
        let taken = Taken {
            env: Env::Owned,
            fn_ty: FnTy {
                head: FnHead {
                    result_from: body.result_from,
                    ..fn_ty.head
                },
                ret: body.ret,
                given: body.given,
                ..fn_ty
            },
            ty: Some(expected),
        };
        self.closure_of(node, taken, captures, inits, params, root)
    }

    /// The closure `body` in `place` as the `fn` that a call of it calls: lent, or given away
    /// where its function owns its captures.
    fn closure_called(&mut self, place: ExprId, body: &ClosureBody) -> ExprId {
        let node = self.node(place);
        let fn_ty = self.fn_of_closure(body);
        let fn_ty = self.names.intern(TyKind::Fn(fn_ty));
        let (mutability, borrow) = match body.env {
            Env::Shared => (Mutability::Shared, Borrow::Shared),
            Env::Mutable => {
                self.changeable(place, Change::Borrow);
                (Mutability::Mutable, Borrow::TwoPhase)
            }
            Env::Owned => {
                let closure = self.taken(place);
                return self.push(Expr::Own(closure), fn_ty, node);
            }
        };
        let ty = self.names.reference(mutability, body.ty);
        let reference = self.push(Expr::Ref { borrow, place }, ty, node);
        let ty = self.names.reference(mutability, fn_ty);
        self.push(Expr::Unsize(reference), ty, node)
    }

    /// The generic parameters of `def` as its arguments for itself.
    fn identity_args(&mut self, def: DefId) -> Result<ArgsId, Reported> {
        let count = self.names.program.generics[def].len();
        let mut args = Vec::with_capacity(count);
        for nth in 0..count {
            args.push(self.names.param_arg(index::from_usize(nth))?);
        }
        Ok(self.names.program.types.args.intern(&args))
    }

    /// The error of a value of what the closure being checked captures as `binding`, moved
    /// out at `at` where the closure does not own it.
    pub(super) fn out_of_capture(
        &self,
        binding: BindingId,
        why: CaptureWhy,
        at: Location,
    ) -> SemaError {
        let name = self.body.bindings[binding].name;
        SemaError::Place(PlaceError::MoveOutOfCapture { name, why, at })
    }

    /// Notes that the code being checked uses a binding: each closure around it that the binding
    /// is declared outside of captures it, as one holds what the ones inside it do.
    pub(super) fn capture(&mut self, binding: BindingId, node: NodeId) {
        for nth in (0..self.walk.closure_frames.len()).rev() {
            let frame = &mut self.walk.closure_frames[nth];
            if binding.index() >= frame.first || frame.captured(binding).is_some() {
                return;
            }
            // What is passed for an effect is copied, whatever a `move` says.
            let by = match (frame.written, self.body.bindings[binding].role) {
                (Written::ByRef, Role::Named) => CaptureBy::Ref,
                _ => CaptureBy::Value,
            };
            let name = self.capture_name(binding);
            self.walk.closure_frames[nth].captures.push(Capture {
                binding,
                by,
                node,
                name,
            });
        }
    }

    /// What a closure of the body `body` returns, which its `fn` says is `ret`. Where nothing states
    /// that yet and the body has a `return`, a `?` or a `fail`, what takes the result of the call the
    /// closure is an argument of does, as the type of `let x: Option[i32] = made(|| find()? + 1)`.
    fn stated_result(&mut self, ret: TyId, body: NodeId) -> TyId {
        let ret = self.resolved(ret);
        if let TyKind::Infer(_) = self.kind(ret)
            && let Some(Called { ty, expected }) = self.walk.called
            && self.has_exit(body)
            && self.could_be(ty, expected)
        {
            // The call's result is held to its place itself, once its arguments are read.
            let mark = self.body.put_off.len();
            self.fits(ty, expected, self.names.at(body));
            self.body.put_off.truncate(mark);
        }
        self.resolved(ret)
    }

    /// Whether the code at `body` has a `return`, a `?` or a `fail`, in no closure inside it.
    fn has_exit(&self, body: NodeId) -> bool {
        let mut open = Vec::from([body]);
        while let Some(node) = open.pop() {
            match self.names.node(node) {
                Node::Return { .. } | Node::Fail { .. } | Node::Try { .. } => return true,
                Node::Closure { .. } => {}
                _ => self.names.children(node, &mut open),
            }
        }
        false
    }

    /// Whether the code being checked is of a closure that no `fn` type states the result of.
    pub(super) fn is_in_own_closure(&self) -> bool {
        let frame = self.walk.closure_frames.last();
        frame.is_some_and(|frame| frame.env_by == EnvBy::Body)
    }

    /// How a place whose binding is `binding` is reached in the closure being checked, where
    /// the closure captures it and does not own it.
    pub(super) fn captured_reach(&self, binding: BindingId) -> Option<Reach> {
        let frame = self.walk.closure_frames.last()?;
        let capture = frame
            .captures
            .iter()
            .find(|capture| capture.binding == binding)?;
        match (capture.by, frame.env, frame.env_by) {
            // What it gives away makes it one called once.
            (CaptureBy::Value, Env::Owned, _) | (CaptureBy::Value, _, EnvBy::Body) => None,
            (CaptureBy::Value, _, EnvBy::Place) => {
                Some(Reach::Captured(binding, CaptureWhy::CalledAgain))
            }
            (CaptureBy::Ref | CaptureBy::Mut, _, _) => {
                Some(Reach::Captured(binding, CaptureWhy::ByReference))
            }
        }
    }

    /// The code being checked changes `binding`, or what a `&mut` it holds refers to, at `at`.
    /// Each closure around it that captures it, up to one that holds a value of its own, is
    /// taken as no `&fn`, and holds a `&mut` to what it captured by reference.
    pub(super) fn capture_changed(&mut self, binding: BindingId, at: Location) {
        for frame in self.walk.closure_frames.iter_mut().rev() {
            let (env, env_by) = (frame.env, frame.env_by);
            let Some(capture) = frame.captured(binding) else {
                return;
            };
            if (env, env_by) == (Env::Shared, EnvBy::Place) {
                let name = self.body.bindings[binding].name;
                self.names
                    .error(SemaError::Place(PlaceError::ClosureChanges { name, at }));
                return;
            }
            let is_own = capture.by == CaptureBy::Value;
            if !is_own {
                capture.by = CaptureBy::Mut;
            }
            if env == Env::Shared {
                frame.env = Env::Mutable;
            }
            if is_own {
                return;
            }
        }
    }

    /// `f(a, b)`, of `place`, a binding, a field or a value in parentheses, written at
    /// `callee`: a call of a closure, or of the one a `fn` holds, or a `&fn`, a `&mut fn` or a
    /// `Box[fn]` refers to.
    pub(super) fn call_fn(
        &mut self,
        mut place: ExprId,
        callee: NodeId,
        args: NodeList,
        node: NodeId,
    ) -> ExprId {
        while let Some(value) = self.box_get(place) {
            place = value;
        }
        let mut ty = self.known(self.body.tys[place], callee);
        while let TyKind::Ref { pointee, .. } = self.kind(ty)
            && matches!(self.kind(pointee), TyKind::Closure(_) | TyKind::Ref { .. })
        {
            place = self.push(Expr::Deref(place), pointee, callee);
            ty = pointee;
        }
        if let TyKind::Closure(ClosureTy { def, .. }) = self.kind(ty) {
            let body = self.closure_body(def);
            place = self.closure_called(place, &body);
            ty = self.ty(place);
        }
        let fn_ty = match self.kind(ty) {
            TyKind::Ref { pointee, .. } => match self.kind(pointee) {
                TyKind::Fn(fn_ty) => Some(fn_ty),
                _ => None,
            },
            TyKind::Fn(fn_ty) => Some(fn_ty),
            _ => None,
        };
        let Some(fn_ty) = fn_ty else {
            if ty != self.error {
                self.expected(Expected::Function, callee);
            }
            self.arguments_alone(args);
            return self.error_expr(node);
        };
        // A `&fn` is copied and a `&mut fn` lent on; a `fn` is called once, and given away.
        let callee = match self.kind(ty) {
            TyKind::Fn(_) => self.taken(place),
            _ => self.given(place, Expect::Type(ty), Borrow::TwoPhase),
        };
        let count = self.names.program.fn_written_count(fn_ty.params);
        if args.len() != count {
            let at = self.names.at(node);
            self.names
                .error(SemaError::Check(CheckError::ArgumentCount {
                    expected: count,
                    found: args.len(),
                    at,
                }));
            self.arguments_alone(args);
            return self.error_expr(node);
        }
        let mark = self.walk.stack.len();
        for nth in 0..args.len() {
            let mut arg = self.names.nth(args, nth);
            let mut param =
                Some(self.names.program.types.lists[fn_ty.params][index::to_usize(nth)]);
            if let Node::Labeled { value, .. } = self.names.node(arg) {
                let at = self.names.at(arg);
                self.names
                    .error(SemaError::Check(CheckError::LabeledArgument { at }));
                (arg, param) = (value, None);
            }
            let arg = self.argument(arg, Expect::Type(param.unwrap_or(self.error)));
            self.walk.stack.push(arg);
        }
        for nth in index::to_usize(count)..self.names.program.types.lists[fn_ty.params].len() {
            let ty = self.names.program.types.lists[fn_ty.params][nth];
            let effect = self.names.program.effect_of_pair(ty);
            // What is reported leaves the argument out of a body that is not lowered.
            let _passed = self.pass_pair(effect.expect("counted as one"), EffectCallee::Fn, node);
        }
        let args = self.take_list(mark);
        self.push(Expr::CallFn { callee, args }, fn_ty.ret, node)
    }

    /// Keeps what the closure `nth` of the body captures, in the types known now: its settled
    /// ones take their place at the body's end.
    fn keep_captures(&mut self, nth: usize) {
        let ClosureBody {
            def,
            ty: closure_ty,
            captures: Range { start, end },
            ..
        } = self.body.closures[nth];
        let mut fields = Vec::new();
        let mut held = Vec::new();
        for nth in index::to_usize(start)..index::to_usize(end) {
            let Capture {
                binding, by, name, ..
            } = self.body.captures[nth];
            let Binding { ty, role, .. } = self.body.bindings[binding];
            if let Role::Effect(effect) = role {
                held.push((name, effect));
            }
            let ty = self.resolved(ty);
            let ty = match by {
                CaptureBy::Ref => self.names.reference(Mutability::Shared, ty),
                CaptureBy::Mut => self.names.reference(Mutability::Mutable, ty),
                CaptureBy::Value => ty,
            };
            fields.push(TupleField { name, ty });
        }
        let program = &mut *self.names.program;
        let captures = if fields.is_empty() {
            program.types.intern(TyKind::Unit)
        } else {
            program.tuple(&mut fields)
        };
        program.closure_captures.insert(def, captures);
        program.closure_effects.insert(def, held);
        program.closure_tuples.insert(closure_ty, captures);
    }

    /// Reports the first expression whose type holds a `fn` that takes or gives a closure's own
    /// type: which references such a `fn` holds is told before those the closure captures are known.
    pub(super) fn refuse_fn_of_closure(&mut self) {
        let types = &self.names.program.types;
        let is_one = |ty: TyId| types.facts(ty).holds_fn_of_closure;
        let mut exprs = self.body.exprs.ids();
        let written = exprs.find(|&expr| is_one(self.body.tys[expr]));
        let written = written.or_else(|| {
            let mut closures = self.body.closures.iter();
            let closure = closures.find(|closure| types.facts(closure.ret).holds_closure);
            closure.map(|closure| closure.root)
        });
        if let Some(expr) = written {
            let at = self.names.at(self.node(expr));
            self.names
                .error(SemaError::Check(CheckError::ClosureInFn { at }));
        }
    }

    /// Each closure of the body with the types its function's settled: what it captures, as
    /// the program keeps it, and its signature.
    pub(super) fn settle_closures(&mut self) {
        let mut tys = Vec::new();
        for nth in 0..self.body.closures.len() {
            self.keep_captures(nth);
            let ClosureBody {
                def,
                ty,
                params: Range { start, end },
                env,
                ret,
                result_from,
                given,
                ..
            } = self.body.closures[nth];
            let given = self.settled_given(ret, given);
            let ret = self.resolved(ret);
            self.body.closures[nth].ret = ret;
            self.body.closures[nth].given = given;
            let env_ty = match env {
                Env::Shared => self.names.reference(Mutability::Shared, ty),
                Env::Mutable => self.names.reference(Mutability::Mutable, ty),
                Env::Owned => ty,
            };
            tys.clear();
            tys.extend((start..end).map(|binding| self.body.bindings[BindingId::new(binding)].ty));
            let program = &mut *self.names.program;
            let passed = tys.iter().filter_map(|&ty| program.effect_of_pair(ty));
            let passed: Vec<UsedEffect> = passed
                .map(|def| UsedEffect {
                    def,
                    passing: Passing::Table,
                })
                .collect();
            let effects = program.effects.intern(&passed);
            let result_from = program.past_captures(result_from);
            tys.insert(0, env_ty);
            let params = program.types.lists.intern(&tys);
            program.signatures[def] = Lazy::Done(Ok(Signature {
                params,
                ret,
                has_receiver: false,
                safety: Safety::Safe,
                arity: Arity::Fixed,
                effects,
                result_from,
                given,
            }));
        }
    }
}
