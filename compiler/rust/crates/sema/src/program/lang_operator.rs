use syntax::Signedness;

use crate::program::lang::{LangItem, PieceKind};
use crate::program::ty::TyKind;
use crate::value::bin_op::{BinOp, Operands};

/// A function of a library's trait that the compiler supplies for a number or a `bool`, which
/// has the trait with no impl, as rustc gives a tuple `Clone`. An operator calls most of them,
/// on a type of the program too.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum LangOperator {
    /// `a + b` and `a < b`.
    Binary(BinOp),
    /// `a += b`.
    Assign(BinOp),
    /// `-a`.
    Neg,
    /// `!a`.
    Not,
    /// `Ord.cmp`, which no operator writes: what `<` and `==` say at once.
    Cmp,
    /// `Show.show`, which a `${x}` calls: a value's text, as the library's `show_piece`
    /// writes it.
    Show,
    /// `Parse.parse`, which no operator writes: a number's text read, as the library's
    /// `parse_number` does.
    Parse,
    /// `IntoIterator.into_iter` of what is an `Iterator`: itself.
    IntoIter,
}

impl LangOperator {
    const ALL: [Self; 32] = [
        Self::Binary(BinOp::Add),
        Self::Binary(BinOp::Sub),
        Self::Binary(BinOp::Mul),
        Self::Binary(BinOp::Div),
        Self::Binary(BinOp::Rem),
        Self::Binary(BinOp::BitAnd),
        Self::Binary(BinOp::BitOr),
        Self::Binary(BinOp::BitXor),
        Self::Binary(BinOp::Shl),
        Self::Binary(BinOp::Shr),
        Self::Binary(BinOp::Eq),
        Self::Binary(BinOp::Ne),
        Self::Binary(BinOp::Lt),
        Self::Binary(BinOp::Le),
        Self::Binary(BinOp::Gt),
        Self::Binary(BinOp::Ge),
        Self::Assign(BinOp::Add),
        Self::Assign(BinOp::Sub),
        Self::Assign(BinOp::Mul),
        Self::Assign(BinOp::Div),
        Self::Assign(BinOp::Rem),
        Self::Assign(BinOp::BitAnd),
        Self::Assign(BinOp::BitOr),
        Self::Assign(BinOp::BitXor),
        Self::Assign(BinOp::Shl),
        Self::Assign(BinOp::Shr),
        Self::Neg,
        Self::Not,
        Self::Cmp,
        Self::Show,
        Self::Parse,
        Self::IntoIter,
    ];

    /// The trait and the name of its function, where the operator has one.
    pub(crate) const fn method(self) -> Option<(LangItem, &'static str)> {
        Some(match self {
            Self::Binary(BinOp::Add) => (LangItem::Add, "add"),
            Self::Binary(BinOp::Sub) => (LangItem::Sub, "sub"),
            Self::Binary(BinOp::Mul) => (LangItem::Mul, "mul"),
            Self::Binary(BinOp::Div) => (LangItem::Div, "div"),
            Self::Binary(BinOp::Rem) => (LangItem::Rem, "rem"),
            Self::Binary(BinOp::BitAnd) => (LangItem::BitAnd, "bit_and"),
            Self::Binary(BinOp::BitOr) => (LangItem::BitOr, "bit_or"),
            Self::Binary(BinOp::BitXor) => (LangItem::BitXor, "bit_xor"),
            Self::Binary(BinOp::Shl) => (LangItem::Shl, "shl"),
            Self::Binary(BinOp::Shr) => (LangItem::Shr, "shr"),
            Self::Binary(BinOp::Eq) => (LangItem::Eq, "eq"),
            Self::Binary(BinOp::Ne) => (LangItem::Eq, "ne"),
            Self::Binary(BinOp::Lt) => (LangItem::Ord, "lt"),
            Self::Binary(BinOp::Le) => (LangItem::Ord, "le"),
            Self::Binary(BinOp::Gt) => (LangItem::Ord, "gt"),
            Self::Binary(BinOp::Ge) => (LangItem::Ord, "ge"),
            Self::Assign(BinOp::Add) => (LangItem::AddAssign, "add_assign"),
            Self::Assign(BinOp::Sub) => (LangItem::SubAssign, "sub_assign"),
            Self::Assign(BinOp::Mul) => (LangItem::MulAssign, "mul_assign"),
            Self::Assign(BinOp::Div) => (LangItem::DivAssign, "div_assign"),
            Self::Assign(BinOp::Rem) => (LangItem::RemAssign, "rem_assign"),
            Self::Assign(BinOp::BitAnd) => (LangItem::BitAndAssign, "bit_and_assign"),
            Self::Assign(BinOp::BitOr) => (LangItem::BitOrAssign, "bit_or_assign"),
            Self::Assign(BinOp::BitXor) => (LangItem::BitXorAssign, "bit_xor_assign"),
            Self::Assign(BinOp::Shl) => (LangItem::ShlAssign, "shl_assign"),
            Self::Assign(BinOp::Shr) => (LangItem::ShrAssign, "shr_assign"),
            Self::Neg => (LangItem::Neg, "neg"),
            Self::Not => (LangItem::Not, "not"),
            Self::Cmp => (LangItem::Ord, "cmp"),
            Self::Show => (LangItem::Show, "show"),
            Self::Parse => (LangItem::Parse, "parse"),
            Self::IntoIter => (LangItem::IntoIterator, "into_iter"),
            Self::Binary(BinOp::AddWrapping | BinOp::SubWrapping | BinOp::MulWrapping)
            | Self::Assign(_) => return None,
        })
    }

