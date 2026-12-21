use alloc::string::String;
use core::fmt::{self, Write};

use hype_collections::{Id, IdList, ListPool, SideTable, Table};
use hype_syntax::{Mutability, NodeId};

use crate::program::Program;
use crate::program::def::DefId;
use crate::program::package::Symbol;
use crate::program::ty::{TyId, TyKind};
use crate::value::ValueId;
use crate::value::bin_op::BinOp;
use crate::value::un_op::UnOp;

pub(crate) type ExprId = Id<Expr>;
pub(crate) type BindingId = Id<Binding>;

/// One function's body, with the type of everything in it. It lives from the check of the
/// body to its lowering.
#[derive(Debug)]
pub(crate) struct Hir {
    pub(crate) exprs: Table<Expr>,
    pub(crate) tys: SideTable<Expr, TyId>,
    /// Where each expression is written, in the tree of the function's file.
    pub(crate) nodes: SideTable<Expr, NodeId>,
    pub(crate) lists: ListPool<Expr>,
    /// The parameters first, in their order.
    pub(crate) bindings: Table<Binding>,
    pub(crate) param_count: u32,
    /// The body's block.
    pub(crate) root: ExprId,
}

/// How a reference lends its place.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Borrow {
    /// `&`: the place is read, and not changed, while the reference is used.
    Shared,
    /// `&mut`: nothing but the reference reaches the place while it is used.
    Mutable,
    /// A `&mut` lent to a call, a method's `self` or a `&mut` passed on, in two phases: as a
    /// `&` until the call, so its other arguments still read the place, and as a `&mut` from
    /// the call on, as rustc lends one
    /// ([two-phase borrows](https://rustc-dev-guide.rust-lang.org/borrow-check/two-phase-borrows.html)).
    TwoPhase,
}

impl From<Mutability> for Borrow {
    fn from(mutability: Mutability) -> Self {
        match mutability {
            Mutability::Shared => Self::Shared,
            Mutability::Mutable => Self::Mutable,
        }
    }
}

/// A name a body declares: a parameter, a `let` or a `mut`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Binding {
    pub(crate) name: Symbol,
    pub(crate) ty: TyId,
    pub(crate) mutability: Mutability,
}

/// A binding as a dump names it: `n`, then `n#1` and `n#2` for the bindings after it that
/// take the name, as rustc's hygiene dump tells one `x` from another by a number after `#`.
struct BindingName<'a> {
    name: &'a str,
    /// How many bindings declared before it in the body have its name.
    earlier_count: usize,
}

