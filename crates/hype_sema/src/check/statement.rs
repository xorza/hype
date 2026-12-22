//! Blocks, what they hold and what leaves them.

use alloc::vec::Vec;

use hype_syntax::{Mutability, Node, NodeId, NodeList, Visibility};

use crate::check::pattern::Part;
use crate::check::{Checker, Expect, LoopFrame, Matched};
use crate::hir::{Expr, ExprId, Pat, PatId};
use crate::program::error::{ClosureExit, SemaError};
use crate::program::ty::{TyId, TyKind};

impl Checker<'_> {
    pub(super) fn block(&mut self, statements: NodeList, node: NodeId, expect: Expect) -> ExprId {
        let scope = self.names.locals_mark();
        let mark = self.stack.len();
        let mut value = None;
        for nth in 0..statements.len() {
            let statement = self.names.nth(statements, nth);
            let is_statement = matches!(
                self.names.node(statement),
                Node::Let { .. } | Node::ComptimeLet { .. } | Node::Defer { .. }
            );
            if nth + 1 == statements.len() && !is_statement {
                // The block's value is no statement: it belongs to the one the block is in.
                value = Some(self.expr(statement, expect));
            } else {
                let statement = self.statement(statement);
                self.stack.push(statement);
            }
        }
        self.names.leave(scope);
        let stmts = self.take_list(mark);
        let ty = match value {
            Some(value) => self.ty(value),
            None => self.unit,
        };
        self.push(Expr::Block { stmts, tail: value }, ty, node)
    }

    fn statement(&mut self, node: NodeId) -> ExprId {
        let marks = self.marks();
        let statement = match self.names.node(node) {
            Node::Let { pattern, ty, value } => self.let_(pattern, ty, value, node),
            Node::Defer { value } => self.defer(value, node),
            Node::ComptimeLet { .. } => self.comptime_let(node),
            _ => self.expr(node, Expect::Discard),
        };
        self.settle(marks);
        statement
    }

    /// `let pattern = value`. A name alone takes the value as any place does; a pattern
    /// reads a place, and takes a value apart.
    fn let_(&mut self, pattern: NodeId, ty: Option<NodeId>, value: NodeId, node: NodeId) -> ExprId {
        let stated = ty.map(|ty| self.names.ty(ty, Visibility::Private));
        let expect = stated.map_or(Expect::None, Expect::Type);
        let (name, mutability) = match self.names.node(pattern) {
            Node::Name => (self.names.first_token(pattern), Mutability::Shared),
            Node::MutBind { name } => (name, Mutability::Mutable),
            _ => {
                let value = self.place(value, expect);
                let ty = stated.unwrap_or(self.tys[value]);
                let bound = self.pat_bound.len();
                let pat = self.pattern_top(pattern, Part::given(ty));
                let value = self.scrutinee(value, &[pat], bound);
                self.pat_bound.truncate(bound);
                let expr = self.push(Expr::Let { pat, value }, self.unit, node);
                self.matched.push(Matched::Expr(expr));
                return expr;
            }
        };
        let value = self.expr(value, expect);
        let ty = stated.unwrap_or(self.tys[value]);
        let binding = self.declare(name, ty, mutability);
        let pat = self.push_pat(Pat::Binding(binding), ty, pattern);
        self.push(Expr::Let { pat, value }, self.unit, node)
    }

    /// `defer call`: the call is checked as a statement, and no jump leaves it.
    fn defer(&mut self, value: NodeId, node: NodeId) -> ExprId {
        let expect = if matches!(self.names.node(value), Node::Call { .. }) {
            Expect::Discard
        } else {
            let at = self.names.at(value);
            self.names.error(SemaError::DeferForm { at });
            // What else is deferred is reported, and its value is not held to anything.
            Expect::Type(self.error)
        };
        let outer = self.defer_loops.replace(self.loops.len());
        let call = self.expr(value, expect);
        self.defer_loops = outer;
        self.push(Expr::Defer(call), self.unit, node)
    }

    /// Reports a jump that would leave the deferred call it is in.
    pub(super) fn jump_from_defer(&mut self, loops_left: usize, node: NodeId) {
        if self
            .defer_loops
            .is_some_and(|loops| self.loops.len() - loops < loops_left)
        {
            let at = self.names.at_token(self.names.first_token(node));
            self.names.error(SemaError::JumpFromDefer { at });
        }
    }

    /// `match scrutinee { arms }`: the first arm whose pattern matches gives the value. The
    /// arms' type is the first's that has one, as `if`'s.
    pub(super) fn match_(
        &mut self,
        scrutinee: NodeId,
        arms: NodeList,
        node: NodeId,
        expect: Expect,
    ) -> ExprId {
        let scrutinee = self.place(scrutinee, Expect::None);
        let scrutinee_ty = self.ty(scrutinee);
        let bound = self.pat_bound.len();
        let mark = self.stack.len();
        let mut expect = expect;
        let mut ty = None;
        for nth in 0..arms.len() {
            let arm = self.names.nth(arms, nth);
            let Node::Arm { pattern, value } = self.names.node(arm) else {
                unreachable!("a match's arms are arms");
            };
            let scope = self.names.locals_mark();
            let pat = self.pattern_top(pattern, Part::given(scrutinee_ty));
            let value = self.expr(value, expect);
            self.names.leave(scope);
            let value_ty = self.ty(value);
            if !matches!(self.kind(value_ty), TyKind::Never | TyKind::Error) {
                if ty.is_none() {
                    ty = Some(value_ty);
                }
                if expect == Expect::None {
                    expect = Expect::Type(value_ty);
                }
            }
            let arm = self.push(Expr::Arm { pat, value }, value_ty, arm);
            self.stack.push(arm);
        }
        let pats: Vec<PatId> = self.stack[mark..]
            .iter()
            .map(|&arm| match self.exprs[arm] {
                Expr::Arm { pat, .. } => pat,
                _ => unreachable!("pushed as arms"),
            })
            .collect();
        let scrutinee = self.scrutinee(scrutinee, &pats, bound);
        self.pat_bound.truncate(bound);
        let arms = self.take_list(mark);
        let ty = match ty {
            Some(ty) => self.resolved(ty),
            // No arm gives a value: each leaves, or there is none.
            None => self.never,
        };
        let expr = self.push(Expr::Match { scrutinee, arms }, ty, node);
        self.matched.push(Matched::Expr(expr));
        expr
    }

    pub(super) fn unsafe_block(&mut self, body: NodeId, node: NodeId, expect: Expect) -> ExprId {
        if self.is_unsafe_refused() {
            let at = self.names.at_token(self.names.first_token(node));
            self.names.error(SemaError::UnsafeRefused { at });
        }
        self.unsafe_depth += 1;
        let body = self.expr(body, expect);
        self.unsafe_depth -= 1;
        body
    }

    pub(super) fn if_else(
        &mut self,
        condition: NodeId,
        then: NodeId,
        otherwise: Option<NodeId>,
        node: NodeId,
        expect: Expect,
    ) -> ExprId {
        if let Node::LetCondition { pattern, value } = self.names.node(condition) {
            return self.if_let(pattern, value, then, otherwise, node, expect);
        }
        let cond = self.expr(condition, Expect::Type(self.bool));
        let Some(otherwise) = otherwise else {
            // With no `else` there is no value where the condition does not hold.
            let then = self.expr(then, Expect::Discard);
            let expr = Expr::If {
                cond,
                then,
                otherwise: None,
            };
            return self.push(expr, self.unit, node);
        };
        let then = self.expr(then, expect);
        let (otherwise, ty) = self.otherwise(then, otherwise, expect);
        let expr = Expr::If {
            cond,
            then,
            otherwise: Some(otherwise),
        };
        self.push(expr, ty, node)
    }

    /// The `else` branch at `otherwise` of an `if` whose first branch is `then`, and the
    /// type of the two: with nothing stated, the first branch that has a type states it.
    pub(super) fn otherwise(
        &mut self,
        then: ExprId,
        otherwise: NodeId,
        expect: Expect,
    ) -> (ExprId, TyId) {
        let then_ty = self.ty(then);
        let is_typed = !matches!(self.kind(then_ty), TyKind::Never | TyKind::Error);
        let expect = match expect {
            Expect::None if is_typed => Expect::Type(then_ty),
            _ => expect,
        };
        let otherwise = self.expr(otherwise, expect);
        let ty = if self.kind(then_ty) == TyKind::Never {
            self.ty(otherwise)
        } else {
            self.resolved(then_ty)
        };
        (otherwise, ty)
    }

    /// The body of a loop, and whether a `break` leaves the loop.
    pub(super) fn loop_body(&mut self, body: NodeId) -> (ExprId, bool) {
        self.loops.push(LoopFrame::Runs { has_break: false });
        let body = self.expr(body, Expect::Discard);
        let Some(LoopFrame::Runs { has_break }) = self.loops.pop() else {
            unreachable!("pushed above");
        };
        (body, has_break)
    }

    /// A `break` or a `continue`.
    pub(super) fn jump(&mut self, jump: Expr, node: NodeId) -> ExprId {
        self.jump_from_defer(1, node);
        match self.loops.last_mut() {
            Some(LoopFrame::Runs { has_break }) => *has_break |= jump == Expr::Break,
            Some(LoopFrame::Unrolled) => {
                let at = self.names.at(node);
                self.names.error(SemaError::LeaveUnrolled { at });
            }
            None => {
                let at = self.names.at(node);
                self.names.error(SemaError::OutsideLoop { at });
            }
        }
        self.push(jump, self.never, node)
    }

    pub(super) fn return_(&mut self, value: Option<NodeId>, node: NodeId) -> ExprId {
        if self.exit_in_closure(ClosureExit::Return, node) {
            if let Some(value) = value {
                self.expr(value, Expect::Type(self.error));
            }
            return self.error_expr(node);
        }
        self.jump_from_defer(usize::MAX, node);
        let value = value.map(|value| self.expr(value, Expect::Returned(self.ret)));
        if value.is_none() && !matches!(self.kind(self.ret), TyKind::Unit | TyKind::Error) {
            let at = self.names.at(node);
            self.names.error(SemaError::Mismatch {
                expected: self.ret,
                found: self.unit,
                at,
            });
        }
        self.push(Expr::Return(value), self.never, node)
    }
}
