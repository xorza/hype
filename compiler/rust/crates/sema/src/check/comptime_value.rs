use alloc::string::{String, ToString};
use alloc::vec::Vec;

use collections::index;
use syntax::{BinaryOp, IntType, Node, NodeId, NodeList, TestKind, UnaryOp};

use crate::check::flow::LoopFrame;
use crate::check::statement::ArmValues;
use crate::check::{Checker, Expect, Marks};
use crate::hir::{Expr, ExprId};
use crate::machine::{BlockData, ExternCall, Machine, Outcome, Returned, Unkept};
use crate::mir::Mir;
use crate::program::Program;
use crate::program::audience::Audience;
use crate::program::comptime_value::{Comptime, ComptimeValue};
use crate::program::condition::ConditionId;
use crate::program::def::{Def, DefId, Parent};
use crate::program::error::SemaError;
use crate::program::error::comptime_error::ComptimeError;
use crate::program::error::resolve_error::ResolveError;
use crate::program::instance::{Instance, InstanceId};
use crate::program::instances::RunBy;
use crate::program::lang::LangItem;
use crate::program::lazy::Lazy;
use crate::program::options::SetOption;
use crate::program::package::Symbol;
use crate::program::reflected::Reflected;
use crate::program::reported::Reported;
use crate::program::signature::Signature;
use crate::program::ty::{ArgsId, TyId, TyKind};
use crate::resolve::type_names::Head;
use crate::resolve::{Local, Resolver};
use crate::value::Value;
use crate::value::panic_kind::PanicKind;

/// The braces of a `comptime if` among the items of a list, or the `if` after its `else`.
#[derive(Debug, Clone, Copy)]
pub(super) struct Picked {
    /// Whose items are the list's, and what is known in them.
    pub(super) taken: Option<(NodeId, ConditionId)>,
    /// Whose items are checked, and are none of the list.
    pub(super) left: Option<(NodeId, ConditionId)>,
}

/// What stands where a value computed is named.
const fn expr_of(value: ComptimeValue) -> Expr {
    match value {
        ComptimeValue::Value(value) => Expr::Literal(value),
        ComptimeValue::Global(global) => Expr::Global(global),
    }
}