impl fmt::Display for BindingName<'_> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.name)?;
        if self.earlier_count > 0 {
            write!(f, "#{}", self.earlier_count)?;
        }
        Ok(())
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Expr {
    Literal(ValueId),
    /// A binding read, or written where it is assigned.
    Binding(BindingId),
    /// `let` and `mut`: the binding starts with the value.
    Let {
        binding: BindingId,
        value: ExprId,
    },
    Call {
        callee: DefId,
        args: IdList<Self>,
    },
    /// A struct value. `inits` are `Init`s in the order written, one a field.
    Struct {
        inits: IdList<Self>,
    },
    /// `field` is the field's position in its struct.
    Init {
        field: u32,
        value: ExprId,
    },
    Field {
        base: ExprId,
        field: u32,
    },
    Unary {
        op: UnOp,
        operand: ExprId,
    },
    Binary {
        op: BinOp,
        lhs: ExprId,
        rhs: ExprId,
    },
    /// `&&` and `||`: `rhs` is evaluated only where `lhs` does not decide.
    Logic {
        op: LogicOp,
        lhs: ExprId,
        rhs: ExprId,
    },
    /// `place = value`, or `place op= value` with an operator.
    Assign {
        op: Option<BinOp>,
        place: ExprId,
        value: ExprId,
    },
    /// `&place` or `&mut place`, written or what a method call lends its receiver as.
    Ref {
        borrow: Borrow,
        place: ExprId,
    },
    /// `*reference`, written or what a field or a method reached through a reference goes
    /// through.
    Deref(ExprId),
    /// A value given away out of the place it is in, which holds none after it: `place.move()`,
    /// or a place that is returned, dropped or taken by a method as its `self`.
    Move(ExprId),
    /// `value.drop()`
    Drop(ExprId),
    Block {
        stmts: IdList<Self>,
        tail: Option<ExprId>,
    },
    If {
        cond: ExprId,
        then: ExprId,
        otherwise: Option<ExprId>,
    },
    While {
        cond: ExprId,
        body: ExprId,
    },
    Loop {
        body: ExprId,
    },
    Break,
    Continue,
    Return(Option<ExprId>),
    /// Where an error is already reported.
    Error,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum LogicOp {
    And,
    Or,
}

impl Hir {
    /// Whether nothing in the body stands where an error is reported, so every expression
    /// and binding has its type. `ret` is what the function returns.
    pub(crate) fn is_whole(&self, program: &Program, ret: TyId) -> bool {
        let is_known = |&ty: &TyId| program.types[ty] != TyKind::Error;
        is_known(&ret)
            && self.tys.iter().all(is_known)
            && self.bindings.iter().all(|binding| is_known(&binding.ty))
            && self.exprs.iter().all(|&expr| expr != Expr::Error)
    }

    /// Appends the body of the function `def` as text: its path, parameters and result, then
    /// a line an expression with its type, what it holds indented under it.
    pub(crate) fn dump(&self, program: &Program, def: DefId, ret: TyId, out: &mut String) {
        let written = "a `String` takes every write";
        write!(out, "{}(", program.def_path(def)).expect(written);
        for (nth, binding) in (0..self.param_count).zip(&self.bindings) {
            if nth > 0 {
                out.push_str(", ");
            }
            if binding.mutability == Mutability::Mutable {
                out.push_str("mut ");
            }
            let name = &program.symbols[binding.name];
            write!(out, "{name}: {}", program.ty_name(binding.ty)).expect(written);
        }
        writeln!(out, ") -> {}", program.ty_name(ret)).expect(written);
        self.dump_expr(program, self.root, "", 1, out);
    }

    fn binding_name<'a>(&self, program: &'a Program, id: BindingId) -> BindingName<'a> {
        let name = self.bindings[id].name;
        let earlier = self.bindings.ids().take_while(|&earlier| earlier != id);
        BindingName {
            name: &program.symbols[name],
            earlier_count: earlier
                .filter(|&earlier| self.bindings[earlier].name == name)
                .count(),
        }
    }

    /// `label` says what the expression is to the one it is under, where its place does not.
    fn dump_expr(
        &self,
        program: &Program,
        expr: ExprId,
        label: &str,
        depth: usize,
        out: &mut String,
    ) {
        let written = "a `String` takes every write";
        write!(out, "{:width$}{label}", "", width = depth * 2).expect(written);
        let binding = |binding: BindingId| self.binding_name(program, binding);
        // What the expression holds, in the order it is evaluated.
        let mut children: [(&str, Option<ExprId>); 3] = [("", None); 3];
        let mut list = IdList::default();
        match self.exprs[expr] {
            Expr::Literal(value) => write!(out, "Literal {}", program.value_text(value)),
            Expr::Binding(id) => write!(out, "Binding {}", binding(id)),
            Expr::Let { binding: id, value } => {
                children[0] = ("", Some(value));
                let mutability = match self.bindings[id].mutability {
                    Mutability::Shared => "",
                    Mutability::Mutable => "mut ",
                };
                write!(out, "Let {mutability}{}", binding(id))
            }
            Expr::Call { callee, args } => {
                list = args;
                write!(out, "Call {}", program.item_name(callee))
            }
            Expr::Struct { inits } => {
                list = inits;
                out.write_str("Struct")
            }
            // Under its struct value, which prints it.
            Expr::Init { .. } => unreachable!("an `Init` stands in a struct value alone"),
            Expr::Field { base, field } => {
                children[0] = ("", Some(base));
                write!(out, "Field {}", program.field_name(self.tys[base], field))
            }
            Expr::Unary { op, operand } => {
                children[0] = ("", Some(operand));
                write!(out, "{op:?}")
            }
            Expr::Binary { op, lhs, rhs } => {
                children[0] = ("", Some(lhs));
                children[1] = ("", Some(rhs));
                write!(out, "{op:?}")
            }
            Expr::Logic { op, lhs, rhs } => {
                children[0] = ("", Some(lhs));
                children[1] = ("", Some(rhs));
                write!(out, "{op:?}")
            }
            Expr::Assign { op, place, value } => {
                children[0] = ("", Some(place));
                children[1] = ("", Some(value));
                match op {
                    Some(op) => write!(out, "Assign {op:?}"),
                    None => out.write_str("Assign"),
                }
            }
            Expr::Ref { borrow, place } => {
                children[0] = ("", Some(place));
                out.write_str(match borrow {
                    Borrow::Shared => "Ref",
                    Borrow::Mutable | Borrow::TwoPhase => "Ref mut",
                })
            }
            Expr::Deref(reference) => {
                children[0] = ("", Some(reference));
                out.write_str("Deref")
            }
            Expr::Move(place) => {
                children[0] = ("", Some(place));
                out.write_str("Move")
            }
            Expr::Drop(value) => {
                children[0] = ("", Some(value));
                out.write_str("Drop")
            }
            Expr::Block { stmts, tail } => {
                list = stmts;
                children[0] = ("value: ", tail);
                out.write_str("Block")
            }
            Expr::If {
                cond,
                then,
                otherwise,
            } => {
                children[0] = ("cond: ", Some(cond));
                children[1] = ("then: ", Some(then));
                children[2] = ("else: ", otherwise);
                out.write_str("If")
            }
            Expr::While { cond, body } => {
                children[0] = ("cond: ", Some(cond));
                children[1] = ("body: ", Some(body));
                out.write_str("While")
            }
            Expr::Loop { body } => {
                children[0] = ("", Some(body));
                out.write_str("Loop")
            }
            Expr::Break => out.write_str("Break"),
            Expr::Continue => out.write_str("Continue"),
            Expr::Return(value) => {
                children[0] = ("", value);
                out.write_str("Return")
            }
            Expr::Error => unreachable!("a body with an error is not written"),
        }
        .expect(written);
        // A `let` shows the type its binding has; the statement's own is always `()`.
        let ty = match self.exprs[expr] {
            Expr::Let { binding, .. } => self.bindings[binding].ty,
            _ => self.tys[expr],
        };
        writeln!(out, ": {}", program.ty_name(ty)).expect(written);
        for &item in &self.lists[list] {
            if let Expr::Init { field, value } = self.exprs[item] {
                let label = alloc::format!("{}: ", program.field_name(self.tys[expr], field));
                self.dump_expr(program, value, &label, depth + 1, out);
            } else {
                self.dump_expr(program, item, "", depth + 1, out);
            }
        }
        for (label, child) in children {
            if let Some(child) = child {
                self.dump_expr(program, child, label, depth + 1, out);
            }
        }
    }
}
