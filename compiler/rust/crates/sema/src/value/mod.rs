use core::fmt::{self, Write as _};

use collections::{Id, StrInterner};
use source::Width;
use syntax::{FloatType, IntType, Signedness};

pub(crate) mod bin_op;
pub(crate) mod conversion;
pub(crate) mod float_math;
mod float_text;
pub(crate) mod int;
pub(crate) mod layout;
pub(crate) mod panic_kind;
pub(crate) mod scalar;
pub(crate) mod spare;
pub(crate) mod tag;
pub(crate) mod un_op;
pub(crate) mod undefined;

pub type ValueId = Id<Value>;

/// A value known when the program is compiled. Interned, so equal values are one id.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Value {
    /// `bits` is the value extended to 64 bits, by its sign where the type has one.
    Int {
        ty: IntType,
        bits: u64,
    },
    /// `bits` is the float's own, an `f32`'s in the low half.
    Float {
        ty: FloatType,
        bits: u64,
    },
    Bool(bool),
    Char(char),
    Unit,
    /// The text of a string literal, in the program's interner of names and text. Its value
    /// is a `&Str` to the text, which the program holds as long as it runs.
    Str(Id<str>),
    /// A `comptime` parameter of the generic definition whose body names it, by its position
    /// among the definition's parameters, of an integer type: each instance gives it a value.
    Param {
        index: u32,
        name: Id<str>,
        ty: IntType,
    },
    /// The value of the `comptime` binding whose definition has the index `def`, an argument of the
    /// integer type `ty` that a type was read with before a value could be computed.
    Named {
        def: u32,
        name: Id<str>,
        ty: IntType,
    },
    /// A value nothing has stated yet, inside one body's inference: a generic argument of
    /// the integer type `ty` to be inferred.
    Infer {
        index: u32,
        ty: IntType,
    },
}

/// A value as a program writes it: without its type, or with `{:#}` a number with its
/// suffix, as `5_i64`.
#[derive(Debug, Clone, Copy)]
pub(crate) struct ValueText<'a> {
    pub(crate) value: Value,
    /// Where a text is.
    pub(crate) texts: &'a StrInterner,
}

impl Value {
    /// The `f32` whose bits are the low half of `bits`, as a float value holds one.
    pub(crate) fn f32_of(bits: u64) -> f32 {
        f32::from_bits(u32::try_from(bits).expect("an `f32` is held in the low half"))
    }

    /// The integer `magnitude`, below zero where `is_negative`, or `None` where `ty` does not
    /// hold it. Zero is not negative for a type with a sign alone: `-0_u8` is zero.
    pub(crate) fn int(ty: IntType, magnitude: u64, is_negative: bool) -> Option<Self> {
        let bits = u32::from(ty.bits());
        let fits = match (ty.signedness(), is_negative) {
            (Signedness::Unsigned, false) => magnitude <= u64::MAX >> (64 - bits),
            (Signedness::Unsigned, true) => magnitude == 0,
            // The largest is 2^(bits - 1) - 1, and the smallest -2^(bits - 1).
            (Signedness::Signed, false) => magnitude < 1 << (bits - 1),
            (Signedness::Signed, true) => magnitude <= 1 << (bits - 1),
        };
        let bits = if is_negative {
            magnitude.wrapping_neg()
        } else {
            magnitude
        };
        fits.then_some(Self::Int { ty, bits })
    }

    /// The float a decimal literal rounds to, `decimal` its digits, point and exponent, or
    /// `None` where it is past the largest the type holds.
    pub(crate) fn float(ty: FloatType, decimal: &str, is_negative: bool) -> Option<Self> {
        let parsed = "a number literal is a float as `str::parse` reads one";
        let bits = match ty {
            FloatType::F32 => {
                let value: f32 = decimal.parse().expect(parsed);
                let value = if is_negative { -value } else { value };
                value.is_finite().then(|| u64::from(value.to_bits()))
            }
            FloatType::F64 => {
                let value: f64 = decimal.parse().expect(parsed);
                let value = if is_negative { -value } else { value };
                value.is_finite().then(|| value.to_bits())
            }
        };
        bits.map(|bits| Self::Float { ty, bits })
    }
}

