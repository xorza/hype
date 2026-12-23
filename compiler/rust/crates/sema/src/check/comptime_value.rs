use alloc::string::{String, ToString};
use alloc::vec::Vec;

use collections::index;
use syntax::{IntType, Node, NodeId, NodeList, Safety};

use crate::check::statement::ArmValues;
use crate::check::{Checker, Expect};
use crate::hir::{Expr, ExprId};
use crate::machine::{ExternCall, Machine, Outcome, Returned};
use crate::mir::Mir;
use crate::program::Program;
use crate::program::comptime_value::{Comptime, ComptimeValue, Global};
use crate::program::def::{Def, DefId};
use crate::program::error::SemaError;
use crate::program::instance::Instance;
use crate::program::instances::RunBy;
use crate::program::package::Symbol;
use crate::program::reflected::Reflected;
use crate::program::reported::Reported;
use crate::program::signature::{Arity, Signature};
use crate::program::ty::{TyId, TyKind};
use crate::resolve::type_names::Head;
use crate::resolve::{Local, Resolver};
use crate::value::Value;
use crate::value::panic_kind::PanicKind;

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
        let (mir, ty) = {
            let mut checker = Checker::new(Resolver::new(program, module));
            for &(name, local) in scope {
                checker.names.declare_local(name, local);
            }
            let lowered = checker.comptime_body(def);
            checker.end_body();
            lowered?
        };
        let instance = program.instances.intern(Instance {
            def,
            args: Program::NO_ARGS,
        });
        program.keep_mir(instance, mir);
        program.reach_instances(Vec::from([(instance, 0)]), RunBy::Compiler)?;
        let mut machine = Machine::new(program.limits.fuel, Program::COMPTIME_CALLS_MAX);
        let error = match machine.call(program, instance) {
            Outcome::Returned => {
                let mut bytes = Vec::new();
                match machine.result(program, ty, &mut bytes) {
                    Ok(Returned::Value(value)) => {
                        let value = ComptimeValue::Value(program.values.intern(value));
                        return Ok(Comptime { ty, value });
                    }
                    Ok(Returned::Bytes) => {
                        let start = index::from_usize(program.global_bytes.len());
                        program.global_bytes.extend_from_slice(&bytes);
                        let end = index::from_usize(program.global_bytes.len());
                        let global = program.globals.push(Global {
                            def,
                            ty,
                            bytes: start..end,
                        });
                        let value = ComptimeValue::Global(global);
                        return Ok(Comptime { ty, value });
                    }
                    // Data that refers to other data waits for the linker's relocations of
                    // it.
                    Ok(Returned::Reference) => SemaError::Unsupported {
                        at: program.def_location(def),
                    },
                    Err(what) => SemaError::ComptimeUndefined {
                        def,
                        what,
                        inside: program.def_location(def),
                    },
                }
            }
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
                SemaError::ComptimePanicked {
                    def,
                    what: program.symbols.intern(&what),
                    panicked: at,
                }
            }
            Outcome::Undefined { what, at } => SemaError::ComptimeUndefined {
                def,
                what,
                inside: at,
            },
            Outcome::Extern(ExternCall::Function { callee }) => {
                SemaError::ComptimeExtern { def, callee }
            }
            Outcome::Extern(ExternCall::Syscall) => SemaError::ComptimeSyscall { def },
            Outcome::OutOfFuel => SemaError::ComptimeOutOfFuel {
                def,
                fuel: program.limits.fuel,
            },
            Outcome::TooDeep { at } => SemaError::ComptimeTooDeepCalls { def, at },
        };
        program.errors.push(error);
        Err(Reported(()))
    }

    /// The expression of the `comptime` binding or condition `def`, checked as a body that
    /// takes nothing and returns its value, as its `Mir`, with the value's type: a
    /// condition's is `bool`, a `comptime match`'s the `usize` that says which arm it picks, and
    /// a binding's what it states, or else its value's.
    fn comptime_body(&mut self, def: DefId) -> Result<(Mir, TyId), Reported> {
        let Def {
            node, visibility, ..
        } = self.names.program.defs[def];
        self.function = Some(def);
        self.names.enter_function(def);
        let error_count = self.names.program.errors.len();
        let (value, stated) = match self.names.node(node) {
            Node::ComptimeLet { ty, value, .. } => {
                (value, ty.map(|ty| self.names.ty(ty, visibility)))
            }
            Node::Comptime { inner } => match self.names.node(inner) {
                Node::If { condition, .. } => (condition, Some(self.bool)),
                Node::Match { .. } => (inner, Some(self.names.intern(TyKind::Int(IntType::Usize)))),
                node => unreachable!("{node:?} computes no comptime value"),
            },
            // The one after an `else` among a struct's members.
            Node::If { condition, .. } => (condition, Some(self.bool)),
            Node::Attribute { value } => (value, None),
            node => unreachable!("{node:?} computes no comptime value"),
        };
        self.ret = stated.unwrap_or(self.unit);
        let root = match self.names.node(node) {
            Node::Attribute { .. } => self.marker_value(value),
            Node::Comptime { inner }
                if let Node::Match { scrutinees, arms } = self.names.node(inner) =>
            {
                self.match_(scrutinees, arms, ArmValues::Places, inner, Expect::None)
            }
            _ => self.expr(value, stated.map_or(Expect::None, Expect::Type)),
        };
        self.settle_body();
        let ty = stated.unwrap_or(self.tys[root]);
        let program = &mut *self.names.program;
        let signature = Signature {
            params: program.ty_lists.intern(&[]),
            ret: ty,
            has_receiver: false,
            safety: Safety::Safe,
            arity: Arity::Fixed,
            effects: Program::NO_EFFECTS,
            from: Program::NO_POSITIONS,
            is_from_inner: false,
            result_from: program.result_sources.intern(&[]),
            given: Program::NO_POSITIONS,
        };
        let mir = self.lower_body(def, root, signature, 0, error_count);
        Ok((mir.ok_or(Reported(()))?, ty))
    }

    /// A name of the `comptime` binding `def`, written at `node`: the value it computed.
    pub(super) fn comptime_value(&mut self, def: DefId, node: NodeId) -> ExprId {
        let at = self.names.at(node);
        // Computed where it is declared, a body's, or else of a module, which sees no name a
        // body declares.
        match self.names.program.comptime(def, at, &[]) {
            Ok(Comptime {
                ty,
                value: ComptimeValue::Value(value),
            }) => self.push(Expr::Literal(value), ty, node),
            Ok(Comptime {
                ty,
                value: ComptimeValue::Global(global),
            }) => self.push(Expr::Global(global), ty, node),
            Err(Reported(())) => self.error_expr(node),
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
                self.names.error(SemaError::TypeNameInBody { at });
                if self.names.declarable(name).is_ok() {
                    let error = Local::Reflected(Reflected::Type(self.error));
                    self.names.declare_local(symbol, error);
                }
                return self.constant(Value::Unit, self.unit, node);
            }
        }
        let owner = self.function.expect("a body is being checked");
        let def = self.names.program.push_comptime(owner, symbol, node);
        let at = self.names.at_token(name);
        self.names.outer_scope(&mut self.scope);
        // What is wrong with it is reported, and the name stands for it all the same.
        let _value = self.names.program.comptime(def, at, &self.scope);
        if self.names.declarable(name).is_ok() {
            self.names.declare_local(symbol, Local::Comptime(def));
        }
        self.constant(Value::Unit, self.unit, node)
    }

    /// `comptime if condition { … } else { … }`, at `node`: the branch the condition picks
    /// as the program is compiled is the one checked, and the other is not. An `if` after the
    /// `else` is picked by the same way, and is declared as itself.
    pub(super) fn comptime_if(&mut self, inner: NodeId, node: NodeId, expect: Expect) -> ExprId {
        let Node::If {
            condition,
            then,
            otherwise,
        } = self.names.node(inner)
        else {
            unreachable!("a `comptime` in a body is before an `if` or a `for`");
        };
        let Ok(picked) = self.picks(condition, node) else {
            return self.error_expr(node);
        };
        match (picked, otherwise) {
            (true, Some(_)) => self.infer_expr(then, expect),
            (false, Some(otherwise)) => match self.names.node(otherwise) {
                Node::If { .. } => self.comptime_if(otherwise, otherwise, expect),
                _ => self.infer_expr(otherwise, expect),
            },
            // With no `else` there is no value where the condition does not hold, so the
            // branch's is dropped, as an `if`'s is.
            (true, None) => {
                let mark = self.stack.len();
                let then = self.expr(then, Expect::Discard);
                self.stack.push(then);
                let stmts = self.take_list(mark);
                self.push(Expr::Block { stmts, tail: None }, self.unit, node)
            }
            (false, None) => self.constant(Value::Unit, self.unit, node),
        }
    }

    /// `comptime match value { arms }`, at `node`: the arm the value picks as the program is
    /// compiled is the one whose value is checked, as if it stood in braces, and no other's is.
    pub(super) fn comptime_match(
        &mut self,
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
            ComptimeValue::Value(value) => match self.names.program.values[value] {
                Value::Int { bits, .. } => {
                    u32::try_from(bits).expect("an arm's place in a list of nodes")
                }
                value => unreachable!("an arm is picked by its place, not {value:?}"),
            },
            ComptimeValue::Global(_) => unreachable!("a `usize` is a value"),
        };
        let Node::Arm { value, .. } = self.names.node(self.names.nth(arms, nth)) else {
            unreachable!("a `comptime match` has arms alone");
        };
        let tail = self.expr(value, expect);
        let ty = self.ty(tail);
        let stmts = self.lists.push(&[]);
        let tail = Some(tail);
        self.push(Expr::Block { stmts, tail }, ty, value)
    }

    /// The braces that `branches`, an `if` whose condition is declared as `node`, picks as the
    /// program is compiled, or the `if` after its `else`: none where nothing holds and there is
    /// no `else`.
    pub(super) fn picked(
        &mut self,
        branches: NodeId,
        node: NodeId,
    ) -> Result<Option<NodeId>, Reported> {
        let Node::If {
            condition,
            then,
            otherwise,
        } = self.names.node(branches)
        else {
            unreachable!("a `comptime` here is before an `if`");
        };
        Ok(if self.picks(condition, node)? {
            Some(then)
        } else {
            otherwise
        })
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
        let owner = self.function.expect("a body is being checked");
        let def = self.names.program.push_comptime(owner, keyword, node);
        self.names.outer_scope(&mut self.scope);
        def
    }
}
