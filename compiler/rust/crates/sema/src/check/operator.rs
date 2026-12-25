use syntax::{BinaryOp, Mutability, Node, NodeId, Signedness, UnaryOp};

use crate::check::{Change, Checker, Expect};
use crate::hir::{Borrow, Expr, ExprId, LogicOp};
use crate::program::error::SemaError;
use crate::program::error::check_error::CheckError;
use crate::program::error::place_error::PlaceError;
use crate::program::lang_operator::LangOperator;
use crate::program::ty::{TyId, TyKind, VarKind};
use crate::value::bin_op::{BinOp, Operands};
use crate::value::un_op::UnOp;

/// What a binary operator of the syntax is to the checker.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Operator {
    Value(BinOp),
    Logic(LogicOp),
    /// `=`, or `op=` with its operator.
    Assign(Option<BinOp>),
}

impl From<BinaryOp> for Operator {
    fn from(op: BinaryOp) -> Self {
        use BinaryOp as B;
        match op {
            B::Mul => Self::Value(BinOp::Mul),
            B::Div => Self::Value(BinOp::Div),
            B::Rem => Self::Value(BinOp::Rem),
            B::Add => Self::Value(BinOp::Add),
            B::Sub => Self::Value(BinOp::Sub),
            B::Shl => Self::Value(BinOp::Shl),
            B::Shr => Self::Value(BinOp::Shr),
            B::BitAnd => Self::Value(BinOp::BitAnd),
            B::BitXor => Self::Value(BinOp::BitXor),
            B::BitOr => Self::Value(BinOp::BitOr),
            B::Eq => Self::Value(BinOp::Eq),
            B::Ne => Self::Value(BinOp::Ne),
            B::Lt => Self::Value(BinOp::Lt),
            B::Le => Self::Value(BinOp::Le),
            B::Gt => Self::Value(BinOp::Gt),
            B::Ge => Self::Value(BinOp::Ge),
            B::And => Self::Logic(LogicOp::And),
            B::Or => Self::Logic(LogicOp::Or),
            B::Assign => Self::Assign(None),
            B::AddAssign => Self::Assign(Some(BinOp::Add)),
            B::SubAssign => Self::Assign(Some(BinOp::Sub)),
            B::MulAssign => Self::Assign(Some(BinOp::Mul)),
            B::DivAssign => Self::Assign(Some(BinOp::Div)),
            B::RemAssign => Self::Assign(Some(BinOp::Rem)),
            B::BitAndAssign => Self::Assign(Some(BinOp::BitAnd)),
            B::BitOrAssign => Self::Assign(Some(BinOp::BitOr)),
            B::BitXorAssign => Self::Assign(Some(BinOp::BitXor)),
            B::ShlAssign => Self::Assign(Some(BinOp::Shl)),
            B::ShrAssign => Self::Assign(Some(BinOp::Shr)),
        }
    }
}

