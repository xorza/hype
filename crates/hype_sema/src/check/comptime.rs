use alloc::string::{String, ToString};
use alloc::vec::Vec;

use hype_collections::index;
use hype_syntax::{Node, NodeId, Safety, Visibility};

use crate::check::{Checker, Expect};
use crate::hir::{Expr, ExprId};
use crate::machine::{ExternCall, Machine, Outcome, Returned};
use crate::mir::Mir;
use crate::program::Program;
use crate::program::comptime::{Comptime, ComptimeValue, Global};
use crate::program::def::{Def, DefId, DefKind};
use crate::program::error::SemaError;
use crate::program::instance::Instance;
use crate::program::package::Symbol;
use crate::program::reflected::Reflected;
use crate::program::reported::Reported;
use crate::program::signature::{Arity, Signature};
use crate::program::ty::TyId;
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
        program.reach_instances(Vec::from([(instance, 0)]))?;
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
                        String::from(message.map_or(&*written, |(_, message)| message))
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
    /// condition's is `bool`, and a binding's what it states, or else its value's.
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
            Node::Comptime { inner } => {
                let Node::If { condition, .. } = self.names.node(inner) else {
                    unreachable!("a condition is an `if`'s");
                };
                (condition, Some(self.bool))
            }
            node => unreachable!("{node:?} computes no comptime value"),
        };
        self.ret = stated.unwrap_or(self.unit);
        let root = self.expr(value, stated.map_or(Expect::None, Expect::Type));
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
            result_from: program.result_sources.intern(&[]),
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
                Some(Ok(Reflected::Text(_) | Reflected::Bool(_))) | None => {}
                Some(reflected) => {
                    if let (Ok(()), Ok(reflected)) = (self.names.declarable(name), reflected) {
                        self.names
                            .declare_local(symbol, Local::Reflected(reflected));
                    }
                    return self.constant(Value::Unit, self.unit, node);
                }
            }
        }
        let def = self.inner_comptime(symbol, node);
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
    /// as the program is compiled is the one checked, and the other is not.
    pub(super) fn comptime_if(&mut self, inner: NodeId, node: NodeId, expect: Expect) -> ExprId {
        let Node::If {
            condition,
            then,
            otherwise,
        } = self.names.node(inner)
        else {
            unreachable!("a `comptime` in a body is before an `if` or a `for`");
        };
        if let Node::LetCondition { .. } = self.names.node(condition) {
            return self.unsupported(condition);
        }
        let keyword = self.names.symbol(self.names.first_token(node));
        let def = self.inner_comptime(keyword, node);
        let at = self.names.at(condition);
        self.names.outer_scope(&mut self.scope);
        let picked = match self.names.program.comptime(def, at, &self.scope) {
            Ok(Comptime {
                value: ComptimeValue::Value(value),
                ..
            }) => match self.names.program.values[value] {
                Value::Bool(holds) => holds,
                value => unreachable!("a condition is a `bool`, not {value:?}"),
            },
            Ok(Comptime {
                value: ComptimeValue::Global(_),
                ..
            }) => unreachable!("a `bool` is a value"),
            Err(Reported(())) => return self.error_expr(node),
        };
        match (picked, otherwise) {
            (true, Some(_)) => self.infer_expr(then, expect),
            (false, Some(otherwise)) => self.infer_expr(otherwise, expect),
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

    /// Declares a `comptime` binding of the body being checked, or a `comptime if`'s
    /// condition, at `node`, under `name`: in the scope of the body's function. It names a
    /// generic parameter in the body of one instance alone, where each stands for its argument,
    /// so it has none.
    fn inner_comptime(&mut self, name: Symbol, node: NodeId) -> DefId {
        let owner = self.function.expect("a body is being checked");
        let program = &mut *self.names.program;
        let Def { module, parent, .. } = program.defs[owner];
        let def = program.push_def(Def {
            kind: DefKind::Comptime,
            name,
            module,
            node,
            visibility: Visibility::Private,
            parent,
        });
        let row = program.generics.push(0..0);
        debug_assert_eq!(row, def);
        let row = program.bounds.push(0..0);
        debug_assert_eq!(row, def);
        if let Some(&instance) = program.specialized.get(&owner) {
            program.specialized.insert(def, instance);
        }
        def
    }
}
