use core::ops::Range;

use collections::index;
use source::Span;

use crate::error::{SyntaxError, SyntaxErrorKind};
use crate::number_type::NumberType;
use crate::token::TokenKind;

/// One number literal as the lexer finds it: where it ends and whether it is well formed. Its
/// value is not read here.
#[derive(Debug, PartialEq, Eq)]
pub(crate) struct Number {
    /// `Int`, or `Float` for one with a point or an exponent.
    pub(crate) kind: TokenKind,
    pub(crate) end: usize,
    /// The first thing wrong with it.
    pub(crate) error: Option<SyntaxError>,
    pub(crate) base: Base,
    /// From the first digit to where the suffix starts: no base prefix, and in a float the
    /// point and the exponent too.
    pub(crate) digits: Range<usize>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Base {
    Binary,
    Octal,
    Decimal,
    Hex,
}

impl Base {
    pub(crate) const fn radix(self) -> u32 {
        match self {
            Self::Binary => 2,
            Self::Octal => 8,
            Self::Decimal => 10,
            Self::Hex => 16,
        }
    }

    const fn has_digit(self, byte: u8) -> bool {
        match self {
            Self::Binary => matches!(byte, b'0' | b'1'),
            Self::Octal => matches!(byte, b'0'..=b'7'),
            Self::Decimal => byte.is_ascii_digit(),
            Self::Hex => byte.is_ascii_hexdigit(),
        }
    }
}

impl Number {
    /// The number whose first digit is at `start`. It takes every letter, digit and `_` that
    /// follows its digits, so `5u8` is one wrong number and not a number and a name.
    pub(crate) fn scan(text: &str, start: usize) -> Self {
        let bytes = text.as_bytes();
        debug_assert!(bytes[start].is_ascii_digit());
        let base = match bytes.get(start..start + 2) {
            Some(b"0b") => Base::Binary,
            Some(b"0o") => Base::Octal,
            Some(b"0x") => Base::Hex,
            _ => Base::Decimal,
        };
        let run = |from: usize, base: Base| {
            from + bytes[from..]
                .iter()
                .take_while(|&&byte| base.has_digit(byte) || byte == b'_')
                .count()
        };
        let is_digit_at = |at: usize| bytes.get(at).is_some_and(u8::is_ascii_digit);

        // The runs of digits: the whole part, then a fraction and an exponent where there is one.
        let mut runs = [0..0, 0..0, 0..0];
        let mut run_count = 1;
        if base == Base::Decimal {
            runs[0] = start..run(start, base);
        } else {
            runs[0] = start + 2..run(start + 2, base);
        }
        let mut pos = runs[0].end;
        if base == Base::Decimal {
            if bytes.get(pos) == Some(&b'.') && is_digit_at(pos + 1) {
                runs[run_count] = pos + 1..run(pos + 1, base);
                pos = runs[run_count].end;
                run_count += 1;
            }
            let sign = usize::from(matches!(bytes.get(pos + 1), Some(b'+' | b'-')));
            if matches!(bytes.get(pos), Some(b'e' | b'E')) && is_digit_at(pos + 1 + sign) {
                runs[run_count] = pos + 1 + sign..run(pos + 1 + sign, base);
                pos = runs[run_count].end;
                run_count += 1;
            }
        }
        let runs = &runs[..run_count];
        let rest = pos..pos
            + bytes[pos..]
                .iter()
                .take_while(|&&byte| byte.is_ascii_alphanumeric() || byte == b'_')
                .count();
        let kind = if run_count == 1 {
            TokenKind::Int
        } else {
            TokenKind::Float
        };

        let error = Self::check(text, start, base, kind, runs, rest.clone());
        Self {
            kind,
            end: rest.end,
            error: error.map(|(kind, at)| SyntaxError {
                kind,
                at: Span::new(index::from_usize(at.start), index::from_usize(at.end)),
            }),
            base,
            digits: runs[0].start..rest.start,
        }
    }

