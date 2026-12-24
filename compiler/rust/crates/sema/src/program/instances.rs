//! Every function a program runs, each with the arguments it runs with.

use alloc::vec::Vec;

use collections::{IndexMap, index};
use syntax::{Mutability, NodeId};

use crate::check::Checker;
use crate::mir::{BlockId, Callee, Mir, Operand, Rvalue, Statement, Terminator};
use crate::program::Program;
use crate::program::def::{DefId, DefKind};
use crate::program::error::SemaError;
use crate::program::error::comptime_error::ComptimeError;
use crate::program::error::instance_error::InstanceError;
use crate::program::instance::{Caller, DefaultTaken, Instance, InstanceId};
use crate::program::lazy::Lazy;
use crate::program::reported::Reported;
use crate::program::signature::Signature;
use crate::program::solve::Called;
use crate::program::ty::{Arg, ArgsId, ClosureTy, FnTy, TyId, TyKind, TysId};
use crate::program::types::NODES_MAX;
use crate::program::vtable::VTable;

/// Who runs what is reached.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum RunBy {
    /// The interpreter as the program is compiled, which answers each intrinsic itself.
    Compiler,
    /// An executable too, whose intrinsics call functions of the library.
    Executable,
}

impl Program {
    /// What an instance is: its function and the arguments of the function's parameters.
    pub fn instance(&self, instance: InstanceId) -> Instance {
        self.instances[instance]
    }

