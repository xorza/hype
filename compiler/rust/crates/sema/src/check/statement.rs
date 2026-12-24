//! Blocks, what they hold and what leaves them.

use alloc::vec::Vec;

use collections::index;
use syntax::{BinaryOp, IntType, Mutability, Node, NodeId, NodeList, TokenId, TokenKind};

use crate::check::body_tables::Matched;
use crate::check::comptime_value::Picked;
use crate::check::flow::LoopFrame;
use crate::check::pattern::{Bound, Part};
use crate::check::{Checker, Expect, Names};
use crate::hir::{BindingId, Expr, ExprId, LogicOp, Pat, PatId};
use crate::program::audience::Audience;
use crate::program::error::SemaError;
use crate::program::error::check_error::CheckError;
use crate::program::error::comptime_error::ComptimeError;
use crate::program::error::pattern_error::PatternError;
use crate::program::error::resolve_error::ResolveError;
use crate::program::reported::Reported;
use crate::program::ty::{TyId, TyKind};
use crate::value::Value;

/// What the arms of a `match` give.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum ArmValues {
    /// What is written after each `=>`.
    Written,
    /// Each its place among the arms, from 0, which says which a `comptime match` picks: what
    /// is written is not checked, and can read no name an arm would bind.
    Places,
}

/// The arms of a `match`, as they are checked one after another.
struct Arms {
    values: ArmValues,
    /// Where they start on the stack.
    mark: usize,
    /// The types of what each matches.
    scrutinees: Vec<TyId>,
    /// What the place of the `match` takes, or else the first arm's type that has one.
    expect: Expect,
    /// The type of the first arm that has one.
    ty: Option<TyId>,
    /// Where, on the stack, those start that the type may leave no value: after the first arm of
    /// a loop's variant, `v(a)`, or the first loop.
    looped: Option<usize>,
}

