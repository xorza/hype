use alloc::string::String;

use crate::number::Number;
use crate::number_type::NumberType;
use crate::token::TokenKind;

/// A well-formed number literal taken apart, for whoever reads its value.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct NumberLiteral<'t> {
    radix: u32,
    /// With the `_` between them, and in a float its point and exponent.
    digits: &'t str,
    has_point_or_exponent: bool,
    suffix: Option<NumberType>,
}

impl<'t> NumberLiteral<'t> {
    /// The literal that is the whole of `text`, an `Int` or a `Float` token's. `None` for one
    /// the lexer reported, which has no value.
    pub fn read(text: &'t str) -> Option<Self> {
        let number = Number::scan(text, 0);
        debug_assert_eq!(number.end, text.len());
        if number.error.is_some() {
            return None;
        }
        let suffix = &text[number.digits.end..];
        Some(Self {
            radix: number.base.radix(),
            // The underscore before a suffix is the suffix's.
            digits: text[number.digits].trim_end_matches('_'),
            has_point_or_exponent: number.kind == TokenKind::Float,
            suffix: (!suffix.is_empty()).then(|| {
                NumberType::from_name(suffix).expect("the lexer took the suffix as a type")
            }),
        })
    }

    pub const fn suffix(&self) -> Option<NumberType> {
        self.suffix
    }

    /// Whether the literal is written with a point or an exponent, which no integer is.
    pub const fn has_point_or_exponent(&self) -> bool {
        self.has_point_or_exponent
    }

    /// The value of a literal with no point and no exponent, or `None` where it is past 64
    /// bits.
    pub fn int_value(&self) -> Option<u64> {
        assert!(!self.has_point_or_exponent, "an integer has no fraction");
        let mut value = 0_u64;
        for digit in self.digits.chars().filter(|&digit| digit != '_') {
            let digit = digit
                .to_digit(self.radix)
                .expect("the lexer checked each digit");
            value = value
                .checked_mul(u64::from(self.radix))?
                .checked_add(u64::from(digit))?;
        }
        Some(value)
    }

    /// Appends a decimal literal as `str::parse` of a float takes it: its digits, point and
    /// exponent, without the underscores.
    pub fn push_decimal(&self, out: &mut String) {
        assert_eq!(self.radix, 10, "a float is written in decimal");
        out.extend(self.digits.chars().filter(|&digit| digit != '_'));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::number_type::{BitWidth, FloatType, IntType, Signedness};

    fn int(text: &str) -> (Option<u64>, Option<NumberType>) {
        let literal = NumberLiteral::read(text).unwrap();
        assert!(!literal.has_point_or_exponent(), "{text}");
        (literal.int_value(), literal.suffix())
    }

    fn decimal(text: &str) -> (String, bool, Option<NumberType>) {
        let literal = NumberLiteral::read(text).unwrap();
        let mut digits = String::new();
        literal.push_decimal(&mut digits);
        (digits, literal.has_point_or_exponent(), literal.suffix())
    }

    #[test]
    fn an_integer_has_its_value_and_its_suffix() {
        let u8 = NumberType::Int(IntType::Bits {
            signedness: Signedness::Unsigned,
            width: BitWidth::new(8).unwrap(),
        });
        let usize = NumberType::Int(IntType::Usize);
        assert_eq!(int("0"), (Some(0), None));
        assert_eq!(int("007"), (Some(7), None));
        assert_eq!(int("1_000_000"), (Some(1_000_000), None));
        assert_eq!(int("5_u8"), (Some(5), Some(u8)));
        assert_eq!(int("64_usize"), (Some(64), Some(usize)));
        // 0xff = 255, 0o17 = 15, 0b101 = 5.
        assert_eq!(int("0xff"), (Some(255), None));
        assert_eq!(int("0xFF_u8"), (Some(255), Some(u8)));
        assert_eq!(int("0o17"), (Some(15), None));
        assert_eq!(int("0b1_01"), (Some(5), None));
        // 2^64 - 1 is the last value, in each base.
        assert_eq!(int("18446744073709551615"), (Some(u64::MAX), None));
        assert_eq!(int("18446744073709551616"), (None, None));
        assert_eq!(int("0xffff_ffff_ffff_ffff"), (Some(u64::MAX), None));
        assert_eq!(int("0x1_0000_0000_0000_0000"), (None, None));
        assert_eq!(int("99999999999999999999_u8"), (None, Some(u8)));
    }

    #[test]
    fn a_float_keeps_its_digits_without_underscores() {
        let f32 = NumberType::Float(FloatType::F32);
        let text = |digits: &str| String::from(digits);
        assert_eq!(decimal("1.5"), (text("1.5"), true, None));
        assert_eq!(decimal("1_0.2_5e1_0"), (text("10.25e10"), true, None));
        assert_eq!(decimal("2.5e-3_f32"), (text("2.5e-3"), true, Some(f32)));
        assert_eq!(decimal("1E+9"), (text("1E+9"), true, None));
        // An integer's form with a float's type.
        assert_eq!(decimal("5_f32"), (text("5"), false, Some(f32)));
    }

    #[test]
    fn a_literal_the_lexer_reported_has_no_value() {
        for text in [
            "5u8", "0x", "1__0", "5_", "1.5_i32", "0b1_f32", "5_q", "09a",
        ] {
            assert_eq!(NumberLiteral::read(text), None, "{text}");
        }
    }

    #[test]
    fn a_number_type_prints_as_it_is_read() {
        for name in [
            "i1", "i7", "u8", "u64", "i64", "isize", "usize", "f32", "f64",
        ] {
            let ty = NumberType::from_name(name).unwrap();
            assert_eq!(alloc::format!("{ty}"), name);
        }
        let i7 = IntType::Bits {
            signedness: Signedness::Signed,
            width: BitWidth::new(7).unwrap(),
        };
        assert_eq!((i7.bits(), i7.signedness()), (7, Signedness::Signed));
        assert_eq!(
            (IntType::Usize.bits(), IntType::Usize.signedness()),
            (64, Signedness::Unsigned)
        );
        assert_eq!(
            (IntType::Isize.bits(), IntType::Isize.signedness()),
            (64, Signedness::Signed)
        );
    }
}