    /// The operator whose function is `name` of the trait `item`.
    pub(crate) fn find(item: LangItem, name: &str) -> Option<Self> {
        Self::ALL
            .into_iter()
            .find(|operator| operator.method() == Some((item, name)))
    }

    /// Whether `item` is the trait of an operator, which a number has with no impl, or
    /// `IntoIterator`, which an iterator has so.
    pub(crate) fn is_trait(item: LangItem) -> bool {
        Self::ALL.into_iter().any(|operator| operator.is_of(item))
    }

    /// Whether the compiler gives a type of the kind `ty` the trait `item`: that of each
    /// operator the type has, but `Ord` for a float, as a NaN stands nowhere in an order.
    /// Rust has it so of [`Ord`](https://doc.rust-lang.org/core/cmp/trait.Ord.html).
    pub(crate) fn is_builtin(item: LangItem, ty: TyKind) -> bool {
        Self::ALL
            .into_iter()
            .any(|operator| operator.is_of(item) && operator.takes(ty))
    }

    fn is_of(self, item: LangItem) -> bool {
        self.method().is_some_and(|(of, _)| of == item)
    }

    fn takes(self, ty: TyKind) -> bool {
        match (self, ty) {
            (Self::Show, _) => PieceKind::of(ty).is_some(),
            (Self::Cmp, _) => matches!(ty, TyKind::Int(_) | TyKind::Char),
            (Self::Parse, _) => matches!(ty, TyKind::Int(_) | TyKind::Float(_)),
            // Which types are iterators, impls say: `Program::is_iterator`.
            (Self::IntoIter, _) => false,
            (Self::Neg, TyKind::Int(int)) => int.signedness() == Signedness::Signed,
            (Self::Neg, _) => matches!(ty, TyKind::Float(_)),
            (Self::Not, _) => matches!(ty, TyKind::Int(_) | TyKind::Bool),
            (Self::Binary(op), TyKind::Float(_)) if self.is_of(LangItem::Ord) => {
                debug_assert!(op.is_comparison());
                false
            }
            (Self::Binary(op) | Self::Assign(op), _) => match op.operands() {
                Operands::Numbers => matches!(ty, TyKind::Int(_) | TyKind::Float(_)),
                Operands::Integers => matches!(ty, TyKind::Int(_)),
                Operands::Ordered => {
                    matches!(ty, TyKind::Int(_) | TyKind::Float(_) | TyKind::Char)
                }
                Operands::Equal => matches!(
                    ty,
                    TyKind::Int(_) | TyKind::Float(_) | TyKind::Char | TyKind::Bool
                ),
            },
        }
    }
}

#[cfg(test)]
mod tests {
    use syntax::{FloatType, IntType};

    use super::*;

    #[test]
    fn a_builtin_type_has_the_trait_of_each_operator_it_has() {
        let kinds = [
            TyKind::Int(IntType::Usize),
            TyKind::Int(IntType::Isize),
            TyKind::Float(FloatType::F32),
            TyKind::Bool,
            TyKind::Char,
            TyKind::Unit,
        ];
        let numbers = [true, true, true, false, false, false];
        let integers = [true, true, false, false, false, false];
        let cases = [
            (LangItem::Eq, [true, true, true, true, true, false]),
            (LangItem::Ord, [true, true, false, false, true, false]),
            (LangItem::Add, numbers),
            (LangItem::Sub, numbers),
            (LangItem::Mul, numbers),
            (LangItem::Div, numbers),
            (LangItem::Rem, integers),
            (LangItem::Neg, [false, true, true, false, false, false]),
            (LangItem::AddAssign, numbers),
            (LangItem::SubAssign, numbers),
            (LangItem::MulAssign, numbers),
            (LangItem::DivAssign, numbers),
            (LangItem::RemAssign, integers),
            (LangItem::BitAnd, integers),
            (LangItem::ShrAssign, integers),
            (LangItem::Not, [true, true, false, true, false, false]),
            (LangItem::Show, [true, true, true, true, true, false]),
            (LangItem::Parse, numbers),
            (LangItem::Copy, [false; 6]),
            (LangItem::Index, [false; 6]),
        ];
        for (item, expected) in cases {
            let found = kinds.map(|kind| LangOperator::is_builtin(item, kind));
            assert_eq!(found, expected, "{item:?}");
        }
    }

    #[test]
    fn an_operator_is_found_by_its_function() {
        for operator in LangOperator::ALL {
            let (item, name) = operator.method().unwrap();
            assert_eq!(LangOperator::find(item, name), Some(operator));
            assert!(item.items().iter().any(|declared| declared.name == name));
        }
        assert_eq!(LangOperator::find(LangItem::Ord, "eq"), None);
        assert_eq!(LangOperator::Binary(BinOp::AddWrapping).method(), None);
        assert_eq!(LangOperator::Assign(BinOp::Eq).method(), None);
    }
}