impl Checker<'_> {
    pub(super) fn block(&mut self, statements: NodeList, node: NodeId, expect: Expect) -> ExprId {
        let scope = self.names.locals_mark();
        let mark = self.walk.stack.len();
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
                self.walk.stack.push(statement);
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
        let stated = ty.map(|ty| self.names.ty(ty, Audience::Module));
        let expect = stated.map_or(Expect::None, Expect::Type);
        let (name, mutability) = match self.names.node(pattern) {
            Node::Name => (self.names.first_token(pattern), Mutability::Shared),
            Node::MutBind { name } => (name, Mutability::Mutable),
            _ => {
                if let Node::Else {
                    value: taken,
                    otherwise,
                } = self.names.node(value)
                    && self.names_variant(pattern)
                {
                    let last = self.names.last_token(taken);
                    let at = self
                        .names
                        .at_token(self.names.token_after(last, TokenKind::KwElse));
                    self.names
                        .error(SemaError::Check(CheckError::ElseOfLet { at }));
                    self.place(taken, Expect::None);
                    self.expr(otherwise, Expect::Type(self.error));
                    let value = self.error_expr(value);
                    return self.let_apart(pattern, value, self.error, node);
                }
                let value = self.place(value, expect);
                let ty = stated.unwrap_or(self.body.tys[value]);
                return self.let_apart(pattern, value, ty, node);
            }
        };
        let value = self.expr(value, expect);
        let ty = stated.unwrap_or(self.body.tys[value]);
        let binding = self.declare(name, ty, mutability);
        let pat = self.push_pat(Pat::Binding(binding), ty, pattern);
        self.push(Expr::Let { pat, value }, self.unit, node)
    }

    /// The statement, written at `node`, that takes `value`, of the type `ty`, apart by `pattern`, which
    /// matches every value of the type. What it binds is visible from here on, until the block it is in ends.
    pub(super) fn let_apart(
        &mut self,
        pattern: NodeId,
        value: ExprId,
        ty: TyId,
        node: NodeId,
    ) -> ExprId {
        let names = self.walk.pat_names.len();
        let expr = self.let_beside(pattern, value, ty, node);
        self.walk.pat_names.truncate(names);
        expr
    }

    /// As [`let_apart`](Self::let_apart), by a pattern that binds no name the ones before it do.
    pub(super) fn let_beside(
        &mut self,
        pattern: NodeId,
        value: ExprId,
        ty: TyId,
        node: NodeId,
    ) -> ExprId {
        let pat = self.pattern_beside(pattern, Part::given(ty));
        let value = self.scrutinee(value, &[pat]);
        let expr = self.push(Expr::Let { pat, value }, self.unit, node);
        self.body.matched.push(Matched::Let(expr));
        expr
    }

    /// `defer call`: the call is checked as a statement, and no jump leaves it.
    fn defer(&mut self, value: NodeId, node: NodeId) -> ExprId {
        if let Node::Try { value: inner } = self.names.node(value)
            && matches!(self.names.node(inner), Node::Call { .. })
        {
            let at = self.names.at_token(self.names.last_token(value));
            self.names
                .error(SemaError::Check(CheckError::DeferTry { at }));
            self.expr(inner, Expect::None);
            return self.error_expr(node);
        }
        let expect = if matches!(self.names.node(value), Node::Call { .. }) {
            Expect::Discard
        } else {
            let at = self.names.at(value);
            self.names
                .error(SemaError::Check(CheckError::DeferForm { at }));
            // What else is deferred is reported, and its value is not held to anything.
            Expect::Type(self.error)
        };
        let outer = self.flow.defer_loops.replace(self.flow.loops.len());
        let call = self.expr(value, expect);
        self.flow.defer_loops = outer;
        self.push(Expr::Defer(call), self.unit, node)
    }

    /// Reports a jump, written as `token`, that would leave the deferred call it is in.
    pub(super) fn jump_from_defer(&mut self, loops_left: usize, token: TokenId) {
        if self
            .flow
            .defer_loops
            .is_some_and(|loops| self.flow.loops.len() - loops < loops_left)
        {
            let at = self.names.at_token(token);
            self.names
                .error(SemaError::Check(CheckError::JumpFromDefer { at }));
        }
    }

    /// `match a, b { arms }`: the first arm whose patterns match and whose guard holds gives the
    /// value. The arms' type is the first's that has one, as `if`'s.
    pub(super) fn match_(
        &mut self,
        scrutinees: NodeList,
        arms: NodeList,
        arm_values: ArmValues,
        node: NodeId,
        expect: Expect,
    ) -> ExprId {
        let mut values = Vec::new();
        for nth in 0..scrutinees.len() {
            let scrutinee = self.names.nth(scrutinees, nth);
            values.push(self.place(scrutinee, Expect::None));
        }
        let mark = self.walk.stack.len();
        let mut run = Arms {
            values: arm_values,
            mark,
            scrutinees: values.iter().map(|&value| self.ty(value)).collect(),
            expect,
            ty: None,
            looped: None,
        };
        let is_known = self.arm_list(&mut run, arms).is_ok();
        let Arms { ty, looped, .. } = run;
        let mut pats = Vec::new();
        for (nth, value) in values.iter_mut().enumerate() {
            pats.clear();
            pats.extend(
                self.walk.stack[mark..]
                    .iter()
                    .map(|&arm| match self.body.exprs[arm] {
                        Expr::Arm { pats, .. } => self.body.pat_lists[pats][nth],
                        _ => unreachable!("pushed as arms"),
                    }),
            );
            *value = self.scrutinee(*value, &pats);
        }
        let looped = looped.map(|looped| looped - mark);
        let arms = self.take_list(mark);
        let scrutinees = self.body.lists.push(&values);
        if !is_known {
            return self.push(Expr::Match { scrutinees, arms }, self.error, node);
        }
        let ty = match ty {
            Some(ty) => self.resolved(ty),
            // No arm gives a value: each leaves, or there is none.
            None => self.never,
        };
        let expr = self.push(Expr::Match { scrutinees, arms }, ty, node);
        self.body.matched.push(Matched::Match { expr, looped });
        expr
    }

    /// An arm of a `match` that the compiler writes: `pat => value`.
    pub(super) fn arm_of(&mut self, pat: PatId, value: ExprId, node: NodeId) -> ExprId {
        let pats = self.body.pat_lists.push(&[pat]);
        let ty = self.ty(value);
        let arm = Expr::Arm {
            pats,
            guard: None,
            value,
        };
        self.push(arm, ty, node)
    }

    /// A `match` that the compiler writes, of the type `ty`: `match scrutinee { arms }`.
    pub(super) fn match_of(
        &mut self,
        scrutinee: ExprId,
        arms: &[ExprId],
        ty: TyId,
        node: NodeId,
    ) -> ExprId {
        let scrutinees = self.body.lists.push(&[scrutinee]);
        let arms = self.body.lists.push(arms);
        self.push(Expr::Match { scrutinees, arms }, ty, node)
    }

    /// Pushes each arm written in `list`, a `comptime` block's as it is unrolled: an error where
    /// one is not to be told.
    fn arm_list(&mut self, run: &mut Arms, list: NodeList) -> Result<(), Reported> {
        let mut result = Ok(());
        for nth in 0..list.len() {
            let node = self.names.nth(list, nth);
            result = self.arm_node(run, node).and(result);
        }
        result
    }

    fn arm_node(&mut self, run: &mut Arms, node: NodeId) -> Result<(), Reported> {
        match self.names.node(node) {
            Node::Arm { .. } => {
                self.arm(run, node);
                Ok(())
            }
            Node::Arms { arms } => self.arm_list(run, arms),
            Node::Comptime { inner } => match self.names.node(inner) {
                Node::If { .. } => self.arm_if(run, inner, node),
                _ => self.arm_node(run, inner),
            },
            // After an `else`.
            Node::If { .. } => self.arm_if(run, node, node),
            Node::For {
                pattern,
                iterable,
                body,
            } => {
                let mut result = Ok(());
                self.each_turn(pattern, iterable, |checker| {
                    result = checker.arm_node(run, body).and(result);
                })?;
                run.looped.get_or_insert(self.walk.stack.len());
                result
            }
            node => unreachable!("{node:?} is no arm of a `match`"),
        }
    }

    /// The arms of the branch that `branches`, an `if`, picks. `node` is what its condition is
    /// declared as: the `comptime` before it, where there is one.
    fn arm_if(&mut self, run: &mut Arms, branches: NodeId, node: NodeId) -> Result<(), Reported> {
        let Picked { taken, left } = self.picked(branches, node)?;
        let around = self.names.known;
        if let Some((arms, known)) = left {
            self.names.known = known;
            let (mark, looped) = (self.walk.stack.len(), run.looped);
            // One that is not to be told is reported.
            let _is_known = self.arm_node(run, arms);
            self.walk.stack.truncate(mark);
            run.looped = looped;
        }
        let added = match taken {
            Some((arms, known)) => {
                self.names.known = known;
                self.arm_node(run, arms)
            }
            None => Ok(()),
        };
        self.names.known = around;
        added
    }

    /// `body` with `binding`, which no name reaches, holding `value`: `match value { binding
    /// => body }`. So what the value is made with lives as long as the statement that `body`
    /// is, as Rust writes a [`for`](https://doc.rust-lang.org/reference/expressions/loop-expr.html#iterator-loops),
    /// where a `let` would end it before.
    pub(super) fn held(
        &mut self,
        value: ExprId,
        binding: BindingId,
        body: ExprId,
        node: NodeId,
    ) -> ExprId {
        let value_ty = self.ty(value);
        let pat = self.push_pat(Pat::Binding(binding), value_ty, node);
        let ty = self.ty(body);
        let arm = self.arm_of(pat, body, node);
        self.match_of(value, &[arm], ty, node)
    }

    fn arm(&mut self, run: &mut Arms, node: NodeId) {
        let Node::Arm {
            patterns,
            guard,
            value,
        } = self.names.node(node)
        else {
            unreachable!("read as an arm");
        };
        let scope = self.names.locals_mark();
        let variants = self.body.loop_variants;
        let expected = index::from_usize(run.scrutinees.len());
        if patterns.len() != expected {
            let found = patterns.len();
            let (first, last) = (0, found - 1);
            let at = self.names.at_run(
                self.names.nth(patterns, first),
                self.names.nth(patterns, last),
            );
            self.names
                .error(SemaError::Pattern(PatternError::ArmPatterns {
                    expected,
                    found,
                    at,
                }));
        }
        let (names, bindings) = (self.walk.pat_names.len(), self.body.bindings.len());
        let mark = self.walk.pat_stack.len();
        for nth in 0..patterns.len().max(expected) {
            let ty = match run.scrutinees.get(index::to_usize(nth)) {
                Some(&ty) if patterns.len() == expected => ty,
                _ => self.error,
            };
            let pat = if nth < patterns.len() {
                self.pattern_beside(self.names.nth(patterns, nth), Part::given(ty))
            } else {
                self.push_pat(Pat::Wild, ty, node)
            };
            self.walk.pat_stack.push(pat);
        }
        self.walk.pat_names.truncate(names);
        let pats = self.body.pat_lists.push(&self.walk.pat_stack[mark..]);
        self.walk.pat_stack.truncate(mark);
        let is_of_loop = self.body.loop_variants > variants;
        let names_read = match run.values {
            ArmValues::Written => Names::Read,
            ArmValues::Places => Names::Unread,
        };
        if names_read == Names::Unread && self.body.bindings.len() > bindings {
            let at = self
                .names
                .at_token(self.body.binding_tokens[index::to_usize(bindings)]);
            self.names
                .error(SemaError::Comptime(ComptimeError::ComptimeArmBinds { at }));
        }
        let guard = guard.map(|guard| {
            self.walk.guards.push(bindings..self.body.bindings.len());
            let guard = self.condition(guard, names_read);
            self.walk.guards.pop();
            guard
        });
        let value = match run.values {
            ArmValues::Written => self.expr(value, run.expect),
            ArmValues::Places => {
                let place = Value::Int {
                    ty: IntType::Usize,
                    bits: u64::from(index::from_usize(self.walk.stack.len() - run.mark)),
                };
                let ty = self.names.intern(TyKind::Int(IntType::Usize));
                self.constant(place, ty, value)
            }
        };
        self.names.leave(scope);
        let value_ty = self.ty(value);
        if !matches!(self.kind(value_ty), TyKind::Never | TyKind::Error) {
            if run.ty.is_none() {
                run.ty = Some(value_ty);
            }
            if run.expect == Expect::None {
                run.expect = Expect::Type(value_ty);
            }
        }
        let arm = self.push(Expr::Arm { pats, guard, value }, value_ty, node);
        self.walk.stack.push(arm);
        if is_of_loop {
            run.looped.get_or_insert(self.walk.stack.len());
        }
    }

    pub(super) fn unsafe_block(&mut self, body: NodeId, node: NodeId, expect: Expect) -> ExprId {
        if self.names.program.is_unsafe_refused(self.names.module()) {
            let at = self.names.at_token(self.names.first_token(node));
            self.names
                .error(SemaError::Resolve(ResolveError::UnsafeRefused { at }));
        }
        self.walk.unsafe_depth += 1;
        let body = self.expr(body, expect);
        self.walk.unsafe_depth -= 1;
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
        let scope = self.names.locals_mark();
        let cond = self.condition(condition, Names::Read);
        let then_expect = match otherwise {
            Some(_) => expect,
            // With no `else` there is no value where the condition does not hold.
            None => Expect::Discard,
        };
        let then = self.expr(then, then_expect);
        self.names.leave(scope);
        let Some(otherwise) = otherwise else {
            let expr = Expr::If {
                cond,
                then,
                otherwise: None,
            };
            return self.push(expr, self.unit, node);
        };
        let (otherwise, ty) = self.otherwise(then, otherwise, expect);
        let expr = Expr::If {
            cond,
            then,
            otherwise: Some(otherwise),
        };
        self.push(expr, ty, node)
    }

    /// The condition at `node`. What an `is` in it binds is in scope from here on, until the
    /// caller leaves the scope, and `names` says whether anything there reads it.
    pub(super) fn condition(&mut self, node: NodeId, names: Names) -> ExprId {
        match self.names.node(node) {
            Node::Paren { inner } => self.condition(inner, names),
            Node::Binary {
                op: BinaryOp::And,
                lhs,
                rhs,
            } => {
                let lhs = self.condition(lhs, Names::Read);
                let rhs = self.condition(rhs, names);
                let op = LogicOp::And;
                self.push(Expr::Logic { op, lhs, rhs }, self.bool, node)
            }
            Node::Is { value, pattern } => self.is(value, pattern, names, node),
            _ => self.place(node, Expect::Type(self.bool)),
        }
    }

    /// A condition that guards nothing: a `bool`, as any other value.
    pub(super) fn condition_alone(&mut self, node: NodeId) -> ExprId {
        let scope = self.names.locals_mark();
        let condition = self.condition(node, Names::Unread);
        self.names.leave(scope);
        condition
    }

    /// `value is pattern`, at `node`.
    fn is(&mut self, value: NodeId, pattern: NodeId, names: Names, node: NodeId) -> ExprId {
        let scrutinee = self.place(value, Expect::None);
        let scrutinee_ty = self.ty(scrutinee);
        let variants = self.body.loop_variants;
        let pat = self.pattern_top(pattern, Part::given(scrutinee_ty));
        let is_of_loop = self.body.loop_variants > variants;
        let mut bound = Vec::new();
        if names == Names::Unread {
            self.bound_by(pat, &mut bound);
        }
        if let Some(&Bound { binding, .. }) = bound.first() {
            let token = self.body.binding_tokens[index::to_usize(binding.index())];
            let at = self.names.at_token(token);
            self.names
                .error(SemaError::Pattern(PatternError::BoundUnread { at }));
        }
        let scrutinee = self.scrutinee(scrutinee, &[pat]);
        let rest = self.rest_of(pat, node);
        let is = Expr::Is {
            scrutinee,
            pat,
            rest,
        };
        let expr = self.push(is, self.bool, node);
        self.body.matched.push(Matched::Is { expr, is_of_loop });
        expr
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
        self.flow.loops.push(LoopFrame::Runs { has_break: false });
        let body = self.expr(body, Expect::Discard);
        let Some(LoopFrame::Runs { has_break }) = self.flow.loops.pop() else {
            unreachable!("pushed above");
        };
        (body, has_break)
    }

    /// A `break` or a `continue`.
    pub(super) fn jump(&mut self, jump: Expr, node: NodeId) -> ExprId {
        self.jump_from_defer(1, self.names.first_token(node));
        match self.flow.loops.last_mut() {
            Some(LoopFrame::Runs { has_break }) => *has_break |= jump == Expr::Break,
            Some(LoopFrame::Unrolled) => {
                let at = self.names.at(node);
                self.names
                    .error(SemaError::Comptime(ComptimeError::LeaveUnrolled { at }));
            }
            None => {
                let at = self.names.at(node);
                self.names
                    .error(SemaError::Check(CheckError::OutsideLoop { at }));
            }
        }
        self.push(jump, self.never, node)
    }

    pub(super) fn return_(&mut self, value: Option<NodeId>, node: NodeId) -> ExprId {
        let token = self.names.first_token(node);
        self.jump_from_defer(usize::MAX, token);
        let Some(ret) = self.flow.ret else {
            let at = self.names.at_token(token);
            self.names
                .error(SemaError::Check(CheckError::OutsideFunction { at }));
            if let Some(value) = value {
                self.expr(value, Expect::Type(self.error));
            }
            return self.error_expr(node);
        };
        let value = value.map(|value| self.expr(value, Expect::Returned(ret)));
        if value.is_none() && !self.fits(self.unit, ret, self.names.at(node)) {
            let at = self.names.at(node);
            let holds_unit = self
                .fallible(ret)
                .is_some_and(|fallible| self.resolved(fallible.value) == self.unit);
            self.names.error(SemaError::Check(if holds_unit {
                CheckError::BareReturn { ret, at }
            } else {
                CheckError::Mismatch {
                    expected: ret,
                    found: self.unit,
                    at,
                }
            }));
        }
        self.push(Expr::Return(value), self.never, node)
    }
}
