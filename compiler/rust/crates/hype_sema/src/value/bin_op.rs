use hype_syntax::{FloatType, IntType};

use crate::value::Value;
use crate::value::int;
use crate::value::panic_kind::PanicKind;

/// An operator of two values that evaluates both.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum BinOp {
    Mul,
    Div,
    Rem,
    Add,
    Sub,
    Shl,
    Shr,
    BitAnd,
    BitXor,
    BitOr,
    Eq,
    Ne,
    Lt,
    Le,
    Gt,
    Ge,
    /// `x.wrapping_add(y)`, `x.wrapping_sub(y)` and `x.wrapping_mul(y)`: the low bits of the
    /// result, as `DESIGN.md` names them, which no operator writes.
    AddWrapping,
    SubWrapping,
    MulWrapping,
}

/// The types an operator takes: both operands have one type, and it is one of these.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Operands {
    /// Integers and floats.
    Numbers,
    Integers,
    /// Numbers and `char`.
    Ordered,
    /// Numbers, `char` and `bool`.
    Equal,
}

impl BinOp {
    pub(crate) const fn operands(self) -> Operands {
        match self {
            Self::Mul | Self::Div | Self::Add | Self::Sub => Operands::Numbers,
            Self::Lt | Self::Le | Self::Gt | Self::Ge => Operands::Ordered,
            // A float has no `%`: its exact remainder is a loop, which is a library's.
            Self::Rem
            | Self::Shl
            | Self::Shr
            | Self::BitAnd
            | Self::BitXor
            | Self::BitOr
            | Self::AddWrapping
            | Self::SubWrapping
            | Self::MulWrapping => Operands::Integers,
            Self::Eq | Self::Ne => Operands::Equal,
        }
    }

    /// Whether the result is a `bool` and not of the operands' type.
    pub const fn is_comparison(self) -> bool {
        self.comparison().is_some()
    }

