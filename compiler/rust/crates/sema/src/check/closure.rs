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
use crate::check::{Checker, Expect, Reach, StatedArgs, Use};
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
use crate::program::reported::Reported;
use crate::program::result_source::ResultSource;
use crate::program::signature::{Arity, Signature};
use crate::program::ty::{ArgsId, ClosureTy, FnHead, FnTy, ThreadMarks, TupleField, TyId, TyKind};
use crate::program::unbuilt::Unbuilt;
use crate::program::used_effect::{Passing, UsedEffect};

/// A closure whose body is being checked.
#[derive(Debug)]
pub(super) struct ClosureFrame {
    /// Its first binding: one declared before it is of the code around it, and is captured.
    first: u32,
    env: Env,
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

/// A `fn` type a closure is given to: how, and the `fn`.
#[derive(Debug, Clone, Copy)]
struct Taken {
    env: Env,
    fn_ty: FnTy,
    /// The type of the place: `&fn`, `&mut fn` or `fn`; `None` where the closure is a value of
    /// its own type, which a `Box` is made of.
    ty: Option<TyId>,
}

impl Checker<'_> {
    /// `|p| …` or `move |p| …`, written where `expect` states a `&fn`, a `&mut fn` or a `fn`.
    pub(super) fn closure(
        &mut self,
        node: NodeId,
        written: Written,
        params: NodeList,
        body: NodeId,
        expect: Expect,
    ) -> ExprId {
        let Some(taken) = self.fn_taken(expect) else {
            return self.not_taken(expect, node);
        };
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
        let ret = self.stated_result(taken.fn_ty.ret, body);
        let first = self.body.bindings.len();
        let outer = self.enter_closure(
            ClosureFrame {
                first,
                env: taken.env,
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
            let declared = self.names.program.types.lists[taken.fn_ty.params][index::to_usize(nth)];
            if let Some(ty) = ty {
                let written = self.names.ty(ty, Audience::Module);
                let at = self.names.at(ty);
                if !self.fits(written, declared, at) {
                    self.names.error(SemaError::Check(CheckError::Mismatch {
                        expected: declared,
                        found: written,
                        at,
                    }));
                }
            }
            let token = self.names.first_token(pattern);
            let (name, mutability) = match self.names.node(pattern) {
                Node::Name => (token, Mutability::Shared),
                Node::MutBind { name } => (name, Mutability::Mutable),
                node => {
                    let param = self.push_binding(token, declared, Mutability::Shared);
                    self.body.bindings[param].name = self.names.node_symbol(pattern);
                    if node != Node::Wildcard {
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
        self.enter_fn_effects(taken.fn_ty, node);
        let params = first..self.body.bindings.len();
        let stmts = self.take_apart(&taken_apart);
        self.walk.pat_names.truncate(names);
        let expect = if ret == self.unit {
            Expect::Discard
        } else {
            Expect::Returned(ret)
        };
        let mut root = self.expr(body, expect);
        if !stmts.is_empty() {
            let ty = self.ty(root);
            let tail = Some(root);
            root = self.push(Expr::Block { stmts, tail }, ty, body);
        }
        self.names.leave(scope);
        self.walk.in_force.truncate(in_force);
        let frame = self.leave_closure(outer);
        self.closure_value(node, taken, frame, params, root)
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

    /// A function, `def`, named where `expect` states a `&fn`, a `&mut fn` or a `fn`: a
    /// closure that captures nothing and calls it.
    pub(super) fn function_value(&mut self, def: DefId, node: NodeId, expect: Expect) -> ExprId {
        let Some(taken) = self.fn_taken(expect) else {
            return self.not_taken(expect, node);
        };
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
        let found = self.fn_of(signature, generics, taken.fn_ty.head.threads);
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
        let first = self.body.bindings.len();
        let frame = ClosureFrame {
            first,
            env: taken.env,
            written: Written::ByRef,
            captures: Vec::new(),
        };
        let token = self.names.first_token(node);
        let mark = self.walk.stack.len();
        for nth in 0..count {
            let ty = self.names.program.types.lists[written.params][nth];
            let name = self.names.param_name(def, index::from_usize(nth));
            let binding = self.body.bindings.push(Binding {
                name,
                ty,
                mutability: Mutability::Shared,
                role: Role::Named,
            });
            self.body.binding_tokens.push(token);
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

    /// `fn_ty` with the first `count` of its parameters alone.
    fn written_fn(&mut self, fn_ty: FnTy, count: usize) -> FnTy {
        let written = self.names.program.types.lists[fn_ty.params][..count].to_vec();
        let params = self.names.program.types.lists.intern(&written);
        FnTy { params, ..fn_ty }
    }

    /// A closure or a function written where no `fn` is taken: one where the type taken is
    /// an error says nothing more.
    fn not_taken(&mut self, expect: Expect, node: NodeId) -> ExprId {
        match expect.ty() {
            Some(ty) if self.resolved(ty) == self.error => self.error_expr(node),
            _ => self.unbuilt(Unbuilt::FnUnstated, node),
        }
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
        mem::replace(&mut self.flow, Flow::new(ret))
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
        let owner = self.body.function.expect("a body is being checked");
        let def = self.closure_def(owner, node);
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
        let closure_ty = match self.identity_args(owner) {
            Ok(args) => self.names.intern(TyKind::Closure(ClosureTy { def, args })),
            Err(Reported(())) => self.error,
        };
        let value = self.push(Expr::Struct { inits }, closure_ty, node);
        // One a `Box` is made of is held to what the `Box` is taken as.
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
        self.body.captures.append(&mut frame.captures);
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

    /// Whether the closure `def`, written in the body, is one of `fn_ty`.
    pub(super) fn is_closure_of(&mut self, def: DefId, fn_ty: FnTy, at: Location) -> bool {
        let Some(closure) = self.body.closures.iter().find(|closure| closure.def == def) else {
            return false;
        };
        let (params, ret) = (closure.params.clone(), closure.ret);
        let (result_from, given) = (closure.result_from, closure.given);
        let count = index::to_usize(params.end - params.start);
        self.names.program.types.lists[fn_ty.params].len() == count
            && params.zip(0..count).all(|(binding, nth)| {
                let found = self.body.bindings[BindingId::new(binding)].ty;
                let expected = self.names.program.types.lists[fn_ty.params][nth];
                self.is_same(found, expected, at)
            })
            && self.is_same(ret, fn_ty.ret, at)
            && result_from == fn_ty.head.result_from
            && self.settled_given(ret, given) == self.settled_given(fn_ty.ret, fn_ty.given)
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

    /// How a place whose binding is `binding` is reached in the closure being checked, where
    /// the closure captures it and does not own it.
    pub(super) fn captured_reach(&self, binding: BindingId) -> Option<Reach> {
        let frame = self.walk.closure_frames.last()?;
        let capture = frame
            .captures
            .iter()
            .find(|capture| capture.binding == binding)?;
        match (capture.by, frame.env) {
            (CaptureBy::Value, Env::Owned) => None,
            (CaptureBy::Value, _) => Some(Reach::Captured(binding, CaptureWhy::CalledAgain)),
            (CaptureBy::Ref | CaptureBy::Mut, _) => {
                Some(Reach::Captured(binding, CaptureWhy::ByReference))
            }
        }
    }

    /// The code being checked changes `binding`, or what a `&mut` it holds refers to, at `at`.
    /// Each closure around it that captures it, up to one that holds a value of its own, is
    /// taken as no `&fn`, and holds a `&mut` to what it captured by reference.
    pub(super) fn capture_changed(&mut self, binding: BindingId, at: Location) {
        for frame in self.walk.closure_frames.iter_mut().rev() {
            let env = frame.env;
            let Some(capture) = frame.captured(binding) else {
                return;
            };
            if env == Env::Shared {
                let name = self.body.bindings[binding].name;
                self.names
                    .error(SemaError::Place(PlaceError::ClosureChanges { name, at }));
                return;
            }
            match capture.by {
                CaptureBy::Ref => capture.by = CaptureBy::Mut,
                CaptureBy::Mut => {}
                CaptureBy::Value => return,
            }
        }
    }

    /// `f(a, b)`, of `place`, a binding, a field or a value in parentheses, written at
    /// `callee`: a call of the closure a `fn` holds, or a `&fn`, a `&mut fn` or a `Box[fn]`
    /// refers to.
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
        let ty = self.known(self.body.tys[place], callee);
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

    /// Each closure of the body with the types its function's settled: what it captures, as
    /// the program keeps it, and its signature.
    pub(super) fn settle_closures(&mut self) {
        let mut fields = Vec::new();
        let mut tys = Vec::new();
        for nth in 0..self.body.closures.len() {
            let ClosureBody {
                def,
                ty,
                params: Range { start, end },
                captures:
                    Range {
                        start: first,
                        end: last,
                    },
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
            fields.clear();
            let mut held = Vec::new();
            for nth in index::to_usize(first)..index::to_usize(last) {
                let Capture {
                    binding, by, name, ..
                } = self.body.captures[nth];
                let Binding { ty, role, .. } = self.body.bindings[binding];
                if let Role::Effect(effect) = role {
                    held.push((name, effect));
                }
                let ty = match by {
                    CaptureBy::Ref => self.names.reference(Mutability::Shared, ty),
                    CaptureBy::Mut => self.names.reference(Mutability::Mutable, ty),
                    CaptureBy::Value => ty,
                };
                fields.push(TupleField { name, ty });
            }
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
            let captures = if fields.is_empty() {
                program.types.intern(TyKind::Unit)
            } else {
                program.tuple(&mut fields)
            };
            program.closure_captures.insert(def, captures);
            program.closure_effects.insert(def, held);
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
