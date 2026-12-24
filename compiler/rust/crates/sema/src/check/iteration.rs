//! `a..b`, `a..=b` and `for`: a range is a struct of the library's, and a `for` loop is a `while` or a
//! `loop` in `Hir`, as rustc lowers `for` to a `loop` and a `match` in its HIR
//! ([`MatchSource::ForLoopDesugar`](https://doc.rust-lang.org/nightly/nightly-rustc/rustc_hir/hir/enum.MatchSource.html)).
//! A range of integers, an array and a slice are the compiler's to count through, as their
//! operators are; any other value is iterated by the library's `Iterator`, or first made one
//! by its `IntoIterator`.

use syntax::{IntType, Mutability, NodeId, RangeLimits};

use crate::check::body_tables::Matched;
use crate::check::fallible::{ABSENT, PRESENT};
use crate::check::pattern::Part;
use crate::check::{Checker, Expect};
use crate::hir::{BindingId, Borrow, Expr, ExprId, Pat};
use crate::program::def::DefId;
use crate::program::error::SemaError;
use crate::program::error::check_error::CheckError;
use crate::program::error::lang_error::LangUse;
use crate::program::lang::LangItem;
use crate::program::reported::Reported;
use crate::program::trait_ref::TraitRef;
use crate::program::ty::{Arg, TyId, TyKind};
use crate::value::Value;
use crate::value::bin_op::BinOp;

/// How a `for` loop goes through the value it is given.
#[derive(Debug, Clone, Copy)]
enum Through {
    /// A range of integers of the type: by counting.
    Range(IntType, RangeLimits),
    /// A reference to an array or a slice of `elem`, of the mutability `borrow` lends each
    /// value with: by position.
    Items { elem: TyId, borrow: Borrow },
    /// A value whose type implements `Iterator`: by calling `next`.
    Iterator,
    /// A value whose type implements `IntoIterator`: by calling `next` of what `into_iter`
    /// gives.
    IntoIterator,
    /// A `Never`, or a range of it: no value of either is made, so no loop is gone through.
    Unmade,
}