    /// Makes every instance the bodies of `roots` reach, with how deep inside others each
    /// root was made, and each one's body: a function's checked where it is not yet, and a
    /// generic one's with its arguments put in, breadth first, so each is reached as shallow
    /// as it can be. Each call is changed to the instance it calls. An instance made
    /// [`INSTANCE_DEPTH_MAX`](Self::INSTANCE_DEPTH_MAX) deep inside others, or past the
    /// limit of them, is reported, and is not made. A function whose body is being checked
    /// is in a circle with the comptime value that runs it, which is reported. Where an
    /// instance reached has no body, as its function has an error, or holds a value of a type
    /// that has one, the result is that.
    pub(crate) fn reach_instances(
        &mut self,
        mut queue: Vec<(InstanceId, u32)>,
        run_by: RunBy,
    ) -> Result<(), Reported> {
        let mut reached = Ok(());
        let mut queued: IndexMap<InstanceId, ()> =
            queue.iter().map(|&(root, _)| (root, ())).collect();
        let mut calls = Vec::new();
        let mut tables = Vec::new();
        let mut upcasts = Vec::new();
        let mut reaches = Vec::new();
        let mut slots = Vec::new();
        let mut cursor = 0;
        while let Some(&(caller, depth)) = queue.get(cursor) {
            cursor += 1;
            calls.clear();
            tables.clear();
            upcasts.clear();
            reaches.clear();
            let mir = self.mirs.get(&caller).expect("walked as it has a body");
            // One of a type that holds an error, which the body itself has not.
            let held = mir.locals.iter().map(|local| local.ty);
            if held
                .chain(mir.measured())
                .any(|ty| self.layout(ty).is_none())
            {
                reached = Err(Reported(()));
                continue;
            }
            for block in mir.blocks.ids() {
                let node = mir.blocks[block].node;
                if let Terminator::Call { callee, .. } = mir.blocks[block].terminator {
                    calls.push((block, callee, node));
                }
                for &statement in mir.statements(block) {
                    match statement {
                        Statement::Assign(_, Rvalue::Erase { operand, ty }) => {
                            let (Operand::Copy(place) | Operand::Move(place)) = operand else {
                                unreachable!("a reference erased is no constant");
                            };
                            let reference = mir.place_ty(self, place);
                            let from = self.pointee(reference);
                            if let TyKind::Dyn(from) = self.types[from] {
                                upcasts.push((from.unmarked(), ty, node));
                                continue;
                            }
                            // The table takes the place of a second word.
                            debug_assert!(!self.is_unsized(from));
                            tables.push((from, ty, node));
                        }
                        Statement::Assign(_, Rvalue::Own { place, ty }) => {
                            tables.push((mir.place_ty(self, place), ty, node));
                        }
                        _ => {}
                    }
                }
            }
            for &(block, callee, node) in &calls {
                match callee {
                    Callee::Item { def, args } => {
                        let Ok(called) = self.called_of(def, args, caller, node) else {
                            reached = Err(Reported(()));
                            continue;
                        };
                        let written = match called {
                            Called::Instance(called) => {
                                let instance = self.reached_by(called, caller, node);
                                reaches.push((instance, node));
                                Callee::Instance(instance)
                            }
                            Called::Virtual { slot } => {
                                let signature = self.signature(def);
                                // What it takes after `self`, which the table's function
                                // takes as the first word of the reference to the `dyn`.
                                let params = self.types.lists[signature.params][1..].to_vec();
                                let params = self.types.lists.intern(&params);
                                let (params, ret) = (
                                    self.subst_tys(params, args, None),
                                    self.subst(signature.ret, args),
                                );
                                self.virtual_callee(params, ret, slot)
                            }
                        };
                        self.rewrite_callee(caller, block, written);
                    }
                    Callee::Fn(FnTy { params, ret, .. }) => {
                        let slot = self.first_slot();
                        let written = self.virtual_callee(params, ret, slot);
                        self.rewrite_callee(caller, block, written);
                    }
                    Callee::Instance(instance) => reaches.push((instance, node)),
                    Callee::Virtual { .. } => {}
                }
            }
            for &(from, to, node) in &upcasts {
                let function_count =
                    self.first_slot() + index::from_usize(self.dyn_slots(from).len());
                let made = self
                    .tables
                    .add_upcast(&self.types, from, to, function_count);
                tables.extend(made.into_iter().map(|ty| (ty, to, node)));
            }
            // A table calls each instance it holds wherever it is made. One made here puts those it
            // names after it.
            let mut next = 0;
            while let Some(&(ty, of, node)) = tables.get(next) {
                next += 1;
                let table = VTable { ty, of };
                if let Some(made) = self.tables.get(table) {
                    reaches.extend(self.tables.slots(made).iter().map(|&it| (it, node)));
                    continue;
                }
                slots.clear();
                let mut is_whole = true;
                if let Some(def) = self.drop_in_place() {
                    let args = self.types.args.intern(&[Arg::Ty(ty)]);
                    let instance = self.reached_by(Instance { def, args }, caller, node);
                    slots.push(instance);
                }
                let trait_slots = match self.types[of] {
                    TyKind::Dyn(dyn_ty) => self.dyn_slots(dyn_ty),
                    TyKind::Fn(_) => {
                        let TyKind::Closure(ClosureTy { def, args }) = self.types[ty] else {
                            unreachable!("a `fn` is made of a closure");
                        };
                        let instance = self.reached_by(Instance { def, args }, caller, node);
                        slots.push(instance);
                        Vec::new()
                    }
                    _ => unreachable!("a table is of a `dyn` or a `fn`"),
                };
                for (def, trait_args) in trait_slots {
                    let mut args = self.types.args[trait_args].to_vec();
                    args[0] = Arg::Ty(ty);
                    let args = self.types.args.intern(&args);
                    let called = match self.called_of(def, args, caller, node) {
                        Ok(Called::Instance(called)) => called,
                        Ok(Called::Virtual { .. }) => {
                            unreachable!("a `dyn` is made of a type with a table of its own")
                        }
                        // The impl that would give it is reported, or that its type is too large.
                        Err(reported) => {
                            reached = Err(reported);
                            is_whole = false;
                            continue;
                        }
                    };
                    slots.push(self.reached_by(called, caller, node));
                }
                reaches.extend(slots.iter().map(|&it| (it, node)));
                if is_whole {
                    self.tables.push(table, &slots);
                    let taken_as = self.tables.upcasts(&self.types, of);
                    tables.extend(taken_as.iter().map(|&to| (ty, to, node)));
                }
            }
            for &(instance, node) in &reaches {
                if queued.contains_key(&instance) {
                    continue;
                }
                let Instance { def, args } = self.instances[instance];
                if self.defs[def].kind == DefKind::ExternFn {
                    continue;
                }
                let intrinsic = self.intrinsic_of(instance);
                if let Some(intrinsic) = intrinsic {
                    let runtime = match run_by {
                        RunBy::Compiler => None,
                        RunBy::Executable => intrinsic.runtime(),
                    };
                    let runtime = runtime.and_then(|item| self.lang.get(item));
                    if let Some(runtime) = runtime {
                        let called = Instance {
                            def: runtime,
                            args: Self::NO_ARGS,
                        };
                        let runtime = self.reached_by(called, caller, node);
                        let checked = self.body(called.def, node, caller);
                        // One with an error has no body, and is reported.
                        if checked.is_err() || !self.mirs.contains_key(&runtime) {
                            reached = Err(Reported(()));
                        } else if !queued.contains_key(&runtime) {
                            queued.insert(runtime, ());
                            queue.push((runtime, depth));
                        }
                    }
                    continue;
                }
                let called = Instance { def, args };
                let is_supplied =
                    self.builtin_operator(called).is_some() || self.drop_in_place() == Some(def);
                if !is_supplied && let Err(error) = self.body(def, node, caller) {
                    reached = Err(error);
                    continue;
                }
                if !self.mirs.contains_key(&instance) {
                    if self.types.args[args].is_empty() {
                        // Its function has an error, which is reported.
                        reached = Err(Reported(()));
                        continue;
                    }
                    if depth + 1 > Self::INSTANCE_DEPTH_MAX {
                        self.errors
                            .push(SemaError::Instance(InstanceError::InstanceTooDeep {
                                instance,
                            }));
                        reached = Err(Reported(()));
                        continue;
                    }
                    if index::to_usize(self.mirs.len()) >= self.limits.instance_count_max {
                        let at = self.location(self.instances[caller].def, node);
                        let max = self.limits.instance_count_max;
                        self.errors
                            .push(SemaError::Instance(InstanceError::TooManyInstances {
                                at,
                                max,
                            }));
                        return Err(Reported(()));
                    }
                    let made = match self.specializations.get(&instance) {
                        // One being checked, or with an error, which is reported.
                        Some(&specialized) => {
                            self.body(specialized, node, caller).and(Err(Reported(())))
                        }
                        None => self.instantiate(instance),
                    };
                    if let Err(error) = made {
                        reached = Err(error);
                        continue;
                    }
                }
                let depth = if self.types.args[args].is_empty() {
                    depth
                } else {
                    depth + 1
                };
                queued.insert(instance, ());
                queue.push((instance, depth));
            }
        }
        reached
    }