impl Checker<'_> {
    /// Computes what the `comptime` binding or condition `def` holds: its expression checked
    /// as a body of its own, where the names of `scope` are declared, then run, with every
    /// function it reaches checked first.
    pub(crate) fn evaluate(
        program: &mut Program,
        def: DefId,
        scope: &[(Symbol, Local)],
    ) -> Result<Comptime, Reported> {
        let module = program.defs[def].module;
        let (mir, Signature { ret: ty, .. }) = {
            let mut checker = Checker::new(Resolver::new(program, module));
            for &(name, local) in scope {
                checker.names.declare_local(name, local);
            }
            let lowered = checker.comptime_body(def);
            let closures = checker.end_body().closure_defs;
            let done = lowered.as_ref().map(|_| ()).map_err(|&reported| reported);
            for closure in closures {
                checker.names.program.bodies[closure] = Lazy::Done(done);
            }
            lowered?
        };
        let instance = program.instances.intern(Instance {
            def,
            args: Program::NO_ARGS,
        });
        program.keep_mir(instance, mir);
        Self::compute(program, instance, ty)
    }

    /// Runs `instance`, the body of a `comptime` value of the type `ty`, with every function it
    /// reaches checked first: what it computes.
    pub(crate) fn compute(
        program: &mut Program,
        instance: InstanceId,
        ty: TyId,
    ) -> Result<Comptime, Reported> {
        let Instance { def, .. } = program.instances[instance];
        program.reach_instances(Vec::from([(instance, 0)]), RunBy::Compiler)?;
        let mut machine = Machine::new(program.limits.fuel, Program::COMPTIME_CALLS_MAX);
        let error = match machine.call(program, instance) {
            Outcome::Returned => match machine.result(program, ty) {
                Ok(Returned::Value(value)) => {
                    let value = ComptimeValue::Value(program.types.values.intern(value));
                    return Ok(Comptime { ty, value });
                }
                Ok(Returned::Constant { value, blocks }) => {
                    let kept = if blocks.is_empty() {
                        None
                    } else {
                        program.moved_behind(ty)
                    };
                    if let Some(kept) = kept {
                        SemaError::Comptime(ComptimeError::ComptimeMoved { def, ty: kept })
                    } else {
                        for BlockData { align, data } in &blocks {
                            program.push_block(*align, data);
                        }
                        let global = program.push_global(Some(def), ty, &value);
                        let value = ComptimeValue::Global(global);
                        return Ok(Comptime { ty, value });
                    }
                }
                Err(Unkept::Reference) => {
                    SemaError::Comptime(ComptimeError::ComptimeRefers { def })
                }
                Err(Unkept::Held) => SemaError::Comptime(ComptimeError::ComptimeHeld { def }),
                Err(Unkept::Undefined(what)) => {
                    SemaError::Comptime(ComptimeError::ComptimeUndefined {
                        def,
                        what,
                        inside: program.def_location(def),
                    })
                }
            },
            Outcome::Panicked { kind, at } => {
                let written = String::from_utf8_lossy(machine.panic_text());
                let place = program.run_place(at).panicked();
                let what = match kind {
                    // After the place it starts with. A panic that wrote the start of its
                    // message before this one, which showing a value of it met, wrote more.
                    PanicKind::Message => {
                        let message = written.rsplit_once(&*place);
                        let message = message.map_or(&*written, |(_, message)| message);
                        // An error's message is one line.
                        let lines: Vec<_> = message.lines().map(str::trim).collect();
                        lines.join(", ")
                    }
                    _ => kind.to_string(),
                };
                SemaError::Comptime(ComptimeError::ComptimePanicked {
                    def,
                    what: program.symbols.intern(&what),
                    panicked: at,
                })
            }
            Outcome::Undefined { what, at } => {
                SemaError::Comptime(ComptimeError::ComptimeUndefined {
                    def,
                    what,
                    inside: at,
                })
            }
            Outcome::Extern(ExternCall::Function { callee }) => {
                SemaError::Comptime(ComptimeError::ComptimeExtern { def, callee })
            }
            Outcome::Extern(ExternCall::Syscall) => {
                SemaError::Comptime(ComptimeError::ComptimeSyscall { def })
            }
            Outcome::OutOfFuel => SemaError::Comptime(ComptimeError::ComptimeOutOfFuel {
                def,
                fuel: program.limits.fuel,
            }),
            Outcome::TooDeep { at } => {
                SemaError::Comptime(ComptimeError::ComptimeTooDeepCalls { def, at })
            }
        };
        program.errors.push(error);
        Err(Reported(()))
    }

    /// The expression of the `comptime` binding, condition or default `def`, checked as a body that
    /// returns its value and takes nothing, or the heap where a function gives it, as its `Mir`,
    /// with the value's type as what it returns: a condition's is `bool`, a `comptime match`'s the
    /// `usize` that says which arm it picks, and a binding's what it states, or else its value's.
    fn comptime_body(&mut self, def: DefId) -> Result<(Mir, Signature), Reported> {
        let Def { node, parent, .. } = self.names.program.defs[def];
        // A constant's that states it is read before its body is checked.
        let known = match self.names.program.signatures[def] {
            Lazy::Done(signature) => Some(signature?.ret),
            Lazy::Running | Lazy::Pending => None,
        };
        self.body.function = Some(def);
        self.names.enter_function(def);
        if let Some(Err(reported)) = self.names.self_of {
            return Err(reported);
        }
        let audience = self.names.program.audience_of_member(def);
        let error_count = self.names.program.errors.len();
        let dyn_count = self.names.program.dyns_written.len();
        let mut params = Vec::new();
        let (value, stated) = match self.names.node(node) {
            Node::ComptimeLet { ty, value, .. }
                if let Node::ComptimeFn { signature, body } = self.names.node(value) =>
            {
                let (heap, ret) = self.comptime_fn(ty, signature, known, audience)?;
                params.push(heap);
                (body, Some(ret))
            }
            Node::ComptimeLet { ty, value, .. } => {
                (value, known.or_else(|| Some(self.names.ty(ty?, audience))))
            }
            Node::Comptime { inner } => match self.names.node(inner) {
                Node::If { condition, .. } => (condition, Some(self.bool)),
                Node::Match { .. } => (inner, Some(self.names.intern(TyKind::Int(IntType::Usize)))),
                node => unreachable!("{node:?} computes no comptime value"),
            },
            // The one after an `else` among a struct's members.
            Node::If { condition, .. } => (condition, Some(self.bool)),
            Node::When { condition } => (condition, Some(self.bool)),
            Node::FieldDecl {
                default: Some(value),
                ..
            } if let Parent::Struct(owner) = parent => {
                let ty = known.map_or_else(|| self.names.defaulted_ty(owner, def), Ok)?;
                (value, Some(ty))
            }
            Node::Attribute { value } | Node::Labeled { value, .. } => (value, None),
            node => unreachable!("{node:?} computes no comptime value"),
        };
        if let Node::Comptime { .. } | Node::If { .. } | Node::When { .. } = self.names.node(node) {
            self.walk.condition = Some(value);
        }
        // One with a parameter is a function's.
        self.flow.ret = stated.filter(|_| !params.is_empty());
        let root = match self.names.node(node) {
            Node::Attribute { .. } => self.marker_value(value),
            Node::Comptime { inner }
                if let Node::Match { scrutinees, arms } = self.names.node(inner) =>
            {
                self.match_(scrutinees, arms, ArmValues::Places, inner, Expect::None)
            }
            _ => {
                let expect = match stated {
                    None => Expect::None,
                    Some(ty) if params.is_empty() => Expect::Type(ty),
                    Some(ty) if ty == self.unit => Expect::Discard,
                    Some(ty) => Expect::Returned(ty),
                };
                self.expr(value, expect)
            }
        };
        let root = match self.names.program.options.set.get(&def) {
            Some(&set) => self.set_value(set, root, value),
            None => root,
        };
        self.settle_body();
        let ty = stated.unwrap_or(self.body.tys[root]);
        let program = &mut *self.names.program;
        let signature = Signature {
            params: program.types.lists.intern(&params),
            ..program.signature_of_constant(ty)
        };
        if !program.generics[def].is_empty() {
            program.signatures[def] = Lazy::Done(Ok(signature));
        }
        let param_count = index::from_usize(params.len());
        let mir = self.lower_body(def, root, signature, param_count, error_count, dyn_count);
        Ok((mir.ok_or(Reported(()))?, signature))
    }

    /// Checks the body of the constant `def` of an `impl` block with parameters, whose `Mir` is
    /// computed for each instance: its type is its value's where it states none.
    pub(super) fn constant_body(&mut self, def: DefId) {
        // The body of one that asks what its parameters are is each instance's own.
        let done = if !self.names.program.reflects(def) {
            self.comptime_body(def)
                .map(|(mir, _)| self.keep_mir(def, mir))
        } else if self.names.program.signatures[def] == Lazy::Pending {
            let at = self.names.program.def_location(def);
            let error = ComptimeError::ConstantUnstated { at };
            Err(self.names.error(SemaError::Comptime(error)))
        } else {
            Ok(())
        };
        let signature = &mut self.names.program.signatures[def];
        if let (Err(reported), Lazy::Pending) = (done, *signature) {
            *signature = Lazy::Done(Err(reported));
        }
    }

    /// Declares the heap that the function of a `comptime` value is given, by its type, which
    /// stands at `signature`: the heap's type and that of what it returns. `stated` is the type
    /// the binding states, which the function does in its place, and `known` what it returns, where
    /// that is read.
    fn comptime_fn(
        &mut self,
        stated: Option<NodeId>,
        signature: NodeId,
        known: Option<TyId>,
        audience: Audience,
    ) -> Result<(TyId, TyId), Reported> {
        let Node::FnType {
            params,
            ret,
            from,
            uses,
            marks,
            ..
        } = self.names.node(signature)
        else {
            unreachable!("a function's type is before its body");
        };
        let more = [
            (params.len() > 1).then(|| self.names.nth(params, 1)),
            [from, uses, marks]
                .into_iter()
                .find(|list| !list.is_empty())
                .map(|list| self.names.nth(list, 0)),
            stated,
            params.is_empty().then_some(signature),
        ];
        if let Some(more) = more.into_iter().flatten().next() {
            let at = self.names.at(more);
            return Err(self
                .names
                .error(SemaError::Comptime(ComptimeError::ComptimeFnShape { at })));
        }
        let param = self.names.nth(params, 0);
        let at = self.names.at(param);
        let Node::Param {
            mutability,
            name,
            ty,
        } = self.names.node(param)
        else {
            return Err(self
                .names
                .error(SemaError::Comptime(ComptimeError::ComptimeFnShape { at })));
        };
        let heap = self.names.ty(ty, audience);
        let is_heap = match self.kind(heap) {
            TyKind::Error => {
                self.names.program.assert_reported();
                return Err(Reported(()));
            }
            TyKind::Adt { def, .. } => self.names.program.lang.get(LangItem::Heap) == Some(def),
            _ => false,
        };
        if !is_heap {
            return Err(self
                .names
                .error(SemaError::Comptime(ComptimeError::ComptimeFnShape { at })));
        }
        self.declare(name, heap, mutability);
        let ret =
            known.unwrap_or_else(|| ret.map_or(self.unit, |ret| self.names.ty(ret, audience)));
        Ok((heap, ret))
    }

    /// The value an option is set to, in the place of its default, `default`, whose type it has. It is
    /// taken to stand at `node`, the default's.
    fn set_value(&mut self, set: SetOption, default: ExprId, node: NodeId) -> ExprId {
        const ALL: Marks = Marks {
            literals: 0,
            negations: 0,
        };
        self.settle(ALL);
        let ty = self.ty(default);
        let own = self.names.file;
        self.names.file = set.file;
        let Node::Labeled { value, .. } = self.names.node(set.field) else {
            unreachable!("an option is set by a field");
        };
        let root = self.expr(value, Expect::Type(ty));
        self.settle(ALL);
        self.names.file = own;
        match self.body.exprs[root] {
            Expr::Literal(value) => {
                let value = self.names.program.types.values[value];
                self.constant(value, ty, node)
            }
            // What is wrong with it is reported.
            _ => self.error_expr(node),
        }
    }

    /// Whether the name at `node` is the `test` or the `bench` of the condition being computed:
    /// the whole of it, or one side of an operator that a condition is told through.
    pub(super) fn is_test_word(&self, node: NodeId) -> bool {
        let is_told = |at| self.is_told_through(at, node);
        TestKind::of_word(self.names.token_text(self.names.first_token(node))).is_some()
            && self.walk.condition.is_some_and(is_told)
    }

    fn is_told_through(&self, at: NodeId, node: NodeId) -> bool {
        match self.names.node(at) {
            _ if at == node => true,
            Node::Paren { inner: operand }
            | Node::Unary {
                op: UnaryOp::Not,
                operand,
            } => self.is_told_through(operand, node),
            Node::Binary {
                op: BinaryOp::And | BinaryOp::Or,
                lhs,
                rhs,
            } => self.is_told_through(lhs, node) || self.is_told_through(rhs, node),
            _ => false,
        }
    }

    /// A name of the `comptime` binding `def`, written at `node`: the value it computed.
    pub(super) fn comptime_value(&mut self, def: DefId, node: NodeId) -> ExprId {
        let at = self.names.at(node);
        // Computed where it is declared, a body's, or else of a module, which sees no name a
        // body declares.
        match self.names.program.comptime(def, at, &[]) {
            Ok(Comptime { ty, value }) => self.push(expr_of(value), ty, node),
            Err(Reported(())) => self.error_expr(node),
        }
    }

    /// The constant `def` of an `impl` block, named at `node`, or the default of a field that the value
    /// at `node` leaves out, with the arguments `generics` of the block's or the struct's parameters.
    pub(super) fn named_constant(&mut self, def: DefId, generics: ArgsId, node: NodeId) -> ExprId {
        if self.names.is_wrong_type_name(def) {
            return self.error_expr(node);
        }
        if self.names.program.generics[def].is_empty() {
            return self.comptime_value(def, node);
        }
        let at = self.names.at(node);
        match self.names.program.constant_ty(def, at) {
            Ok(ty) => {
                let ty = self.names.program.subst(ty, generics);
                self.push(Expr::Constant { def, generics }, ty, node)
            }
            Err(Reported(())) => self.error_expr(node),
        }
    }

    /// Computes the constant `def` that the expression `expr` names with the arguments `generics`,
    /// known by now, where they hold no parameter of the body.
    pub(super) fn settle_constant(&mut self, expr: ExprId, def: DefId, generics: ArgsId) {
        if !self.names.program.types.are_concrete(generics) {
            return;
        }
        let at = self.names.at(self.node(expr));
        let instance = self.names.program.instances.intern(Instance {
            def,
            args: generics,
        });
        if let Ok(Comptime { value, .. }) = self.names.program.constant(instance, at) {
            self.body.exprs[expr] = expr_of(value);
        } else {
            self.body.exprs[expr] = Expr::Error;
            self.body.tys[expr] = self.error;
        }
    }

    /// `comptime NAME = value` in a body, at `node`: computed where it stands, whether or not
    /// it is named, and visible from the next statement on, as a binding is.
    pub(super) fn comptime_let(&mut self, node: NodeId) -> ExprId {
        let Node::ComptimeLet {
            name, ty, value, ..
        } = self.names.node(node)
        else {
            unreachable!("a `comptime` binding's node");
        };
        let symbol = self.names.symbol(name);
        // A type, or a field of one, is no value: the name stands for it.
        if ty.is_none() {
            match self.names.reflected(value) {
                Some(Ok(Reflected::Text(_) | Reflected::Bool(_) | Reflected::Index(_))) | None => {}
                Some(reflected) => {
                    if let (Ok(()), Ok(reflected)) = (self.names.declarable(name), reflected) {
                        self.names
                            .declare_local(symbol, Local::Reflected(reflected));
                    }
                    return self.constant(Value::Unit, self.unit, node);
                }
            }
            if self.names.head(value) == Head::Type {
                let at = self.names.at(value);
                self.names
                    .error(SemaError::Resolve(ResolveError::TypeNamePlace { at }));
                if self.names.declarable(name).is_ok() {
                    let error = Local::Reflected(Reflected::Type(self.error));
                    self.names.declare_local(symbol, error);
                }
                return self.constant(Value::Unit, self.unit, node);
            }
        }
        let owner = self.body.function.expect("a body is being checked");
        let def = self
            .names
            .program
            .push_comptime(owner, symbol, node, self.names.known);
        let at = self.names.at_token(name);
        self.names.outer_scope(&mut self.scope);
        // What is wrong with it is reported, and the name stands for it all the same.
        let _value = self.names.program.comptime(def, at, &self.scope);
        if self.names.declarable(name).is_ok() {
            self.names.declare_local(symbol, Local::Comptime(def));
        }
        self.constant(Value::Unit, self.unit, node)
    }

    /// `comptime if condition { … } else { … }`, at `node`. An `if` after the `else` is chosen by
    /// the same way, and is declared as itself.
    pub(super) fn comptime_if(&mut self, inner: NodeId, node: NodeId, expect: Expect) -> ExprId {
        let mut branches = Vec::new();
        let mut chosen = None;
        let around = self.names.known;
        let (mut at, mut declared) = (inner, node);
        let has_else = loop {
            let Node::If {
                condition,
                then,
                otherwise,
            } = self.names.node(at)
            else {
                branches.push((at, self.names.known));
                break true;
            };
            let Ok(holds) = self.picks(condition, declared) else {
                self.names.known = around;
                return self.error_expr(node);
            };
            if holds {
                chosen.get_or_insert(branches.len());
            }
            branches.push((then, self.names.known_where(condition, true)));
            self.names.known = self.names.known_where(condition, false);
            match otherwise {
                Some(_) if holds && self.is_chosen_alone() => break true,
                Some(otherwise) => (at, declared) = (otherwise, otherwise),
                None => break false,
            }
        };
        self.names.known = around;
        self.chosen(&branches, chosen, has_else, node, expect)
    }

    /// `comptime match value { arms }`, at `node`: each arm's value is as if it stood in braces.
    pub(super) fn comptime_match(
        &mut self,
        scrutinees: NodeList,
        arms: NodeList,
        node: NodeId,
        expect: Expect,
    ) -> ExprId {
        let def = self.picking(node);
        let at = self.names.at(node);
        let Ok(picked) = self.names.program.comptime(def, at, &self.scope) else {
            return self.error_expr(node);
        };
        let nth = match picked.value {
            ComptimeValue::Value(value) => match self.names.program.types.values[value] {
                Value::Int { bits, .. } => {
                    usize::try_from(bits).expect("an arm's place in a list of nodes")
                }
                value => unreachable!("an arm is picked by its place, not {value:?}"),
            },
            ComptimeValue::Global(_) => unreachable!("a `usize` is a value"),
        };
        let known = self.names.known_in_arms(scrutinees, arms);
        let values: Vec<_> = (0..arms.len())
            .zip(known)
            .map(
                |(nth, known)| match self.names.node(self.names.nth(arms, nth)) {
                    Node::Arm { value, .. } => (value, known),
                    _ => unreachable!("a `comptime match` has arms alone"),
                },
            )
            .collect();
        self.chosen(&values, Some(nth), true, node, expect)
    }

    /// The value of `branches`, of which the one at `chosen` is compiled, or none. All are
    /// checked, but for a body that asks what a type is, where one may hold for that type alone.
    /// What the branches give is of one type, as what an `if` gives. Each comes with what is known
    /// in it.
    fn chosen(
        &mut self,
        branches: &[(NodeId, ConditionId)],
        chosen: Option<usize>,
        has_else: bool,
        node: NodeId,
        expect: Expect,
    ) -> ExprId {
        let chosen = chosen.or_else(|| has_else.then(|| branches.len() - 1));
        let is_alone = self.is_chosen_alone();
        let (mut expect, mut ty) = (if has_else { expect } else { Expect::Discard }, None);
        let mark = self.walk.stack.len();
        let around = self.names.known;
        for (nth, &(branch, known)) in branches.iter().enumerate() {
            if is_alone && chosen != Some(nth) {
                continue;
            }
            self.names.known = known;
            let value = self.expr(branch, expect);
            self.names.known = around;
            let value_ty = self.ty(value);
            if has_else && !matches!(self.kind(value_ty), TyKind::Never | TyKind::Error) {
                ty.get_or_insert(value_ty);
                if expect == Expect::None {
                    expect = Expect::Type(value_ty);
                }
            }
            // With no `else` there is no value where no condition holds, so a branch's is
            // dropped, as an `if`'s is.
            let value = if has_else {
                value
            } else {
                let stmts = self.body.lists.push(&[value]);
                self.push(Expr::Block { stmts, tail: None }, self.unit, branch)
            };
            self.walk.stack.push(value);
        }
        if !has_else && (chosen.is_none() || !is_alone) {
            let nothing = self.constant(Value::Unit, self.unit, node);
            self.walk.stack.push(nothing);
        }
        let nth = if is_alone {
            0
        } else {
            chosen.unwrap_or(branches.len())
        };
        let nth = index::from_usize(nth);
        let branches = self.take_list(mark);
        let ty = match ty {
            Some(ty) => self.resolved(ty),
            None if has_else => self.never,
            None => self.unit,
        };
        self.push(Expr::Chosen { branches, nth }, ty, node)
    }

    /// Whether the body asks what a type is: it is checked for each instance of a function that
    /// reflects, and for each turn of a `comptime for`.
    fn is_chosen_alone(&self) -> bool {
        let owner = self.body.function.expect("a body is being checked");
        self.flow.loops.contains(&LoopFrame::Unrolled)
            || self.names.program.specialized.contains_key(&owner)
    }

    /// The braces that `branches`, an `if` whose condition is declared as `node`, picks as the
    /// program is compiled, or the `if` after its `else`: none where nothing holds and there is
    /// no `else`.
    pub(super) fn picked(&mut self, branches: NodeId, node: NodeId) -> Result<Picked, Reported> {
        let Node::If {
            condition,
            then,
            otherwise,
        } = self.names.node(branches)
        else {
            unreachable!("a `comptime` here is before an `if`");
        };
        let is_picked = self.picks(condition, node)?;
        let then = Some((then, self.names.known_where(condition, true)));
        let known = self.names.known_where(condition, false);
        let otherwise = otherwise.map(|node| (node, known));
        let (taken, left) = if is_picked {
            (then, otherwise)
        } else {
            (otherwise, then)
        };
        let left = left.filter(|_| !self.is_chosen_alone());
        Ok(Picked { taken, left })
    }

    /// Whether `condition`, of a `comptime if` that starts at `node`, holds as the program is
    /// compiled.
    fn picks(&mut self, condition: NodeId, node: NodeId) -> Result<bool, Reported> {
        let def = self.picking(node);
        self.names.holds(def, condition, &self.scope)
    }

    /// Declares what picks the code of the `comptime if` or `comptime match` that starts at
    /// `node`, to be computed where the names of the scope are declared.
    fn picking(&mut self, node: NodeId) -> DefId {
        let keyword = self.names.symbol(self.names.first_token(node));
        let owner = self.body.function.expect("a body is being checked");
        let def = self
            .names
            .program
            .push_comptime(owner, keyword, node, self.names.known);
        self.names.outer_scope(&mut self.scope);
        def
    }
}
