use hyperion_syntax::BinaryOp;

use crate::hir::{BinOp, LogicOp};

/// What a binary operator of the syntax is to the checker.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Operator {
    Value(BinOp),
    Logic(LogicOp),
    /// `=`, or `op=` with its operator.
    Assign(Option<BinOp>),
    /// `..` and `..=`
    Range,
}

/// The types an operator takes: both operands have one type, and it is one of these.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Operands {
    /// Integers and floats.
    Numbers,
    Integers,
    /// Numbers and `bool`.
    Equal,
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
            B::Range | B::RangeInclusive => Self::Range,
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

impl BinOp {
    pub(super) const fn operands(self) -> Operands {
        match self {
            Self::Mul
            | Self::Div
            | Self::Rem
            | Self::Add
            | Self::Sub
            | Self::Lt
            | Self::Le
            | Self::Gt
            | Self::Ge => Operands::Numbers,
            Self::Shl | Self::Shr | Self::BitAnd | Self::BitXor | Self::BitOr => Operands::Integers,
            Self::Eq | Self::Ne => Operands::Equal,
        }
    }

    /// Whether the result is a `bool` and not of the operands' type.
    pub(super) const fn is_comparison(self) -> bool {
        matches!(
            self,
            Self::Eq | Self::Ne | Self::Lt | Self::Le | Self::Gt | Self::Ge
        )
    }
}