impl Checker<'_> {
    /// `start..end`: the library's `Range` of the two, of one type. `start..=end`: its
    /// `RangeInclusive`.
    pub(super) fn range_value(
        &mut self,
        start: NodeId,
        end: NodeId,
        limits: RangeLimits,
        node: NodeId,
        expect: Expect,
    ) -> ExprId {
        let at = self.names.at(node);
        let item = Self::range_item(Some(limits));
        let range = self.names.lang_def(item, LangUse::Range, at);
        let hint = self.bound_hint(range, expect);
        let start = self.expr(start, hint);
        let bound = self.ty(start);
        let end = self.expr(end, Expect::Type(bound));
        self.range_struct(range, bound, &[start, end], node)
    }

    /// The range written at `node` in the brackets after a value, for its `Index`: `a..b`, `a..=b`,
    /// `a..`, a `RangeFrom`, and `..b` and `..=b`, which start at the `usize` 0.
    pub(super) fn range_index(
        &mut self,
        start: Option<NodeId>,
        end: Option<NodeId>,
        limits: RangeLimits,
        node: NodeId,
        expect: Expect,
    ) -> ExprId {
        if let (Some(start), Some(end)) = (start, end) {
            return self.range_value(start, end, limits, node, expect);
        }
        let at = self.names.at(node);
        let item = Self::range_item(end.map(|_| limits));
        let range = self.names.lang_def(item, LangUse::Range, at);
        if let Some(start) = start {
            let hint = self.bound_hint(range, expect);
            let start = self.expr(start, hint);
            let bound = self.ty(start);
            return self.range_struct(range, bound, &[start], node);
        }
        let end = end.expect("a range in brackets has a start or an end");
        let usize = self.names.intern(TyKind::Int(IntType::Usize));
        let zero = Value::int(IntType::Usize, 0, false).expect("a `usize` holds 0");
        let zero = self.constant(zero, usize, node);
        let end = self.expr(end, Expect::Type(usize));
        self.range_struct(range, usize, &[zero, end], node)
    }

    /// The library's range of an end within `limits`, or of none.
    pub(super) const fn range_item(end: Option<RangeLimits>) -> LangItem {
        match end {
            Some(RangeLimits::HalfOpen) => LangItem::Range,
            Some(RangeLimits::Closed) => LangItem::RangeInclusive,
            None => LangItem::RangeFrom,
        }
    }

    /// Which of the library's ranges the type `ty` is.
    pub(super) fn range_of(&self, ty: TyId) -> Option<LangItem> {
        let TyKind::Adt { def, .. } = self.kind(ty) else {
            return None;
        };
        self.names.program.lang.item_of(def).filter(|item| {
            matches!(
                item,
                LangItem::Range | LangItem::RangeInclusive | LangItem::RangeFrom
            )
        })
    }

    /// What a bound of the range `range` takes where `expect` states one.
    fn bound_hint(&self, range: Result<DefId, Reported>, expect: Expect) -> Expect {
        let Some(ty) = expect.ty() else {
            return Expect::None;
        };
        match self.kind(ty) {
            TyKind::Adt { def, args } if range == Ok(def) => {
                match self.names.program.types.args[args] {
                    [Arg::Ty(bound)] => Expect::Type(bound),
                    _ => Expect::None,
                }
            }
            _ => Expect::None,
        }
    }

    /// The value of the range `range` of `bounds`, each of the type `bound`, in its fields' order.
    fn range_struct(
        &mut self,
        range: Result<DefId, Reported>,
        bound: TyId,
        bounds: &[ExprId],
        node: NodeId,
    ) -> ExprId {
        let Ok(range) = range else {
            return self.error_expr(node);
        };
        let args = self.names.program.types.args.intern(&[Arg::Ty(bound)]);
        let ty = self.names.intern(TyKind::Adt { def: range, args });
        let mark = self.walk.stack.len();
        for (field, &value) in (0..).zip(bounds) {
            let value_ty = self.ty(value);
            let init = self.push(Expr::Init { field, value }, value_ty, node);
            self.walk.stack.push(init);
        }
        let inits = self.take_list(mark);
        self.push(Expr::Struct { inits }, ty, node)
    }

    /// `for pattern in iterable { body }`.
    pub(super) fn for_(
        &mut self,
        pattern: NodeId,
        iterable: NodeId,
        body: NodeId,
        node: NodeId,
    ) -> ExprId {
        let scope = self.names.locals_mark();
        let value = self.expr(iterable, Expect::None);
        let ty = self.known_or_assoc(self.body.tys[value], iterable);
        let through = self.through(ty, iterable);
        let expr = match through {
            Some(Through::Range(int, limits)) => {
                self.count(value, int, limits, pattern, body, node)
            }
            Some(Through::Items { elem, borrow }) => {
                self.positions(value, elem, borrow, pattern, body, node)
            }
            Some(Through::Iterator) => self.iterate(value, pattern, body, node),
            Some(Through::IntoIterator) => {
                let ty = self.ty(value);
                match self.lang_method(LangItem::IntoIterator, "into_iter", LangUse::Operator, node)
                {
                    Ok(into_iter) => {
                        let value = self.lang_call(into_iter, &[Arg::Ty(ty)], &[value], node);
                        self.iterate(value, pattern, body, node)
                    }
                    Err(_) => self.unlooped(pattern, body, node),
                }
            }
            Some(Through::Unmade) => self.never_looped(value, pattern, body, node),
            None => self.unlooped(pattern, body, node),
        };
        self.names.leave(scope);
        expr
    }

    /// How a `for` loop goes through a value of `ty`, written at `iterable`: `None` where it
    /// goes through none, which is reported.
    fn through(&mut self, ty: TyId, iterable: NodeId) -> Option<Through> {
        match self.kind(ty) {
            TyKind::Error => return None,
            TyKind::Never => return Some(Through::Unmade),
            TyKind::Adt { def, args }
                if let Some(limits) = self.limits_of(def)
                    && let [Arg::Ty(bound)] = self.names.program.types.args[args] =>
            {
                let bound = self.resolved(bound);
                match self.kind(bound) {
                    TyKind::Int(int) => return Some(Through::Range(int, limits)),
                    // A literal with no type is reported, and so is an error.
                    TyKind::Infer(_) | TyKind::Error => return None,
                    TyKind::Never => return Some(Through::Unmade),
                    _ => {}
                }
            }
            TyKind::Ref {
                mutability,
                pointee,
            } => {
                if let TyKind::Array { elem, .. } | TyKind::Slice(elem) = self.kind(pointee) {
                    let borrow = match mutability {
                        Mutability::Shared => Borrow::Shared,
                        Mutability::Mutable => Borrow::Mutable,
                    };
                    return Some(Through::Items { elem, borrow });
                }
            }
            _ => {}
        }
        let implements = |checker: &mut Self, item: LangItem| {
            let Some(def) = checker.names.program.lang.get(item) else {
                return false;
            };
            let args = checker.names.program.types.args.intern(&[Arg::Ty(ty)]);
            let env = checker.names.env();
            checker
                .names
                .program
                .solve(TraitRef { def, args }, env)
                .is_ok()
        };
        if implements(self, LangItem::Iterator) {
            return Some(Through::Iterator);
        }
        if implements(self, LangItem::IntoIterator) {
            return Some(Through::IntoIterator);
        }
        if self.is_open_assoc(ty) {
            self.not_known(ty, iterable);
            return None;
        }
        let at = self.names.at(iterable);
        self.names
            .error(SemaError::Check(CheckError::NotIterable { ty, at }));
        None
    }

    /// Which of the library's ranges `def` is.
    fn limits_of(&self, def: DefId) -> Option<RangeLimits> {
        match self.names.program.lang.item_of(def)? {
            LangItem::Range => Some(RangeLimits::HalfOpen),
            LangItem::RangeInclusive => Some(RangeLimits::Closed),
            _ => None,
        }
    }

    /// A binding the loop keeps, named at its `for`, which starts as `value`.
    fn loop_binding(&mut self, value: ExprId, mutability: Mutability, node: NodeId) -> BindingId {
        let ty = self.ty(value);
        self.declare(self.names.first_token(node), ty, mutability)
    }

    /// The block of `stmts` with no value.
    fn statements(&mut self, stmts: &[ExprId], node: NodeId) -> ExprId {
        let mark = self.walk.stack.len();
        self.walk.stack.extend_from_slice(stmts);
        let stmts = self.take_list(mark);
        self.push(Expr::Block { stmts, tail: None }, self.unit, node)
    }

    /// A range of integers of the type `int`, `value`: `match value { mut r => while
    /// r.start < r.end { let pattern = r.start; r.start += 1; body } }`.
    /// `start` is below `end` where it is added to, so the sum fits; it steps before the body,
    /// so a `continue` steps too.
    ///
    /// One that holds its end asks for it before it adds, as the sum may not fit: `match value {
    /// mut r => { let mut more = r.start <= r.end; while more { let pattern = r.start; more =
    /// r.start < r.end; if more { r.start += 1 } body } } }`.
    fn count(
        &mut self,
        value: ExprId,
        int: IntType,
        limits: RangeLimits,
        pattern: NodeId,
        body: NodeId,
        node: NodeId,
    ) -> ExprId {
        let int_ty = self.names.intern(TyKind::Int(int));
        let range = self.loop_binding(value, Mutability::Mutable, node);
        let range_ty = self.ty(value);
        let field = |checker: &mut Self, field: u32| {
            let base = checker.push(Expr::Binding(range), range_ty, node);
            checker.push(Expr::Field { base, field }, int_ty, node)
        };
        let compared = |checker: &mut Self, op: BinOp| {
            let [lhs, rhs] = [0, 1].map(|nth| field(checker, nth));
            checker.push(Expr::Binary { op, lhs, rhs }, checker.bool, node)
        };
        let (start, more) = match limits {
            RangeLimits::HalfOpen => (None, None),
            RangeLimits::Closed => {
                let value = compared(self, BinOp::Le);
                let more = self.loop_binding(value, Mutability::Mutable, node);
                let pat = self.push_pat(Pat::Binding(more), self.bool, node);
                let start = self.push(Expr::Let { pat, value }, self.unit, node);
                (Some(start), Some(more))
            }
        };
        let is_more = |checker: &mut Self, more: BindingId| {
            checker.push(Expr::Binding(more), checker.bool, node)
        };
        let cond = match more {
            None => compared(self, BinOp::Lt),
            Some(more) => is_more(self, more),
        };
        let scope = self.names.locals_mark();
        let item = field(self, 0);
        let item_ty = self.ty(item);
        let item = self.let_apart(pattern, item, item_ty, node);
        let asked = more.map(|more| {
            let place = is_more(self, more);
            let value = compared(self, BinOp::Lt);
            let expr = Expr::Assign {
                op: None,
                place,
                value,
            };
            self.push(expr, self.unit, node)
        });
        let place = field(self, 0);
        // `i1` holds -1 and 0 alone: it steps by taking -1.
        let (op, one) = match Value::int(int, 1, false) {
            Some(one) => (BinOp::Add, one),
            None => (
                BinOp::Sub,
                Value::int(int, 1, true).expect("a type that does not hold 1 holds -1"),
            ),
        };
        let one = self.constant(one, int_ty, node);
        let step = Expr::Assign {
            op: Some(op),
            place,
            value: one,
        };
        let mut step = self.push(step, self.unit, node);
        if let Some(more) = more {
            let cond = is_more(self, more);
            let then = self.statements(&[step], node);
            let expr = Expr::If {
                cond,
                then,
                otherwise: None,
            };
            step = self.push(expr, self.unit, node);
        }
        let (body, _) = self.loop_body(body);
        self.names.leave(scope);
        let body = match asked {
            None => self.statements(&[item, step, body], node),
            Some(asked) => self.statements(&[item, asked, step, body], node),
        };
        let mut each = self.push(Expr::While { cond, body }, self.unit, node);
        if let Some(start) = start {
            each = self.statements(&[start, each], node);
        }
        self.held(value, range, each, node)
    }

    /// The values of the array or the slice that `value` refers to, each lent as `borrow`
    /// says: `match value { a => { let mut i = 0; while i < len(*a) { let pattern =
    /// &(*a)[i]; i += 1; body } } }`, which steps before the body, so a `continue` steps too.
    fn positions(
        &mut self,
        value: ExprId,
        elem: TyId,
        borrow: Borrow,
        pattern: NodeId,
        body: NodeId,
        node: NodeId,
    ) -> ExprId {
        let reference_ty = self.ty(value);
        let usize = self.names.intern(TyKind::Int(IntType::Usize));
        let items = self.loop_binding(value, Mutability::Shared, node);
        let zero = Value::int(IntType::Usize, 0, false).expect("a `usize` holds 0");
        let zero = self.constant(zero, usize, node);
        let position = self.loop_binding(zero, Mutability::Mutable, node);
        let pat = self.push_pat(Pat::Binding(position), usize, node);
        let start = self.push(Expr::Let { pat, value: zero }, self.unit, node);
        let TyKind::Ref { pointee, .. } = self.kind(reference_ty) else {
            unreachable!("a `for` takes a reference to an array or a slice by position");
        };
        let deref = |checker: &mut Self| {
            let reference = checker.push(Expr::Binding(items), reference_ty, node);
            checker.push(Expr::Deref(reference), pointee, node)
        };
        let at = self.push(Expr::Binding(position), usize, node);
        let of = deref(self);
        let len = self.push(Expr::Len(of), usize, node);
        let cond = Expr::Binary {
            op: BinOp::Lt,
            lhs: at,
            rhs: len,
        };
        let cond = self.push(cond, self.bool, node);
        let scope = self.names.locals_mark();
        let base = deref(self);
        let index = self.push(Expr::Binding(position), usize, node);
        let place = self.push(Expr::Index { base, index }, elem, node);
        let mutability = match borrow {
            Borrow::Shared => Mutability::Shared,
            Borrow::Mutable | Borrow::TwoPhase => Mutability::Mutable,
        };
        let item_ty = self.names.intern(TyKind::Ref {
            mutability,
            pointee: elem,
        });
        let item = self.push(Expr::Ref { borrow, place }, item_ty, node);
        let item_ty = self.ty(item);
        let item = self.let_apart(pattern, item, item_ty, node);
        let place = self.push(Expr::Binding(position), usize, node);
        let one = Value::int(IntType::Usize, 1, false).expect("a `usize` holds 1");
        let one = self.constant(one, usize, node);
        let step = Expr::Assign {
            op: Some(BinOp::Add),
            place,
            value: one,
        };
        let step = self.push(step, self.unit, node);
        let (body, _) = self.loop_body(body);
        self.names.leave(scope);
        let body = self.statements(&[item, step, body], node);
        let each = self.push(Expr::While { cond, body }, self.unit, node);
        let each = self.statements(&[start, each], node);
        self.held(value, items, each, node)
    }

    /// A loop whose value it goes through no way, which is reported: its pattern and its
    /// body are checked for what else is wrong.
    fn unlooped(&mut self, pattern: NodeId, body: NodeId, node: NodeId) -> ExprId {
        self.pattern_top(pattern, Part::given(self.error));
        self.loop_body(body);
        self.error_expr(node)
    }

    /// A value that is never made: `match value { it => while true { let pattern = it; body } }`,
    /// the pattern held to a `Never`.
    fn never_looped(
        &mut self,
        value: ExprId,
        pattern: NodeId,
        body: NodeId,
        node: NodeId,
    ) -> ExprId {
        let held = self.loop_binding(value, Mutability::Shared, node);
        let cond = self.constant(Value::Bool(true), self.bool, node);
        let scope = self.names.locals_mark();
        let value_ty = self.ty(value);
        let mut item = self.push(Expr::Binding(held), value_ty, node);
        if value_ty != self.never {
            let start = Expr::Field {
                base: item,
                field: 0,
            };
            item = self.push(start, self.never, node);
        }
        let item = self.let_apart(pattern, item, self.never, node);
        let (body, _) = self.loop_body(body);
        self.names.leave(scope);
        let body = self.statements(&[item, body], node);
        let each = self.push(Expr::While { cond, body }, self.unit, node);
        self.held(value, held, each, node)
    }

    /// A value whose type implements `Iterator`: `match value { mut it => loop { match
    /// Iterator.next(&mut it) { Some(pattern) => body, None => break } } }`.
    fn iterate(&mut self, value: ExprId, pattern: NodeId, body: NodeId, node: NodeId) -> ExprId {
        let iterator_ty = self.ty(value);
        let Ok(next) = self.lang_method(LangItem::Iterator, "next", LangUse::Operator, node) else {
            return self.unlooped(pattern, body, node);
        };
        let iterator = self.loop_binding(value, Mutability::Mutable, node);
        let place = self.push(Expr::Binding(iterator), iterator_ty, node);
        let reference_ty = self.names.intern(TyKind::Ref {
            mutability: Mutability::Mutable,
            pointee: iterator_ty,
        });
        let borrow = Borrow::Mutable;
        let reference = self.push(Expr::Ref { borrow, place }, reference_ty, node);
        let call = self.lang_call(next, &[Arg::Ty(iterator_ty)], &[reference], node);
        let call_ty = self.ty(call);
        let option = self
            .fallible(call_ty)
            .filter(|option| option.item == LangItem::Option);
        let Some(option) = option else {
            // What is wrong with the type's `Item` is reported.
            return self.unlooped(pattern, body, node);
        };
        let scope = self.names.locals_mark();
        let held = self.pattern_top(pattern, Part::given(option.value));
        self.body.matched.push(Matched::Pat(held));
        let present = self.variant_pat(option, PRESENT, Some(held), node);
        let (body, _) = self.loop_body(body);
        self.names.leave(scope);
        let absent = self.variant_pat(option, ABSENT, None, node);
        let scrutinee = self.scrutinee(call, &[present, absent]);
        let present = self.arm_of(present, body, node);
        let stop = self.push(Expr::Break, self.never, node);
        let absent = self.arm_of(absent, stop, node);
        let each = self.match_of(scrutinee, &[present, absent], self.unit, node);
        let each = self.push(Expr::Loop { body: each }, self.unit, node);
        self.held(value, iterator, each, node)
    }
}
