use hype_syntax::{FloatType, IntType, NumberType};

use crate::value::Value;
use crate::value::int;
use crate::value::panic_kind::PanicKind;

/// What a number becomes of another number type, as `DESIGN.md`'s Numbers section says.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Conversion {
    /// `T.from(x)`: the same number, a float's fraction dropped toward zero and a number
    /// rounded to the nearest float; a panic where the type does not hold it.
    Exact,
    /// `T.wrapping_from(x)`, of an integer to an integer: its low bits.
    Wrapping,
    /// Whether `Exact` holds the number, a `bool`: what `T.checked_from(x)` asks.
    Fits,
}

impl Conversion {
    /// The conversion of the number of the type `from` whose bits are `bits` to the type
    /// `to`: the result's bits, a `bool`'s where it asks whether the number fits.
    pub(crate) fn eval(
        self,
        from: NumberType,
        to: NumberType,
        bits: u64,
    ) -> Result<u64, PanicKind> {
        match self {
            Self::Exact => exact(from, to, bits),
            Self::Fits => Ok(u64::from(exact(from, to, bits).is_ok())),
            Self::Wrapping => match (from, to) {
                // The bits are extended as `from` says, so its low bits are the number's.
                (NumberType::Int(_), NumberType::Int(to)) => Ok(int::extend(to, bits)),
                _ => unreachable!("`wrapping_from` takes integers alone, as it is checked"),
            },
        }
    }
}

fn exact(from: NumberType, to: NumberType, bits: u64) -> Result<u64, PanicKind> {
    match (from, to) {
        (NumberType::Int(from), NumberType::Int(to)) => {
            int::bits(to, int::value(from, bits)).ok_or(PanicKind::Overflow)
        }
        (NumberType::Int(from), NumberType::Float(to)) => {
            Ok(int_to_float(int::value(from, bits), to))
        }
        (NumberType::Float(from), NumberType::Int(to)) => float_to_int(float_value(from, bits), to),
        (NumberType::Float(from), NumberType::Float(to)) => {
            Ok(float_to_float(float_value(from, bits), to))
        }
    }
}

/// The float of the type `from` whose bits are `bits`, as an `f64`, which holds every
/// `f32` exactly.
fn float_value(from: FloatType, bits: u64) -> f64 {
    match from {
        FloatType::F32 => f64::from(Value::f32_of(bits)),
        FloatType::F64 => f64::from_bits(bits),
    }
}

#[expect(
    clippy::cast_precision_loss,
    reason = "an integer becomes the float nearest it, as `as` rounds"
)]
fn int_to_float(value: i128, to: FloatType) -> u64 {
    match to {
        FloatType::F32 => u64::from((value as f32).to_bits()),
        FloatType::F64 => (value as f64).to_bits(),
    }
}

#[expect(
    clippy::cast_possible_truncation,
    reason = "an `f64` becomes the `f32` nearest it, as `as` rounds"
)]
fn float_to_float(value: f64, to: FloatType) -> u64 {
    match to {
        FloatType::F32 => u64::from((value as f32).to_bits()),
        FloatType::F64 => value.to_bits(),
    }
}