impl fmt::Display for ValueText<'_> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let ty: &dyn fmt::Display = match &self.value {
            Value::Int { ty, bits } => {
                match ty.signedness() {
                    Signedness::Signed => write!(f, "{}", bits.cast_signed()),
                    Signedness::Unsigned => write!(f, "{bits}"),
                }?;
                ty
            }
            Value::Float { ty, bits } => {
                match ty {
                    FloatType::F32 => f.write_str(&float_text::of_f32(Value::f32_of(*bits))),
                    FloatType::F64 => f.write_str(&float_text::of_f64(f64::from_bits(*bits))),
                }?;
                ty
            }
            Value::Bool(value) => return write!(f, "{value}"),
            &Value::Char(value) => {
                if value == '"' {
                    // It takes an escape in a string alone.
                    return f.write_str("'\"'");
                }
                f.write_char('\'')?;
                Self::escaped(value, f)?;
                return f.write_char('\'');
            }
            Value::Unit => return f.write_str("()"),
            &Value::Str(text) => return Self::quoted(&self.texts[text], f),
            &(Value::Param { name, .. } | Value::Named { name, .. }) => {
                return f.write_str(&self.texts[name]);
            }
            Value::Infer { .. } => return f.write_str("_"),
        };
        if f.alternate() {
            write!(f, "_{ty}")?;
        }
        Ok(())
    }
}

impl ValueText<'_> {
    /// `text` as a string literal that holds it: the language's escapes, and `\$` where a
    /// `${` would begin a substitution. A `'` takes none in a string.
    fn quoted(text: &str, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_char('"')?;
        let mut chars = text.chars().peekable();
        while let Some(c) = chars.next() {
            match c {
                '$' if chars.peek() == Some(&'{') => f.write_str("\\$")?,
                '\'' => f.write_char(c)?,
                _ => Self::escaped(c, f)?,
            }
        }
        f.write_char('"')
    }

    /// `c` as a literal has it: an escape where it is one of the literal's own, a control
    /// character, or one that draws no cell of its own.
    fn escaped(c: char, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match c {
            '\0' => f.write_str("\\0"),
            '\t' => f.write_str("\\t"),
            '\r' => f.write_str("\\r"),
            '\n' => f.write_str("\\n"),
            '\'' | '"' | '\\' => write!(f, "\\{c}"),
            _ if c.is_control() || Width::of(c) == Width::Zero => {
                write!(f, "\\u{{{:x}}}", u32::from(c))
            }
            _ => f.write_char(c),
        }
    }
}

#[cfg(test)]
mod tests {
    use alloc::format;
    use alloc::string::String;

    use super::*;