    /// The first thing wrong, and where. `runs` are the digits and `rest` is what follows the
    /// last of them: nothing, a suffix, or a digit the base does not have.
    fn check(
        text: &str,
        start: usize,
        base: Base,
        kind: TokenKind,
        runs: &[Range<usize>],
        rest: Range<usize>,
    ) -> Option<(SyntaxErrorKind, Range<usize>)> {
        let bytes = text.as_bytes();
        if !bytes[runs[0].clone()]
            .iter()
            .any(|&byte| base.has_digit(byte))
        {
            return Some((SyntaxErrorKind::NoDigits, start..rest.end));
        }
        let rest_is_suffix = bytes.get(rest.start).is_some_and(u8::is_ascii_alphabetic);
        for (nth, run) in runs.iter().enumerate() {
            // Only the last run's last underscore may lead to the suffix.
            let suffix_follows = rest_is_suffix && nth + 1 == runs.len();
            for at in run.clone().filter(|&at| bytes[at] == b'_') {
                let after_digit = at > run.start && bytes[at - 1] != b'_';
                let before_digit = at + 1 < run.end && bytes[at + 1] != b'_';
                let before_suffix = at + 1 == run.end && suffix_follows;
                if !after_digit || !(before_digit || before_suffix) {
                    return Some((SyntaxErrorKind::MisplacedUnderscore, at..at + 1));
                }
            }
        }
        let is_decimal = base == Base::Decimal;
        let has_more =
            |run: &Range<usize>| run.clone().skip(1).any(|at| bytes[at].is_ascii_digit());
        if is_decimal && bytes[start] == b'0' && has_more(&runs[0]) {
            return Some((SyntaxErrorKind::LeadingZero, start..runs[0].end));
        }
        if let [.., before, exponent] = runs
            && matches!(bytes[before.end], b'e' | b'E')
            && (bytes[before.end] == b'E' || bytes[before.end + 1] == b'+')
        {
            return Some((SyntaxErrorKind::ExponentForm, before.end..exponent.end));
        }
        if rest.is_empty() {
            return None;
        }
        if !rest_is_suffix {
            return Some((SyntaxErrorKind::InvalidDigit, rest.start..rest.start + 1));
        }
        let has_underscore = bytes[rest.start - 1] == b'_';
        let kind = match NumberType::from_name(&text[rest.clone()]) {
            _ if !has_underscore => SyntaxErrorKind::SuffixWithoutUnderscore,
            None => SyntaxErrorKind::UnknownSuffix,
            Some(NumberType::Int(_)) if kind == TokenKind::Float => {
                SyntaxErrorKind::IntSuffixOnFloat
            }
            Some(NumberType::Float(_)) if base != Base::Decimal => {
                SyntaxErrorKind::FloatSuffixOnPrefixed
            }
            Some(_) => return None,
        };
        Some((kind, rest))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn scan(text: &str) -> (TokenKind, usize, Option<(SyntaxErrorKind, u32, u32)>) {
        let number = Number::scan(text, 0);
        let error = number
            .error
            .map(|error| (error.kind, error.at.start(), error.at.end()));
        (number.kind, number.end, error)
    }

    #[test]
    fn every_well_formed_number() {
        use TokenKind::{Float, Int};
        let cases = [
            ("0", Int),
            ("5", Int),
            ("1_000_000", Int),
            ("5_u8", Int),
            ("5_i32", Int),
            ("64_usize", Int),
            ("1_000_u64", Int),
            // An integer written with a float type is a float to the checker, an `Int` here.
            ("5_f32", Int),
            ("0xff", Int),
            ("0xFF_u8", Int),
            ("0xdead_beef", Int),
            // `f`, `3` and `2` are hex digits: this is 0x1f32.
            ("0x1_f32", Int),
            ("0o17", Int),
            ("0o7_i7", Int),
            ("0b1010", Int),
            ("0b1010_1010_u8", Int),
            ("1.5", Float),
            ("0.0", Float),
            ("1_0.2_5", Float),
            ("1.5_f32", Float),
            ("1e9", Float),
            ("2.5e-3", Float),
            ("2.5e3_f64", Float),
            ("1e1_0", Float),
        ];
        for (text, kind) in cases {
            assert_eq!(scan(text), (kind, text.len(), None), "{text}");
        }
    }

    #[test]
    fn a_number_ends_before_what_is_not_its_own() {
        use TokenKind::{Float, Int};
        let cases = [
            // A method call and a range, not a fraction.
            ("5.drop()", Int, 1),
            ("1..2", Int, 1),
            ("1._5", Int, 1),
            ("1.5.6", Float, 3),
            ("1.5..2", Float, 3),
            ("1 + 2", Int, 1),
            ("1+2", Int, 1),
            ("1e9+2", Float, 3),
            ("5_u8)", Int, 4),
            ("0x1.5", Int, 3),
        ];
        for (text, kind, end) in cases {
            assert_eq!(scan(text), (kind, end, None), "{text}");
        }
    }

    #[test]
    fn the_first_thing_wrong_with_a_number() {
        use SyntaxErrorKind::{
            FloatSuffixOnPrefixed, IntSuffixOnFloat, InvalidDigit, MisplacedUnderscore, NoDigits,
            SuffixWithoutUnderscore, UnknownSuffix,
        };
        use TokenKind::{Float, Int};
        // The text, its kind, and the error with the bytes it marks. Every one takes the whole
        // text as its token.
        let cases = [
            ("5u8", Int, SuffixWithoutUnderscore, 1, 3),
            ("5abc", Int, SuffixWithoutUnderscore, 1, 4),
            ("1.5f32", Float, SuffixWithoutUnderscore, 3, 6),
            ("0xffu8", Int, SuffixWithoutUnderscore, 4, 6),
            // An exponent with no digit is no exponent.
            ("1e", Int, SuffixWithoutUnderscore, 1, 2),
            ("1ex", Int, SuffixWithoutUnderscore, 1, 3),
            ("5_foo", Int, UnknownSuffix, 2, 5),
            ("5_i0", Int, UnknownSuffix, 2, 4),
            ("5_u65", Int, UnknownSuffix, 2, 5),
            ("5_e", Int, UnknownSuffix, 2, 3),
            // An exponent, after digits that end in an underscore.
            ("5_e9", Float, MisplacedUnderscore, 1, 2),
            ("0xff_g", Int, UnknownSuffix, 5, 6),
            ("1.5_i32", Float, IntSuffixOnFloat, 4, 7),
            ("1e9_usize", Float, IntSuffixOnFloat, 4, 9),
            ("0b1_f32", Int, FloatSuffixOnPrefixed, 4, 7),
            ("0o7_f64", Int, FloatSuffixOnPrefixed, 4, 7),
            ("0x", Int, NoDigits, 0, 2),
            ("0x_", Int, NoDigits, 0, 3),
            ("0b_u8", Int, NoDigits, 0, 5),
            ("0o", Int, NoDigits, 0, 2),
            ("0b12", Int, InvalidDigit, 3, 4),
            ("0o18", Int, InvalidDigit, 3, 4),
            ("0b2", Int, NoDigits, 0, 3),
            ("5_", Int, MisplacedUnderscore, 1, 2),
            ("1__0", Int, MisplacedUnderscore, 1, 2),
            ("5__u8", Int, MisplacedUnderscore, 1, 2),
            ("0x_ff", Int, MisplacedUnderscore, 2, 3),
            ("0xff_", Int, MisplacedUnderscore, 4, 5),
            ("1_.5", Float, MisplacedUnderscore, 1, 2),
            ("1.5_", Float, MisplacedUnderscore, 3, 4),
            ("1_e9", Float, MisplacedUnderscore, 1, 2),
            ("1.5_e9", Float, MisplacedUnderscore, 3, 4),
            ("1e9_", Float, MisplacedUnderscore, 3, 4),
        ];
        for (text, kind, error, start, end) in cases {
            assert_eq!(
                scan(text),
                (kind, text.len(), Some((error, start, end))),
                "{text}"
            );
        }
    }

    #[test]
    fn a_number_is_scanned_from_its_own_start() {
        // "a + 5_u8;": the number is bytes 4..8.
        let number = Number::scan("a + 5_u8;", 4);
        assert_eq!(
            (number.kind, number.end, number.error),
            (TokenKind::Int, 8, None)
        );
        // An error's place counts from the text's start, not the number's.
        let number = Number::scan("a + 5u8", 4);
        assert_eq!(
            number.error,
            Some(SyntaxError {
                kind: SyntaxErrorKind::SuffixWithoutUnderscore,
                at: Span::new(5, 7)
            })
        );
    }
}