    /// How a comparison is written; `None` for any other operator.
    pub(crate) const fn comparison(self) -> Option<&'static str> {
        Some(match self {
            Self::Eq => "==",
            Self::Ne => "!=",
            Self::Lt => "<",
            Self::Le => "<=",
            Self::Gt => ">",
            Self::Ge => ">=",
            _ => return None,
        })
    }

    /// The operator on two integers of the type `ty`, each as its 64 bits: the result's bits,
    /// a `bool`'s where the operator compares.
    ///
    /// A result the type does not hold is a panic, and so is a shift by a count that is below
    /// zero or not below the type's width. A shift to the left drops the bits it moves out, as
    /// it moves bits and counts nothing. `%` has the sign of its left side, and is zero where
    /// `/` would not fit: the smallest number by `-1`.
    pub(crate) fn eval_int(self, ty: IntType, lhs: u64, rhs: u64) -> Result<u64, PanicKind> {
        let (a, b) = (int::value(ty, lhs), int::value(ty, rhs));
        let shift = || {
            let count = u32::try_from(b).ok();
            count
                .filter(|&count| count < u32::from(ty.bits()))
                .ok_or(PanicKind::Overflow)
        };
        let value = match self {
            // Two numbers of 65 bits at most: only a product can pass 127.
            Self::Add => a + b,
            Self::Sub => a - b,
            Self::Mul => a.checked_mul(b).ok_or(PanicKind::Overflow)?,
            Self::Div | Self::Rem if b == 0 => return Err(PanicKind::DivisionByZero),
            Self::Div => a / b,
            Self::Rem => a % b,
            Self::Shl => return Ok(int::extend(ty, lhs << shift()?)),
            Self::Shr => a >> shift()?,
            // The low 64 bits of a sum, a difference and a product are those of the 64 bits.
            Self::AddWrapping => return Ok(int::extend(ty, lhs.wrapping_add(rhs))),
            Self::SubWrapping => return Ok(int::extend(ty, lhs.wrapping_sub(rhs))),
            Self::MulWrapping => return Ok(int::extend(ty, lhs.wrapping_mul(rhs))),
            // Bits extended alike stay so.
            Self::BitAnd => return Ok(lhs & rhs),
            Self::BitXor => return Ok(lhs ^ rhs),
            Self::BitOr => return Ok(lhs | rhs),
            Self::Eq => return Ok(u64::from(a == b)),
            Self::Ne => return Ok(u64::from(a != b)),
            Self::Lt => return Ok(u64::from(a < b)),
            Self::Le => return Ok(u64::from(a <= b)),
            Self::Gt => return Ok(u64::from(a > b)),
            Self::Ge => return Ok(u64::from(a >= b)),
        };
        int::bits(ty, value).ok_or(PanicKind::Overflow)
    }

    /// The operator on two floats of the type `ty`, each as its bits, by IEEE 754: nothing
    /// panics, and a comparison with a NaN is false but `!=`.
    pub(crate) fn eval_float(self, ty: FloatType, lhs: u64, rhs: u64) -> u64 {
        match ty {
            FloatType::F32 => {
                let (a, b) = (Value::f32_of(lhs), Value::f32_of(rhs));
                match self.eval_floats(a, b, a.partial_cmp(&b)) {
                    Ok(value) => u64::from(value.to_bits()),
                    Err(is_true) => u64::from(is_true),
                }
            }
            FloatType::F64 => {
                let (a, b) = (f64::from_bits(lhs), f64::from_bits(rhs));
                match self.eval_floats(a, b, a.partial_cmp(&b)) {
                    Ok(value) => value.to_bits(),
                    Err(is_true) => u64::from(is_true),
                }
            }
        }
    }

    /// The number an arithmetic operator gives, or what a comparison says, of two floats
    /// whose order is `order`.
    fn eval_floats<F>(self, a: F, b: F, order: Option<core::cmp::Ordering>) -> Result<F, bool>
    where
        F: core::ops::Add<Output = F>
            + core::ops::Sub<Output = F>
            + core::ops::Mul<Output = F>
            + core::ops::Div<Output = F>,
    {
        use core::cmp::Ordering::{Equal, Greater, Less};
        Err(match self {
            Self::Add => return Ok(a + b),
            Self::Sub => return Ok(a - b),
            Self::Mul => return Ok(a * b),
            Self::Div => return Ok(a / b),
            Self::Eq => order == Some(Equal),
            Self::Ne => order != Some(Equal),
            Self::Lt => order == Some(Less),
            Self::Le => matches!(order, Some(Less | Equal)),
            Self::Gt => order == Some(Greater),
            Self::Ge => matches!(order, Some(Greater | Equal)),
            Self::Rem
            | Self::Shl
            | Self::Shr
            | Self::BitAnd
            | Self::BitXor
            | Self::BitOr
            | Self::AddWrapping
            | Self::SubWrapping
            | Self::MulWrapping => unreachable!("{self:?} takes no float"),
        })
    }

    /// `==` or `!=` on two `bool`s.
    pub(crate) fn eval_bool(self, lhs: bool, rhs: bool) -> bool {
        match self {
            Self::Eq => lhs == rhs,
            Self::Ne => lhs != rhs,
            _ => unreachable!("{self:?} takes no `bool`"),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::value::panic_kind::PanicKind::{DivisionByZero, Overflow};

    const ALL: [BinOp; 19] = [
        BinOp::Mul,
        BinOp::Div,
        BinOp::Rem,
        BinOp::Add,
        BinOp::Sub,
        BinOp::Shl,
        BinOp::Shr,
        BinOp::BitAnd,
        BinOp::BitXor,
        BinOp::BitOr,
        BinOp::Eq,
        BinOp::Ne,
        BinOp::Lt,
        BinOp::Le,
        BinOp::Gt,
        BinOp::Ge,
        BinOp::AddWrapping,
        BinOp::SubWrapping,
        BinOp::MulWrapping,
    ];

    /// The operator on two numbers the type `name` holds: the number it gives, or 1 and 0 of
    /// a comparison.
    fn eval(op: BinOp, name: &str, lhs: i128, rhs: i128) -> Result<i128, PanicKind> {
        let ty = int::named(name);
        let (lhs, rhs) = (int::bits(ty, lhs).unwrap(), int::bits(ty, rhs).unwrap());
        let bits = op.eval_int(ty, lhs, rhs)?;
        Ok(if op.is_comparison() {
            i128::from(bits)
        } else {
            assert_eq!(int::extend(ty, bits), bits, "{op:?} leaves {name} extended");
            int::value(ty, bits)
        })
    }

    #[test]
    fn an_integer_operation_panics_past_the_ends_of_its_type() {
        use BinOp::{Add, BitAnd, BitOr, BitXor, Div, Gt, Lt, Mul, Rem, Shl, Shr, Sub};
        let (i63_min, i63_max) = (-(1_i128 << 62), (1_i128 << 62) - 1);
        let u63_max = (1_i128 << 63) - 1;
        let cases = [
            // `i1` holds -1 and 0.
            ("i1", Add, -1, -1, Err(Overflow)),
            ("i1", Add, -1, 0, Ok(-1)),
            ("i1", Sub, 0, -1, Err(Overflow)),
            ("i1", Sub, -1, -1, Ok(0)),
            ("i1", Mul, -1, -1, Err(Overflow)),
            ("i1", Mul, -1, 0, Ok(0)),
            ("i1", Div, -1, -1, Err(Overflow)),
            ("i1", Rem, -1, -1, Ok(0)),
            ("i1", Div, 0, 0, Err(DivisionByZero)),
            ("i1", Shl, -1, 0, Ok(-1)),
            ("i1", Shl, -1, -1, Err(Overflow)),
            ("i1", Shr, -1, 0, Ok(-1)),
            // `u1` holds 0 and 1.
            ("u1", Add, 1, 1, Err(Overflow)),
            ("u1", Add, 1, 0, Ok(1)),
            ("u1", Sub, 0, 1, Err(Overflow)),
            ("u1", Sub, 1, 1, Ok(0)),
            ("u1", Mul, 1, 1, Ok(1)),
            ("u1", Div, 1, 0, Err(DivisionByZero)),
            ("u1", Rem, 1, 0, Err(DivisionByZero)),
            ("u1", Shl, 1, 0, Ok(1)),
            ("u1", Shl, 1, 1, Err(Overflow)),
            ("u1", Shr, 1, 1, Err(Overflow)),
            // `i7` holds -64 to 63.
            ("i7", Add, 63, 1, Err(Overflow)),
            ("i7", Add, 62, 1, Ok(63)),
            ("i7", Add, -64, -1, Err(Overflow)),
            ("i7", Sub, -64, 1, Err(Overflow)),
            ("i7", Sub, -63, 1, Ok(-64)),
            ("i7", Sub, 63, -1, Err(Overflow)),
            ("i7", Mul, 32, 2, Err(Overflow)),
            ("i7", Mul, -32, 2, Ok(-64)),
            ("i7", Mul, 21, 3, Ok(63)),
            ("i7", Mul, -64, -1, Err(Overflow)),
            ("i7", Div, -64, -1, Err(Overflow)),
            ("i7", Div, -64, 1, Ok(-64)),
            // Toward zero, and the remainder has the sign of the left side.
            ("i7", Div, -7, 2, Ok(-3)),
            ("i7", Rem, -7, 2, Ok(-1)),
            ("i7", Rem, 7, -2, Ok(1)),
            ("i7", Rem, -64, -1, Ok(0)),
            ("i7", Rem, 5, 0, Err(DivisionByZero)),
            // Bit 6 is the sign.
            ("i7", Shl, 1, 6, Ok(-64)),
            ("i7", Shl, 1, 7, Err(Overflow)),
            ("i7", Shl, 1, -1, Err(Overflow)),
            // 0b011_1111 becomes 0b111_1110.
            ("i7", Shl, 63, 1, Ok(-2)),
            ("i7", Shr, -64, 6, Ok(-1)),
            ("i7", Shr, 63, 6, Ok(0)),
            ("i7", Shr, -64, 7, Err(Overflow)),
            ("i7", BitAnd, -1, 63, Ok(63)),
            ("i7", BitXor, -1, 63, Ok(-64)),
            ("i7", BitOr, -64, 63, Ok(-1)),
            ("i7", Lt, -64, 63, Ok(1)),
            ("i7", Gt, -64, 63, Ok(0)),
            // `u7` holds 0 to 127.
            ("u7", Add, 127, 1, Err(Overflow)),
            ("u7", Add, 126, 1, Ok(127)),
            ("u7", Sub, 0, 1, Err(Overflow)),
            ("u7", Mul, 64, 2, Err(Overflow)),
            ("u7", Mul, 127, 1, Ok(127)),
            ("u7", Shl, 1, 6, Ok(64)),
            // 0b111_1111 becomes 0b111_1110: the bit moved out is dropped.
            ("u7", Shl, 127, 1, Ok(126)),
            ("u7", Shl, 1, 7, Err(Overflow)),
            ("u7", Shr, 127, 6, Ok(1)),
            ("u7", Shr, 127, 7, Err(Overflow)),
            ("u7", BitXor, 127, 1, Ok(126)),
            ("u7", Lt, 0, 127, Ok(1)),
            // `i9` holds -256 to 255.
            ("i9", Add, 255, 1, Err(Overflow)),
            ("i9", Add, 254, 1, Ok(255)),
            ("i9", Sub, -256, 1, Err(Overflow)),
            ("i9", Sub, -255, 1, Ok(-256)),
            ("i9", Mul, 128, 2, Err(Overflow)),
            ("i9", Mul, -128, 2, Ok(-256)),
            ("i9", Div, -256, -1, Err(Overflow)),
            ("i9", Rem, -256, -1, Ok(0)),
            ("i9", Shl, 1, 8, Ok(-256)),
            ("i9", Shl, 1, 9, Err(Overflow)),
            ("i9", Shr, -256, 8, Ok(-1)),
            // `u9` holds 0 to 511.
            ("u9", Add, 511, 1, Err(Overflow)),
            ("u9", Add, 510, 1, Ok(511)),
            ("u9", Sub, 0, 1, Err(Overflow)),
            ("u9", Mul, 256, 2, Err(Overflow)),
            ("u9", Mul, 255, 2, Ok(510)),
            ("u9", Shl, 1, 8, Ok(256)),
            ("u9", Shl, 511, 1, Ok(510)),
            ("u9", Shl, 1, 9, Err(Overflow)),
            ("u9", Shr, 511, 8, Ok(1)),
            // `i63` holds -2^62 to 2^62 - 1.
            ("i63", Add, i63_max, 1, Err(Overflow)),
            ("i63", Add, i63_max - 1, 1, Ok(i63_max)),
            ("i63", Sub, i63_min, 1, Err(Overflow)),
            ("i63", Sub, i63_min + 1, 1, Ok(i63_min)),
            ("i63", Mul, 1 << 61, 2, Err(Overflow)),
            ("i63", Mul, -(1 << 61), 2, Ok(i63_min)),
            ("i63", Mul, i63_max, i63_max, Err(Overflow)),
            ("i63", Div, i63_min, -1, Err(Overflow)),
            ("i63", Rem, i63_min, -1, Ok(0)),
            ("i63", Shl, 1, 62, Ok(i63_min)),
            ("i63", Shl, 1, 63, Err(Overflow)),
            ("i63", Shr, i63_min, 62, Ok(-1)),
            // `u63` holds 0 to 2^63 - 1.
            ("u63", Add, u63_max, 1, Err(Overflow)),
            ("u63", Add, u63_max - 1, 1, Ok(u63_max)),
            ("u63", Sub, 0, 1, Err(Overflow)),
            ("u63", Mul, 1 << 62, 2, Err(Overflow)),
            ("u63", Mul, u63_max, u63_max, Err(Overflow)),
            ("u63", Shl, 1, 62, Ok(1 << 62)),
            ("u63", Shl, u63_max, 1, Ok(u63_max - 1)),
            ("u63", Shl, 1, 63, Err(Overflow)),
            ("u63", Shr, u63_max, 62, Ok(1)),
        ];
        for (name, op, lhs, rhs, expected) in cases {
            assert_eq!(
                eval(op, name, lhs, rhs),
                expected,
                "{lhs} {op:?} {rhs} of {name}"
            );
        }
    }

    /// What the host's own integer of the same width gives.
    macro_rules! host {
        ($ty:ty, $op:expr, $lhs:expr, $rhs:expr) => {{
            let (a, b): ($ty, $ty) = ($lhs, $rhs);
            let count = u32::try_from(i128::from(b)).ok();
            let number = match $op {
                BinOp::Add => a.checked_add(b).ok_or(Overflow),
                BinOp::Sub => a.checked_sub(b).ok_or(Overflow),
                BinOp::Mul => a.checked_mul(b).ok_or(Overflow),
                BinOp::Div | BinOp::Rem if b == 0 => Err(DivisionByZero),
                BinOp::Div => a.checked_div(b).ok_or(Overflow),
                // The host refuses the one remainder whose division does not fit, which is
                // zero here.
                BinOp::Rem => Ok(a.wrapping_rem(b)),
                BinOp::Shl => count.and_then(|count| a.checked_shl(count)).ok_or(Overflow),
                BinOp::Shr => count.and_then(|count| a.checked_shr(count)).ok_or(Overflow),
                BinOp::AddWrapping => Ok(a.wrapping_add(b)),
                BinOp::SubWrapping => Ok(a.wrapping_sub(b)),
                BinOp::MulWrapping => Ok(a.wrapping_mul(b)),
                BinOp::BitAnd => Ok(a & b),
                BinOp::BitXor => Ok(a ^ b),
                BinOp::BitOr => Ok(a | b),
                BinOp::Eq => Ok(<$ty>::from(a == b)),
                BinOp::Ne => Ok(<$ty>::from(a != b)),
                BinOp::Lt => Ok(<$ty>::from(a < b)),
                BinOp::Le => Ok(<$ty>::from(a <= b)),
                BinOp::Gt => Ok(<$ty>::from(a > b)),
                BinOp::Ge => Ok(<$ty>::from(a >= b)),
            };
            number.map(i128::from)
        }};
    }

    /// Every operator on every pair of `values` gives what the host's `$ty` gives.
    macro_rules! assert_agrees_with_host {
        ($ty:ty, $values:expr) => {
            for op in ALL {
                for lhs in $values {
                    for rhs in $values {
                        let ours = eval(op, stringify!($ty), i128::from(lhs), i128::from(rhs));
                        let hosts = host!($ty, op, lhs, rhs);
                        assert_eq!(ours, hosts, "{lhs} {op:?} {rhs} of {}", stringify!($ty));
                    }
                }
            }
        };
    }

    #[test]
    fn an_integer_operation_gives_what_the_host_gives_at_8_and_64_bits() {
        assert_agrees_with_host!(i8, i8::MIN..=i8::MAX);
        assert_agrees_with_host!(u8, u8::MIN..=u8::MAX);
        let ends = [
            i64::MIN,
            i64::MIN + 1,
            -65,
            -64,
            -2,
            -1,
            0,
            1,
            2,
            63,
            64,
            i64::MAX - 1,
            i64::MAX,
        ];
        assert_agrees_with_host!(i64, ends);
        assert_agrees_with_host!(
            u64,
            [0, 1, 2, 63, 64, 1 << 32, 1 << 63, u64::MAX - 1, u64::MAX]
        );
    }

    #[test]
    fn a_float_operation_follows_ieee() {
        let eval = |op: BinOp, lhs: f64, rhs: f64| {
            f64::from_bits(op.eval_float(FloatType::F64, lhs.to_bits(), rhs.to_bits()))
        };
        assert_eq!(eval(BinOp::Add, 0.1, 0.2), 0.300_000_000_000_000_04);
        assert_eq!(eval(BinOp::Sub, 1.5, 2.25), -0.75);
        assert_eq!(eval(BinOp::Mul, 1.5, -2.0), -3.0);
        assert_eq!(eval(BinOp::Div, 1.0, 0.0), f64::INFINITY);
        assert!(eval(BinOp::Div, 0.0, 0.0).is_nan());

        // An `f32` rounds as an `f32`: 16777216 is 2^24, the first it cannot add 1 to.
        let narrow = |op: BinOp, lhs: f32, rhs: f32| {
            let (lhs, rhs) = (u64::from(lhs.to_bits()), u64::from(rhs.to_bits()));
            Value::f32_of(op.eval_float(FloatType::F32, lhs, rhs))
        };
        assert_eq!(narrow(BinOp::Add, 16_777_216.0, 1.0), 16_777_216.0);
        assert_eq!(narrow(BinOp::Add, 1.5, 2.25), 3.75);

        let compare = |op: BinOp, lhs: f64, rhs: f64| {
            op.eval_float(FloatType::F64, lhs.to_bits(), rhs.to_bits())
        };
        // (operator, 1 < 2, 2 = 2, 2 > 1, with a NaN)
        let cases = [
            (BinOp::Eq, 0, 1, 0, 0),
            (BinOp::Ne, 1, 0, 1, 1),
            (BinOp::Lt, 1, 0, 0, 0),
            (BinOp::Le, 1, 1, 0, 0),
            (BinOp::Gt, 0, 0, 1, 0),
            (BinOp::Ge, 0, 1, 1, 0),
        ];
        for (op, less, equal, greater, unordered) in cases {
            assert_eq!(compare(op, 1.0, 2.0), less, "{op:?}");
            assert_eq!(compare(op, 2.0, 2.0), equal, "{op:?}");
            assert_eq!(compare(op, 2.0, 1.0), greater, "{op:?}");
            assert_eq!(compare(op, f64::NAN, 1.0), unordered, "{op:?}");
            assert_eq!(compare(op, f64::NAN, f64::NAN), unordered, "{op:?}");
        }
        assert_eq!(compare(BinOp::Eq, 0.0, -0.0), 1);
    }

    #[test]
    fn two_bools_are_equal_or_not() {
        for (lhs, rhs) in [(false, false), (false, true), (true, false), (true, true)] {
            assert_eq!(BinOp::Eq.eval_bool(lhs, rhs), lhs == rhs);
            assert_eq!(BinOp::Ne.eval_bool(lhs, rhs), lhs != rhs);
        }
    }
}