    /// Makes the body of `instance`, of a generic function, and its signature: the function's
    /// with the arguments put in, that of the instance alone where the function reflects, or
    /// what the compiler supplies. An error where the function or a type among the arguments
    /// has one, which is reported.
    pub(crate) fn instantiate(&mut self, instance: InstanceId) -> Result<(), Reported> {
        let called = self.instances[instance];
        let Instance { def, args } = called;
        for nth in 0..self.types.args[args].len() {
            if let Arg::Ty(ty) = self.types.args[args][nth] {
                self.fill(ty);
                if self.is_broken(ty) {
                    return Err(Reported(()));
                }
            }
        }
        let mut signature = self.signature_with(def, args)?;
        let at = self.defs[def].node;
        let supplied = if self.drop_in_place() == Some(def) {
            let pointer = self.types.lists[signature.params][0];
            Some(Mir::of_drop(pointer, signature.ret, at))
        } else if self.builtin_operator(called).is_some() {
            let params = &self.types.lists[signature.params];
            Some(Mir::of_operator(called, params, signature.ret, at))
        } else {
            None
        };
        // A body checked with nothing wrong and not kept is each instance's own.
        let reflects = supplied.is_none()
            && self.bodies[def] == Lazy::Done(Ok(()))
            && !self.generic_mirs.contains_key(&def);
        if reflects {
            self.specialize(instance)?;
        } else {
            let mut mir = if let Some(mir) = supplied {
                mir
            } else {
                let mut mir = self.generic_mirs.get(&def).ok_or(Reported(()))?.clone();
                mir.substitute(self, args);
                mir
            };
            self.put_constants(&mut mir, def)?;
            self.prepare(&mir, def)?;
            mir.keep_erased(self);
            self.keep_mir(instance, mir);
        }
        signature.params = self.passed_params(signature);
        self.instance_signatures.insert(instance, signature);
        Ok(())
    }

    /// The parameters of an instance of `signature` as a call passes them: `()` stands for the
    /// implementation of an effect that has no bytes, as the function knows all there is of it
    /// by its type.
    fn passed_params(&mut self, signature: Signature) -> TysId {
        let mut params = self.types.lists[signature.params].to_vec();
        let first = index::to_usize(self.written_count(signature));
        for param in &mut params[first..] {
            let pointee = self.pointee(*param);
            self.fill(pointee);
            if !self.is_unsized(pointee) && self.layout(pointee).is_some_and(|of| of.size == 0) {
                *param = self.types.intern(TyKind::Unit);
            }
        }
        self.types.lists.intern(&params)
    }

