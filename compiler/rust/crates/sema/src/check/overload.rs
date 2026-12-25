//! Operators on a type of the program: each the call of the function of the library's trait
//! that the operator stands for, its lang item. A number's, a `char`'s and a `bool`'s stay the compiler's.

use syntax::{Mutability, Node, NodeId};

use crate::check::body_tables::Lending;
use crate::check::{Change, Checker, Expect};
use crate::hir::{Borrow, Expr, ExprId};
use crate::program::def::{DefId, Parent};
use crate::program::error::SemaError;
use crate::program::error::lang_error::{LangError, LangUse};
use crate::program::lang::LangItem;
use crate::program::lang_operator::LangOperator;
use crate::program::reported::Reported;
use crate::program::trait_ref::TraitRef;
use crate::program::ty::{Arg, TyId, TyKind, VarKind};
use crate::value::bin_op::BinOp;

/// A place that a call the compiler wrote lends as `&mut`, and what of it.
#[derive(Debug)]
pub(super) struct Lent {
    pub(super) place: ExprId,
    pub(super) of: Lending,
}

impl Checker<'_> {
    /// Whether an operator on a value of the type is the compiler's: a number's, a `char`'s, a `bool`'s,
    /// a number literal's whose type is not known yet, and one reported or never reached.
    pub(super) fn is_builtin_operand(&self, ty: TyId) -> bool {
        match self.kind(ty) {
            TyKind::Int(_)
            | TyKind::Float(_)
            | TyKind::Bool
            | TyKind::Char
            | TyKind::Never
            | TyKind::Error => true,
            TyKind::Infer(var) => var.kind != VarKind::Any,
            _ => false,
        }
    }

    /// `a == b` or `a + b` where `left`, `a`, is of a type of the program, and `rhs` not checked
    /// yet: a comparison borrows both operands, of one type, and any other operator takes
    /// them as arguments, as `DESIGN.md` says.
    pub(super) fn binary_trait(
        &mut self,
        op: BinOp,
        left: ExprId,
        rhs: NodeId,
        node: NodeId,
    ) -> ExprId {
        let left_ty = self.ty(left);
        let def = self.operator_method(LangOperator::Binary(op), node);
        let Ok(def) = def else {
            self.place(rhs, Expect::None);
            return self.error_expr(node);
        };
        if op.is_comparison() {
            let right = self.place(rhs, Expect::Type(left_ty));
            let operands = [self.borrowed(left), self.borrowed(right)];
            return self.lang_call(def, &[Arg::Ty(left_ty)], &operands, node);
        }
        let hint = self.rhs_hint(def, left_ty, |_| true);
        let right = self.place(rhs, hint);
        self.binary_call(def, left, right, node)
    }

    /// The function of the trait of `operator` that an impl gives the types `left`, a
    /// number's, and `right`, another's: `f32 * Vec2` is `Mul[Vec2]`'s of `f32`. `None` where
    /// no impl fits, as the operator is then the number's own.
    pub(super) fn mixed_operator(
        &mut self,
        operator: LangOperator,
        left: TyId,
        right: TyId,
    ) -> Option<DefId> {
        let (left, right) = (self.resolved(left), self.resolved(right));
        if self.is_builtin_operand(right)
            || matches!(self.kind(right), TyKind::Infer(_))
            || !matches!(self.kind(left), TyKind::Int(_) | TyKind::Float(_))
        {
            return None;
        }
        let (item, method) = operator.method()?;
        let function = self.lang_function(item, method)?;
        let program = &mut *self.names.program;
        let def = program.lang.get(item)?;
        // A comparison is of one type.
        if program.generics[def].len() != 2 {
            return None;
        }
        let args = program.types.args.intern(&[Arg::Ty(left), Arg::Ty(right)]);
        let env = self.names.env();
        let found = self.names.program.solve(TraitRef { def, args }, env);
        found.is_ok().then_some(function)
    }

    /// The call of `def`, a binary operator's function that is no comparison's, on two
    /// operands, each taken as an argument.
    pub(super) fn binary_call(
        &mut self,
        def: DefId,
        left: ExprId,
        right: ExprId,
        node: NodeId,
    ) -> ExprId {
        let (left_ty, right_ty) = (self.ty(left), self.ty(right));
        let operands = [
            self.given(left, Expect::Type(left_ty), Borrow::TwoPhase),
            self.given(right, Expect::Type(right_ty), Borrow::TwoPhase),
        ];
        let args = [Arg::Ty(left_ty), Arg::Ty(right_ty)];
        self.lang_call(def, &args, &operands, node)
    }

    /// `-a` or `!a` where `value`, `a`, is of a type of the program: the call of the function
    /// of the operator's trait, which takes it.
    pub(super) fn unary_trait(
        &mut self,
        operator: LangOperator,
        value: ExprId,
        node: NodeId,
    ) -> ExprId {
        let Ok(def) = self.operator_method(operator, node) else {
            return self.error_expr(node);
        };
        let ty = self.ty(value);
        let operand = self.given(value, Expect::Type(ty), Borrow::TwoPhase);
        self.lang_call(def, &[Arg::Ty(ty)], &[operand], node)
    }

    /// `a += b` where `place`, `a`, is of a type of the program: the call of the assign
    /// trait's function, which lends `a` as `&mut` and takes `b`. A type with `+` alone has
    /// no `+=`.
    pub(super) fn assign_trait(
        &mut self,
        op: BinOp,
        place: ExprId,
        rhs: NodeId,
        node: NodeId,
    ) -> ExprId {
        let ty = self.ty(place);
        let def = self.operator_method(LangOperator::Assign(op), node);
        let Ok(def) = def else {
            self.place(rhs, Expect::None);
            return self.error_expr(node);
        };
        let hint = self.rhs_hint(def, ty, |_| true);
        let value = self.argument(rhs, hint);
        self.assign_call(def, place, value, node)
    }

    /// The call of `def`, an assign operator's function, which lends `place` and takes
    /// `value`, given to it.
    pub(super) fn assign_call(
        &mut self,
        def: DefId,
        place: ExprId,
        value: ExprId,
        node: NodeId,
    ) -> ExprId {
        let ty = self.ty(place);
        self.changeable(place, Change::Borrow);
        let lent = self.names.reference(Mutability::Mutable, ty);
        let lent = self.push(
            Expr::Ref {
                borrow: Borrow::TwoPhase,
                place,
            },
            lent,
            self.node(place),
        );
        let args = [Arg::Ty(ty), Arg::Ty(self.ty(value))];
        self.lang_call(def, &args, &[lent, value], node)
    }

    /// `s[i]` where `base`, `s`, is of a type of the program: what `Index.index(&s, i)`
    /// refers to, which [`changeable`](Self::changeable) turns into `IndexMut.index_mut`'s
    /// where the place is changed.
    pub(super) fn index_trait(&mut self, base: ExprId, arg: NodeId, node: NodeId) -> ExprId {
        let Ok(def) = self.lang_method(LangItem::Index, "index", LangUse::Operator, node) else {
            // An end of a range may be left out here, and it is no value without its `Index`.
            if !matches!(self.names.node(arg), Node::Range { .. }) {
                self.place(arg, Expect::None);
            }
            return self.error_expr(node);
        };
        let ty = self.ty(base);
        let index = self.index_value(def, ty, arg);
        let args = [Arg::Ty(ty), Arg::Ty(self.ty(index))];
        let lent = self.borrowed(base);
        let call = self.lang_call(def, &args, &[lent, index], node);
        self.body.lendings.insert(call, Lending::Index);
        let ty = self.ty(call);
        match self.kind(ty) {
            TyKind::Ref { pointee, .. } => self.push(Expr::Deref(call), pointee, node),
            // What is wrong with the library's `Index` is reported.
            _ => self.error_expr(node),
        }
    }

    /// What stands in the brackets after a value of `ty`, whose `Index.index` is `method`: a range
    /// of the library's, or any other value.
    fn index_value(&mut self, method: DefId, ty: TyId, arg: NodeId) -> ExprId {
        if let Node::Range { start, end, limits } = self.names.node(arg) {
            let item = Self::range_item(end.map(|_| limits));
            let hint = self.rhs_hint(method, ty, |found| found == Some(item));
            return self.range_index(start, end, limits, arg, hint);
        }
        let hint = self.rhs_hint(method, ty, |found| found.is_none());
        let index = self.infer_expr(arg, hint);
        let index = self.given(index, hint, Borrow::TwoPhase);
        // A range that has a name is one still.
        let found = self.ty(index);
        if self.range_of(found).is_some() {
            index
        } else {
            self.held_to(index, hint)
        }
    }

    /// Turns the call of `Index.index` or `box_get` that `call` is, one the compiler wrote, into
    /// one of `IndexMut.index_mut` or `box_get_mut`, which lends what it indexes, or the `Box`, as
    /// `&mut`, and returns that place; `None` where `call` is no such call, or lends so already.
    pub(super) fn lent_mut(&mut self, call: ExprId) -> Option<Lent> {
        let of = *self.body.lendings.get(&call)?;
        let Expr::Call { generics, args, .. } = self.body.exprs[call] else {
            unreachable!("the compiler wrote a call");
        };
        let ty = self.ty(call);
        if let TyKind::Ref {
            mutability: Mutability::Mutable,
            ..
        } = self.kind(ty)
        {
            return None;
        }
        let Expr::Ref { place, .. } = self.body.exprs[self.body.lists[args][0]] else {
            unreachable!("what is indexed, or the `Box`, is lent to the call");
        };
        let lent = self.body.lists[args][0];
        let node = self.node(call);
        let def = match of {
            Lending::Box => {
                let at = self.names.at(node);
                self.names.lang_def(LangItem::BoxGetMut, LangUse::Box, at)
            }
            Lending::Index => {
                self.lang_method(LangItem::IndexMut, "index_mut", LangUse::Operator, node)
            }
        };
        let Ok(def) = def else {
            return Some(Lent { place, of });
        };
        let Ok(signature) = self.names.signature(def) else {
            return Some(Lent { place, of });
        };
        let ty = self.ty(place);
        self.body.exprs[lent] = Expr::Ref {
            borrow: Borrow::TwoPhase,
            place,
        };
        self.body.tys[lent] = self.names.reference(Mutability::Mutable, ty);
        self.body.exprs[call] = Expr::Call {
            callee: def,
            generics,
            args,
        };
        self.body.tys[call] = self.declared(signature.ret, generics);
        self.oblige(def, generics, node);
        Some(Lent { place, of })
    }

    /// What the operand after `Self` takes where the program has one impl for `ty` of the
    /// trait of `method` that states that parameter as a type `fits`, by which of the library's
    /// ranges it is, takes: so `grid[0]` indexes by the `usize` of `Index[usize]`, as Rust infers
    /// a trait's parameter from its one impl. In an impl for a generic type that is so where it takes
    /// what `Self` is. Else nothing: a literal is told its type by something else.
    fn rhs_hint(&self, method: DefId, ty: TyId, fits: impl Fn(Option<LangItem>) -> bool) -> Expect {
        let program = &*self.names.program;
        let Parent::Trait(trait_def) = program.defs[method].parent else {
            unreachable!("an operator calls a trait's function");
        };
        if matches!(self.kind(ty), TyKind::Param(_) | TyKind::Assoc(_)) {
            return Expect::None;
        }
        let mut found = program
            .impls_of(trait_def)
            .filter(|&(block, _)| program.fits_impl_self(block, ty))
            .map(|(_, header)| (header, program.types.args[header.args].get(1).copied()))
            .filter(|&(_, stated)| match stated {
                Some(Arg::Ty(stated)) => fits(self.range_of(stated)),
                _ => true,
            });
        match (found.next(), found.next()) {
            (Some((header, Some(Arg::Ty(stated)))), None) => {
                if program.is_concrete(stated) {
                    Expect::Type(stated)
                } else if stated == program.self_arg(header) {
                    Expect::Type(ty)
                } else {
                    Expect::None
                }
            }
            _ => Expect::None,
        }
    }

    /// `&place`, as an operator lends it.
    pub(super) fn borrowed(&mut self, place: ExprId) -> ExprId {
        let ty = self.ty(place);
        let ty = self.names.reference(Mutability::Shared, ty);
        let expr = Expr::Ref {
            borrow: Borrow::Shared,
            place,
        };
        self.push(expr, ty, self.node(place))
    }

    /// The function `name` of the trait the library marks as `item`, where it is one.
    fn lang_function(&self, item: LangItem, name: &str) -> Option<DefId> {
        let program = &*self.names.program;
        let trait_def = program.lang.get(item)?;
        let symbol = program.symbols.get(name)?;
        program.trait_items.get(&(trait_def, symbol)).copied()
    }

    /// The function of a lang trait that an operator at `node` calls for `operator`.
    fn operator_method(&mut self, operator: LangOperator, node: NodeId) -> Result<DefId, Reported> {
        let (item, method) = operator
            .method()
            .expect("each operator that is written has a trait");
        self.lang_method(item, method, LangUse::Operator, node)
    }

    /// The function `method` of the lang trait `item`, which `by` at `node` calls:
    /// an error where no package declares the trait.
    pub(super) fn lang_method(
        &mut self,
        item: LangItem,
        method: &str,
        by: LangUse,
        node: NodeId,
    ) -> Result<DefId, Reported> {
        if self.names.program.lang.get(item).is_none() {
            let at = self.names.at(node);
            return Err(self
                .names
                .error(SemaError::Lang(LangError::LangMissing { item, by, at })));
        }
        let function = self.lang_function(item, method);
        Ok(function.expect("a lang trait holds the functions the compiler calls"))
    }

    /// The call of `def`, a lang trait's function, with the trait's arguments `args`, of the
    /// expressions `operands` at `node`, each held to its parameter.
    pub(super) fn lang_call(
        &mut self,
        def: DefId,
        args: &[Arg],
        operands: &[ExprId],
        node: NodeId,
    ) -> ExprId {
        let signature = self.names.signature(def);
        let signature = signature.expect("a lang trait's functions are read with no error");
        let params = self.names.program.types.lists[signature.params].to_vec();
        debug_assert_eq!(self.names.program.generics[def].len(), args.len());
        debug_assert_eq!(params.len(), operands.len());
        let instance = self.names.program.types.args.intern(args);
        let mark = self.walk.stack.len();
        for (&operand, param) in operands.iter().zip(params) {
            let param = self.declared(param, instance);
            let operand = self.held_to(operand, Expect::Type(param));
            self.walk.stack.push(operand);
        }
        let args = self.take_list(mark);
        let ty = self.declared(signature.ret, instance);
        self.oblige(def, instance, node);
        let call = Expr::Call {
            callee: def,
            generics: instance,
            args,
        };
        self.push(call, ty, node)
    }
}