impl Checker<'_> {
    pub(super) fn unary(
        &mut self,
        op: UnaryOp,
        operand: NodeId,
        node: NodeId,
        expect: Expect,
    ) -> ExprId {
        let op = match op {
            // A `-` written before a number is the number's own: `-128_i8` fits.
            UnaryOp::Neg if matches!(self.names.node(operand), Node::Int | Node::Float) => {
                return self.literal(node, operand, true, expect);
            }
            UnaryOp::Neg => UnOp::Neg,
            UnaryOp::Not => UnOp::Not,
            UnaryOp::Ref => return self.reference(Mutability::Shared, operand, node, expect),
            UnaryOp::RefMut => return self.reference(Mutability::Mutable, operand, node, expect),
            UnaryOp::Deref => return self.deref(operand, node),
            UnaryOp::DerefMut => {
                let at = self.names.at(node);
                self.names
                    .error(SemaError::Check(CheckError::PointerOf { at }));
                return self.error_expr(node);
            }
        };
        let hint = self.operand_hint(expect);
        let value = self.infer_expr(operand, hint);
        let operator = match op {
            UnOp::Neg => LangOperator::Neg,
            _ => LangOperator::Not,
        };
        let item = operator.method().map(|(item, _)| item);
        let ty = self.known_for(self.body.tys[value], item, operand);
        if !self.is_builtin_operand(ty) {
            return self.unary_trait(operator, value, node);
        }
        let value = self.held_to(value, hint);
        let mut ty = self.ty(value);
        let is_taken = match (op, self.kind(ty)) {
            (_, TyKind::Never | TyKind::Error)
            | (UnOp::Neg, TyKind::Float(_))
            | (UnOp::Not, TyKind::Bool | TyKind::Int(_)) => true,
            (UnOp::Neg, TyKind::Int(int)) => int.signedness() == Signedness::Signed,
            (UnOp::Neg, TyKind::Infer(_)) => {
                // Whether it has a sign is known when the statement ends.
                self.walk.negations.push(value);
                true
            }
            (UnOp::Not, TyKind::Infer(var)) => var.kind == VarKind::Int,
            _ => false,
        };
        if !is_taken {
            let at = self.names.at(operand);
            self.names
                .error(SemaError::Check(CheckError::Operand { ty, at }));
            ty = self.error;
        }
        self.push(Expr::Unary { op, operand: value }, ty, node)
    }

    pub(super) fn binary(
        &mut self,
        op: BinaryOp,
        lhs: NodeId,
        rhs: NodeId,
        node: NodeId,
        expect: Expect,
    ) -> ExprId {
        match Operator::from(op) {
            Operator::Value(op) => {
                let hint = if op.is_comparison() {
                    Expect::None
                } else {
                    self.operand_hint(expect)
                };
                // An operator reads its operands where they stand: none takes a value that is
                // not copied yet.
                let left = self.infer_expr(lhs, hint);
                let item = LangOperator::Binary(op).method().map(|(item, _)| item);
                let left_ty = self.known_for(self.body.tys[left], item, lhs);
                // A trait's operator gives a type of its own, which the place states nothing of.
                if !self.is_builtin_operand(left_ty) {
                    return self.binary_trait(op, left, rhs, node);
                }
                // The operand beside it states a literal's type.
                let beside = match self.kind(left_ty) {
                    TyKind::Never => hint,
                    _ => Expect::Type(left_ty),
                };
                let right = self.infer_expr(rhs, beside);
                let operator = LangOperator::Binary(op);
                let right_ty = self.ty(right);
                if let Some(def) = self.mixed_operator(operator, left_ty, right_ty) {
                    return self.binary_call(def, left, right, node);
                }
                // The operator is the number's own, whose type the place does state.
                let left = self.held_to(left, hint);
                let left_ty = self.ty(left);
                let beside = match self.kind(left_ty) {
                    TyKind::Never => hint,
                    _ => Expect::Type(left_ty),
                };
                let right = self.held_to(right, beside);
                let ty = match self.kind(left_ty) {
                    TyKind::Never => self.ty(right),
                    _ => self.resolved(left_ty),
                };
                let ty = self.operand(op, ty, lhs);
                let ty = if op.is_comparison() { self.bool } else { ty };
                let expr = Expr::Binary {
                    op,
                    lhs: left,
                    rhs: right,
                };
                self.push(expr, ty, node)
            }
            Operator::Logic(op) => self.logic(op, lhs, rhs, node),
            Operator::Assign(op) => self.assign(op, lhs, rhs, node),
        }
    }

    /// The operands' type where the operator takes it, and the error type where it is
    /// reported for not being taken.
    fn operand(&mut self, op: BinOp, ty: TyId, operand: NodeId) -> TyId {
        let is_taken = match (op.operands(), self.kind(ty)) {
            (_, TyKind::Never | TyKind::Error | TyKind::Int(_))
            | (
                Operands::Numbers | Operands::Ordered | Operands::Equal,
                TyKind::Float(_) | TyKind::Infer(_),
            )
            | (Operands::Ordered | Operands::Equal, TyKind::Char)
            | (Operands::Equal, TyKind::Bool) => true,
            (Operands::Integers, TyKind::Infer(var)) => var.kind == VarKind::Int,
            _ => false,
        };
        if is_taken {
            return ty;
        }
        let at = self.names.at(operand);
        self.names
            .error(SemaError::Check(CheckError::Operand { ty, at }));
        self.error
    }

    fn logic(&mut self, op: LogicOp, lhs: NodeId, rhs: NodeId, node: NodeId) -> ExprId {
        if op == LogicOp::And {
            return self.condition_alone(node);
        }
        let lhs = self.place(lhs, Expect::Type(self.bool));
        let rhs = self.place(rhs, Expect::Type(self.bool));
        self.push(Expr::Logic { op, lhs, rhs }, self.bool, node)
    }

    fn assign(&mut self, op: Option<BinOp>, lhs: NodeId, rhs: NodeId, node: NodeId) -> ExprId {
        let place = self.place(lhs, Expect::None);
        let mut ty = self.ty(place);
        if let Some(op) = op {
            let item = LangOperator::Assign(op).method().map(|(item, _)| item);
            ty = self.known_for(ty, item, lhs);
        }
        if let Some(op) = op
            && !self.is_builtin_operand(ty)
        {
            return self.assign_trait(op, place, rhs, node);
        }
        let value = self.infer_expr(rhs, Expect::Type(ty));
        if let Some(op) = op {
            let operator = LangOperator::Assign(op);
            let value_ty = self.ty(value);
            if let Some(def) = self.mixed_operator(operator, ty, value_ty) {
                let value = self.given(value, Expect::Type(value_ty), Borrow::TwoPhase);
                return self.assign_call(def, place, value, node);
            }
        }
        self.changeable(place, Change::Assign);
        if let Expr::Deref(_) | Expr::Slice { .. } = self.body.exprs[place]
            && self.names.program.is_unsized(ty)
        {
            let at = self.names.at(lhs);
            self.names
                .error(SemaError::Place(PlaceError::UnsizedAssigned { ty, at }));
        }
        if let Some(op) = op {
            ty = self.operand(op, ty, lhs);
        }
        let expect = Expect::Type(ty);
        let value = self.given(value, expect, Borrow::Mutable);
        let value = self.held_to(value, expect);
        self.push(Expr::Assign { op, place, value }, self.unit, node)
    }
}