/// The integer of the type `to` that `value` is with its fraction dropped, or a panic on a
/// NaN and on a number the type does not hold.
fn float_to_int(value: f64, to: IntType) -> Result<u64, PanicKind> {
    if value.is_nan() {
        return Err(PanicKind::Overflow);
    }
    // `as` drops the fraction toward zero, and holds a number past every integer type's at
    // the end of `i128`'s, which no type holds either.
    #[expect(
        clippy::cast_possible_truncation,
        reason = "the fraction dropped toward zero is the conversion"
    )]
    let whole = value as i128;
    int::bits(to, whole).ok_or(PanicKind::Overflow)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::value::panic_kind::PanicKind::Overflow;

    /// `2^exponent`, exactly.
    fn pow2(exponent: u64) -> f64 {
        f64::from_bits((1023 + exponent) << 52)
    }

    fn number(name: &str) -> NumberType {
        NumberType::from_name(name).expect("a number type")
    }

    /// The bits of `value` as the type `name` holds them.
    fn bits_of(name: &str, value: f64) -> u64 {
        match number(name) {
            NumberType::Int(ty) => {
                #[expect(clippy::cast_possible_truncation, reason = "a whole number in a test")]
                let value = value as i128;
                int::bits(ty, value).expect("the type holds it")
            }
            NumberType::Float(ty) => float_to_float(value, ty),
        }
    }

    fn convert(conversion: Conversion, from: &str, value: f64, to: &str) -> Result<u64, PanicKind> {
        conversion.eval(number(from), number(to), bits_of(from, value))
    }

    #[test]
    fn an_exact_conversion_panics_where_the_type_does_not_hold_the_number() {
        let int = |name: &str, value: i128| int::bits(int::named(name), value);
        let cases = [
            // From `DESIGN.md`'s plan: 255 fits a `u8`, 256 does not.
            ("i32", 255.0, "u8", int("u8", 255).ok_or(Overflow)),
            ("i32", 256.0, "u8", Err(Overflow)),
            ("i32", -1.0, "u8", Err(Overflow)),
            ("u8", 200.0, "i8", Err(Overflow)),
            ("u8", 127.0, "i8", int("i8", 127).ok_or(Overflow)),
            ("i8", -128.0, "i64", int("i64", -128).ok_or(Overflow)),
            ("i8", -1.0, "u64", Err(Overflow)),
            ("u64", pow2(63), "i64", Err(Overflow)),
            ("u3", 7.0, "i4", int("i4", 7).ok_or(Overflow)),
            ("u3", 7.0, "i3", Err(Overflow)),
            // A fraction is dropped toward zero.
            ("f64", 2.9, "i32", int("i32", 2).ok_or(Overflow)),
            ("f64", -2.9, "i32", int("i32", -2).ok_or(Overflow)),
            ("f64", -0.5, "u8", int("u8", 0).ok_or(Overflow)),
            ("f64", -1.0, "u8", Err(Overflow)),
            // 2^31 is past an `i32`, and -2^31 its least; -2^31 - 0.5 drops to it.
            ("f64", 2_147_483_648.0, "i32", Err(Overflow)),
            (
                "f64",
                2_147_483_647.9,
                "i32",
                int("i32", 2_147_483_647).ok_or(Overflow),
            ),
            (
                "f64",
                -2_147_483_648.5,
                "i32",
                int("i32", -2_147_483_648).ok_or(Overflow),
            ),
            ("f64", -2_147_483_649.0, "i32", Err(Overflow)),
            ("f64", f64::NAN, "i32", Err(Overflow)),
            ("f64", f64::INFINITY, "u64", Err(Overflow)),
            ("f32", 16_777_216.0, "u24", Err(Overflow)),
            (
                "f32",
                16_777_215.0,
                "u24",
                int("u24", 16_777_215).ok_or(Overflow),
            ),
            // The `f32` below 2^64 is 2^64 - 2^40.
            (
                "f32",
                pow2(64) - pow2(40),
                "u64",
                Ok(18_446_742_974_197_923_840),
            ),
            ("f32", pow2(64), "u64", Err(Overflow)),
            ("f64", -pow2(63), "i64", Ok(i64::MIN.cast_unsigned())),
        ];
        for (from, value, to, expected) in cases {
            let result = convert(Conversion::Exact, from, value, to);
            assert_eq!(result, expected, "{to}.from({value}_{from})");
            let fits = convert(Conversion::Fits, from, value, to);
            assert_eq!(
                fits,
                Ok(u64::from(expected.is_ok())),
                "{to}.checked_from({value}_{from})"
            );
        }
    }

    #[test]
    fn a_number_becomes_the_nearest_float() {
        let f32_bits = |value: f32| Ok(u64::from(value.to_bits()));
        // 2^24 + 1 lies between two `f32`s, and rounds to the even one.
        assert_eq!(
            convert(Conversion::Exact, "i32", 16_777_217.0, "f32"),
            f32_bits(16_777_216.0)
        );
        assert_eq!(
            convert(Conversion::Exact, "i32", 16_777_219.0, "f32"),
            f32_bits(16_777_220.0)
        );
        // 2^64 - 1 rounds up to 2^64.
        assert_eq!(
            Conversion::Exact.eval(number("u64"), number("f64"), u64::MAX),
            Ok(pow2(64).to_bits())
        );
        assert_eq!(
            convert(Conversion::Exact, "i8", -128.0, "f64"),
            Ok((-128.0_f64).to_bits())
        );
        // An `f64` past every `f32` is an infinity, and nothing panics.
        assert_eq!(
            convert(Conversion::Exact, "f64", 1.0e39, "f32"),
            f32_bits(f32::INFINITY)
        );
        assert_eq!(convert(Conversion::Fits, "f64", 1.0e39, "f32"), Ok(1));
        assert_eq!(convert(Conversion::Exact, "f64", 0.1, "f32"), f32_bits(0.1));
        assert_eq!(
            convert(Conversion::Exact, "f32", 0.1, "f64"),
            Ok(f64::from(0.1_f32).to_bits())
        );
        let nan = convert(Conversion::Exact, "f64", f64::NAN, "f32").map(Value::f32_of);
        assert!(nan.is_ok_and(f32::is_nan));
    }

    #[test]
    fn a_wrapping_conversion_keeps_the_low_bits() {
        let wrap = |from: &str, value: i128, to: &str| {
            let (from, to) = (int::named(from), int::named(to));
            let bits = int::bits(from, value).expect("the type holds it");
            let wrapped =
                Conversion::Wrapping.eval(NumberType::Int(from), NumberType::Int(to), bits);
            wrapped.map(|bits| int::value(to, bits))
        };
        // 200 is 0b1100_1000, which an `i8` reads as -56.
        assert_eq!(wrap("u8", 200, "i8"), Ok(-56));
        assert_eq!(wrap("i8", -56, "u8"), Ok(200));
        assert_eq!(wrap("i32", 256, "u8"), Ok(0));
        assert_eq!(wrap("i32", -1, "u64"), Ok(i128::from(u64::MAX)));
        assert_eq!(wrap("u64", u64::MAX.into(), "i64"), Ok(-1));
        assert_eq!(wrap("u8", 13, "u3"), Ok(5));
        assert_eq!(wrap("u8", 13, "i3"), Ok(-3));
        assert_eq!(wrap("i3", -3, "i64"), Ok(-3));
    }
}