    /// A value that is no text, as it prints.
    fn shown(value: Value) -> ValueText<'static> {
        static NO_TEXT: StrInterner = StrInterner::new();
        ValueText {
            value,
            texts: &NO_TEXT,
        }
    }

    /// The value as it prints, or `None` where the type does not hold it.
    fn int(ty: &str, magnitude: u64, is_negative: bool) -> Option<String> {
        let value = Value::int(int::named(ty), magnitude, is_negative);
        value.map(|value| format!("{}", shown(value)))
    }

    #[test]
    fn an_integer_fits_its_width_exactly() {
        // (type, the largest magnitude above zero, the largest below it)
        let cases: [(&str, u64, u64); 10] = [
            // 2^0 - 1 = 0 and -2^0 = -1.
            ("i1", 0, 1),
            ("u1", 1, 0),
            // 2^6 - 1 = 63 and -2^6 = -64.
            ("i7", 63, 64),
            // 2^7 - 1 = 127.
            ("u7", 127, 0),
            ("i8", 127, 128),
            ("u8", 255, 0),
            // 2^63 - 1 and -2^63.
            ("i64", 9_223_372_036_854_775_807, 9_223_372_036_854_775_808),
            ("u64", u64::MAX, 0),
            (
                "isize",
                9_223_372_036_854_775_807,
                9_223_372_036_854_775_808,
            ),
            ("usize", u64::MAX, 0),
        ];
        for (ty, max, min) in cases {
            assert_eq!(int(ty, max, false), Some(format!("{max}")), "{ty}");
            if let Some(past) = max.checked_add(1) {
                assert_eq!(int(ty, past, false), None, "{ty}");
            }
            if min == 0 {
                assert_eq!(int(ty, 0, true).as_deref(), Some("0"), "{ty}");
                assert_eq!(int(ty, 1, true), None, "{ty}");
            } else {
                assert_eq!(int(ty, min, true), Some(format!("-{min}")), "{ty}");
                assert_eq!(int(ty, min + 1, true), None, "{ty}");
            }
            assert_eq!(int(ty, 0, false).as_deref(), Some("0"), "{ty}");
        }
    }

    #[test]
    fn an_integer_is_stored_extended_to_64_bits() {
        // -1 in any signed width is all ones; 255 in `u8` has no sign to extend.
        assert_eq!(
            Value::int(int::named("i1"), 1, true),
            Some(Value::Int {
                ty: int::named("i1"),
                bits: u64::MAX
            })
        );
        assert_eq!(
            Value::int(int::named("i8"), 128, true),
            Some(Value::Int {
                ty: int::named("i8"),
                bits: 0xffff_ffff_ffff_ff80
            })
        );
        assert_eq!(
            Value::int(int::named("u8"), 255, false),
            Some(Value::Int {
                ty: int::named("u8"),
                bits: 255
            })
        );
        // Zero below zero is zero: one value, one id.
        assert_eq!(
            Value::int(int::named("i8"), 0, true),
            Value::int(int::named("i8"), 0, false)
        );
    }

    #[test]
    fn a_float_is_the_nearest_its_type_holds() {
        use FloatType::{F32, F64};
        let float = |ty: FloatType, decimal: &str, is_negative: bool| {
            Value::float(ty, decimal, is_negative).map(|value| format!("{}", shown(value)))
        };
        assert_eq!(float(F64, "0.5", false).as_deref(), Some("0.5"));
        assert_eq!(float(F64, "2.5e-3", true).as_deref(), Some("-0.0025"));
        assert_eq!(float(F32, "5", false).as_deref(), Some("5.0"));
        // 0.1 is not exact, and each width rounds it for itself.
        assert_eq!(
            Value::float(F32, "0.1", false),
            Some(Value::Float {
                ty: F32,
                bits: u64::from(0.1_f32.to_bits())
            })
        );
        assert_eq!(
            Value::float(F64, "0.1", false),
            Some(Value::Float {
                ty: F64,
                bits: 0.1_f64.to_bits()
            })
        );
        assert_ne!(u64::from(0.1_f32.to_bits()), 0.1_f64.to_bits());
        // The largest `f32` is 3.4028235e38, and the largest `f64` 1.7976931348623157e308.
        let largest = "3.4028235e38";
        assert_eq!(float(F32, largest, false).as_deref(), Some(largest));
        assert_eq!(float(F32, "3.5e38", false), None);
        assert_eq!(float(F32, "3.5e38", true), None);
        assert_eq!(float(F64, "3.5e38", false).as_deref(), Some("3.5e38"));
        let largest = "1.7976931348623157e308";
        assert_eq!(float(F64, largest, false).as_deref(), Some(largest));
        assert_eq!(float(F64, "1.8e308", false), None);
        // Past the smallest is zero, which the type holds.
        assert_eq!(float(F64, "1e-999", false).as_deref(), Some("0.0"));
        assert_eq!(float(F64, "1e-999", true).as_deref(), Some("-0.0"));
    }

    #[test]
    fn the_other_values_print_as_written() {
        assert_eq!(format!("{}", shown(Value::Bool(true))), "true");
        assert_eq!(format!("{}", shown(Value::Bool(false))), "false");
        for (value, written) in [
            ('a', "'a'"),
            ('"', "'\"'"),
            ('\'', r"'\''"),
            ('\n', r"'\n'"),
            ('\0', r"'\0'"),
            ('\u{301}', r"'\u{301}'"),
            ('\u{a0}', "'\u{a0}'"),
            ('é', "'é'"),
        ] {
            assert_eq!(format!("{}", shown(Value::Char(value))), written);
        }
        assert_eq!(format!("{}", shown(Value::Unit)), "()");
        // A text as a literal of it, with `{:#}` or without: `\$` before a `{` alone, and no
        // escape for a `'`.
        let mut texts = StrInterner::new();
        let text = texts.intern("a\"b\\ \n\t\0é' $5 ${x}\u{7f}");
        let text = ValueText {
            value: Value::Str(text),
            texts: &texts,
        };
        let literal = r#""a\"b\\ \n\t\0é' $5 \${x}\u{7f}""#;
        assert_eq!(format!("{text}"), literal);
        assert_eq!(format!("{text:#}"), literal);
        let empty = ValueText {
            value: Value::Str(texts.intern("")),
            texts: &texts,
        };
        assert_eq!(format!("{empty}"), r#""""#);
    }

    #[test]
    fn a_number_prints_with_its_type_when_asked() {
        let minus_three = Value::int(int::named("i7"), 3, true).unwrap();
        assert_eq!(format!("{:#}", shown(minus_three)), "-3_i7");
        let most = Value::int(int::named("usize"), u64::MAX, false).unwrap();
        assert_eq!(format!("{:#}", shown(most)), "18446744073709551615_usize");
        let narrow = Value::Float {
            ty: FloatType::F32,
            bits: u64::from(1.5_f32.to_bits()),
        };
        assert_eq!(format!("{:#}", shown(narrow)), "1.5_f32");
        let wide = Value::Float {
            ty: FloatType::F64,
            bits: (-0.0_f64).to_bits(),
        };
        assert_eq!(format!("{:#}", shown(wide)), "-0.0_f64");
        assert_eq!(format!("{:#}", shown(Value::Bool(true))), "true");
        assert_eq!(format!("{:#}", shown(Value::Unit)), "()");
    }
}
