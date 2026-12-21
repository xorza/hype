use hype_syntax::{FloatType, IntType};

use crate::value::Value;
use crate::value::int;
use crate::value::panic_kind::PanicKind;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum UnOp {
    Neg,
    /// `!`: of a `bool`, or of every bit of an integer.
    Not,
}

impl UnOp {
    /// The operator on an integer of the type `ty`, as its 64 bits. `-` panics on the one
    /// number whose negative the type does not hold, the smallest.
    pub(crate) fn eval_int(self, ty: IntType, operand: u64) -> Result<u64, PanicKind> {
        match self {
            Self::Neg => int::bits(ty, -int::value(ty, operand)).ok_or(PanicKind::Overflow),
            Self::Not => Ok(int::extend(ty, !operand)),
        }
    }

    /// `-` on a float of the type `ty`, as its bits.
    pub(crate) fn eval_float(self, ty: FloatType, operand: u64) -> u64 {
        match (self, ty) {
            (Self::Neg, FloatType::F32) => u64::from((-Value::f32_of(operand)).to_bits()),
            (Self::Neg, FloatType::F64) => (-f64::from_bits(operand)).to_bits(),
            (Self::Not, _) => unreachable!("`!` takes no float"),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::value::panic_kind::PanicKind::Overflow;

    #[test]
    fn negation_panics_on_the_number_with_no_negative() {
        use UnOp::{Neg, Not};
        let (i63_min, i63_max) = (-(1_i128 << 62), (1_i128 << 62) - 1);
        let (i64_min, i64_max) = (i128::from(i64::MIN), i128::from(i64::MAX));
        let cases = [
            ("i1", Neg, -1, Err(Overflow)),
            ("i1", Neg, 0, Ok(0)),
            ("i1", Not, 0, Ok(-1)),
            ("i1", Not, -1, Ok(0)),
            ("u1", Neg, 1, Err(Overflow)),
            ("u1", Neg, 0, Ok(0)),
            ("u1", Not, 0, Ok(1)),
            ("u1", Not, 1, Ok(0)),
            ("i7", Neg, -64, Err(Overflow)),
            ("i7", Neg, -63, Ok(63)),
            ("i7", Neg, 63, Ok(-63)),
            ("i7", Not, 63, Ok(-64)),
            ("i7", Not, 0, Ok(-1)),
            ("u7", Neg, 1, Err(Overflow)),
            ("u7", Not, 0, Ok(127)),
            ("u7", Not, 127, Ok(0)),
            ("i8", Neg, -128, Err(Overflow)),
            ("i8", Neg, 127, Ok(-127)),
            ("u8", Not, 0, Ok(255)),
            ("i9", Neg, -256, Err(Overflow)),
            ("i9", Neg, 255, Ok(-255)),
            ("i9", Not, 255, Ok(-256)),
            ("u9", Not, 0, Ok(511)),
            ("i63", Neg, i63_min, Err(Overflow)),
            ("i63", Neg, i63_max, Ok(i63_min + 1)),
            ("i63", Not, i63_max, Ok(i63_min)),
            ("u63", Not, 0, Ok((1 << 63) - 1)),
            ("i64", Neg, i64_min, Err(Overflow)),
            ("i64", Neg, i64_max, Ok(i64_min + 1)),
            ("i64", Not, i64_max, Ok(i64_min)),
            ("u64", Neg, 1, Err(Overflow)),
            ("u64", Not, 0, Ok(i128::from(u64::MAX))),
        ];
        for (name, op, operand, expected) in cases {
            let ty = int::named(name);
            let result = op.eval_int(ty, int::bits(ty, operand).unwrap());
            let result = result.map(|bits| int::value(ty, bits));
            assert_eq!(result, expected, "{op:?} {operand} of {name}");
        }
    }

    #[test]
    fn negating_a_float_turns_its_sign() {
        let wide = |operand: f64| UnOp::Neg.eval_float(FloatType::F64, operand.to_bits());
        assert_eq!(wide(1.5), (-1.5_f64).to_bits());
        assert_eq!(wide(0.0), (-0.0_f64).to_bits());
        assert_eq!(wide(f64::NEG_INFINITY), f64::INFINITY.to_bits());
        let narrow = UnOp::Neg.eval_float(FloatType::F32, u64::from(1.5_f32.to_bits()));
        assert_eq!(narrow, u64::from((-1.5_f32).to_bits()));
    }
}
