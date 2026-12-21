use hype_syntax::BinaryOp;

use crate::hir::LogicOp;
use crate::value::bin_op::BinOp;

/// What a binary operator of the syntax is to the checker.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Operator {
    Value(BinOp),
    Logic(LogicOp),
    /// `=`, or `op=` with its operator.
    Assign(Option<BinOp>),
    /// `..`
    Range,
    /// `..=`
    RangeInclusive,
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
            B::Range => Self::Range,
            B::RangeInclusive => Self::RangeInclusive,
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