    /// Checks each default that reflects for the type of each impl that takes it, called or not:
    /// the impl states that the function holds for the type, as a derive of it does. One of an
    /// impl with generic parameters is checked where an instance of it is reached.
    pub(crate) fn check_defaults(&mut self) {
        for nth in 0..self.defaults_taken.len() {
            let DefaultTaken { item, args, at } = self.defaults_taken[nth];
            // One of what the compiler brings is not checked yet.
            if self.bodies[item] == Lazy::Pending {
                Checker::check_body(self, item);
            }
            // One with parameters of its own holds for no arguments but a call's.
            if self.generics[item].len() != self.types.args[args].len()
                || self.bodies[item] != Lazy::Done(Ok(()))
                || !self.reflects(item)
            {
                continue;
            }
            let instance = self.instances.intern(Instance { def: item, args });
            if self.callers.get(&instance).is_none() {
                self.callers.insert(instance, Caller { instance: None, at });
            }
            if !self.specializations.contains_key(&instance) {
                // What is wrong with it is reported.
                let _made = self.instantiate(instance);
            }
        }
    }

    /// What [`instance_of`](Self::instance_of) says of a call the body of `caller` makes at `node`.
    /// One with arguments past [`NODES_MAX`] is reported before a walk of them.
    fn called_of(
        &mut self,
        def: DefId,
        args: ArgsId,
        caller: InstanceId,
        node: NodeId,
    ) -> Result<Called, Reported> {
        if self.types.args_facts(args).node_count > NODES_MAX {
            let at = self.location(self.instances[caller].def, node);
            self.errors
                .push(SemaError::Instance(InstanceError::InstanceTooLarge {
                    def,
                    caller,
                    at,
                }));
            return Err(Reported(()));
        }
        self.instance_of(def, args)
    }

    /// The instance `called` is, which the body of `caller` calls at `node`: the first to call
    /// one of a generic function is kept, to say how it was reached.
    fn reached_by(&mut self, called: Instance, caller: InstanceId, node: NodeId) -> InstanceId {
        let is_new = self.instances.get(&called).is_none();
        let instance = self.instances.intern(called);
        if is_new && !self.types.args[called.args].is_empty() {
            let at = self.location(self.instances[caller].def, node);
            self.callers.insert(
                instance,
                Caller {
                    instance: Some(caller),
                    at,
                },
            );
        }
        instance
    }

    /// The call of the function in the slot `slot` of a table, which takes `params` after
    /// what it is called on and returns `ret`: it is given the first word of the reference to
    /// the `dyn`, or of the `fn`, as each function a table holds takes where its value is.
    pub(crate) fn virtual_callee(&mut self, params: TysId, ret: TyId, slot: u32) -> Callee {
        let unit = self.types.intern(TyKind::Unit);
        let first = self.types.intern(TyKind::Ref {
            mutability: Mutability::Shared,
            pointee: unit,
        });
        let mut all = Vec::with_capacity(self.types.lists[params].len() + 1);
        all.push(first);
        all.extend_from_slice(&self.types.lists[params]);
        Callee::Virtual {
            params: self.types.lists.intern(&all),
            ret,
            slot,
        }
    }

    /// Writes what the call that ends `block` of the body of `caller` runs.
    fn rewrite_callee(&mut self, caller: InstanceId, block: BlockId, written: Callee) {
        let mir = self.mirs.get_mut(&caller).expect("walked as it has a body");
        let Terminator::Call { callee, .. } = &mut mir.blocks[block].terminator else {
            unreachable!("found as a call");
        };
        *callee = written;
    }

    /// The body of the function `def`, called at `node` of `caller`, checked where it is not
    /// yet. One being checked waits on the comptime value being computed, which runs it: the
    /// value needs itself.
    fn body(&mut self, def: DefId, node: NodeId, caller: InstanceId) -> Result<(), Reported> {
        match self.bodies[def] {
            Lazy::Pending => {
                Checker::check_body(self, def);
                Ok(())
            }
            Lazy::Running => {
                let at = self.location(self.instances[caller].def, node);
                let comptime = *self
                    .comptime_chain
                    .last()
                    .expect("a body is run by a comptime value");
                self.errors
                    .push(SemaError::Comptime(ComptimeError::ComptimeCycle {
                        def: comptime,
                        at,
                    }));
                Err(Reported(()))
            }
            Lazy::Done(_) => Ok(()),
        }
    }
}
