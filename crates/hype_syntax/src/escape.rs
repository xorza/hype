use alloc::string::String;

use crate::error::SyntaxErrorKind;

/// One escape of a string or a character literal, from its backslash.
#[derive(Debug, PartialEq, Eq)]
pub(crate) struct Escape {
    /// The offset after it. An escape that is wrong ends after the last byte that fits its form,
    /// and never passes its line's end.
    pub(crate) end: usize,
    pub(crate) value: Result<char, SyntaxErrorKind>,
}

impl Escape {
    /// The escape whose backslash is at `start`.
    pub(crate) fn scan(text: &str, start: usize) -> Self {
        debug_assert_eq!(text.as_bytes()[start], b'\\');
        let Some(c) = text[start + 1..].chars().next() else {
            return Self::unknown(start + 1);
        };
        let after = start + 1 + c.len_utf8();
        let value = match c {
            'n' => '\n',
            'r' => '\r',
            't' => '\t',
            '0' => '\0',
            '\\' | '"' | '\'' | '$' => c,
            'x' => return Self::byte(text, after),
            'u' => return Self::unicode(text, after),
            '\n' | '\r' => return Self::unknown(start + 1),
            _ => return Self::unknown(after),
        };
        Self {
            end: after,
            value: Ok(value),
        }
    }

    const fn unknown(end: usize) -> Self {
        Self {
            end,
            value: Err(SyntaxErrorKind::UnknownEscape),
        }
    }

    /// `\xNN`, from after the `x`: two hex digits that give an ASCII character, as a larger byte
    /// is no character of UTF-8 text.
    fn byte(text: &str, start: usize) -> Self {
        let end = start + Self::hex_digits(text, start, 2);
        let value = match u8::from_str_radix(&text[start..end], 16) {
            Ok(byte) if end == start + 2 && byte.is_ascii() => Ok(char::from(byte)),
            _ => Err(SyntaxErrorKind::InvalidEscape),
        };
        Self { end, value }
    }

    /// `\u{N}`, from after the `u`: one to six hex digits in braces that give a character.
    fn unicode(text: &str, start: usize) -> Self {
        let invalid = |end| Self {
            end,
            value: Err(SyntaxErrorKind::InvalidEscape),
        };
        let bytes = text.as_bytes();
        if bytes.get(start) != Some(&b'{') {
            return invalid(start);
        }
        let digits = start + 1;
        let close = digits + Self::hex_digits(text, digits, 6);
        if bytes.get(close) != Some(&b'}') {
            return invalid(close);
        }
        let value = u32::from_str_radix(&text[digits..close], 16)
            .ok()
            .and_then(char::from_u32);
        match value {
            Some(c) => Self {
                end: close + 1,
                value: Ok(c),
            },
            None => invalid(close + 1),
        }
    }

    /// The count of hex digits at `start`, `max` at most.
    fn hex_digits(text: &str, start: usize, max: usize) -> usize {
        text.as_bytes()[start..]
            .iter()
            .take(max)
            .take_while(|byte| byte.is_ascii_hexdigit())
            .count()
    }
}

/// Appends the text a `StrText` token stands for to `out`, each escape as its character.
/// `text` is the token's whole text, in a tree with no error, so every escape in it is whole.
pub(crate) fn unescape(text: &str, out: &mut String) {
    let mut rest = 0;
    while let Some(backslash) = text[rest..].find('\\') {
        let start = rest + backslash;
        out.push_str(&text[rest..start]);
        let escape = Escape::scan(text, start);
        out.push(
            escape
                .value
                .expect("a tree with no error holds whole escapes"),
        );
        rest = escape.end;
    }
    out.push_str(&text[rest..]);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_text_is_its_characters_with_each_escape_read() {
        let unescaped = |text: &str| {
            let mut out = String::from(">");
            unescape(text, &mut out);
            out
        };
        // What `out` held stays before it.
        assert_eq!(unescaped(""), ">");
        assert_eq!(unescaped("plain é"), ">plain é");
        assert_eq!(unescaped(r"\n"), ">\n");
        assert_eq!(unescaped(r"\\"), ">\\");
        assert_eq!(
            unescaped(r#"a\n\"b\u{e9} {x} $5 \${y}\x41"#),
            ">a\n\"bé {x} $5 ${y}A"
        );
    }

    #[test]
    fn every_escape_gives_its_character() {
        let cases = [
            (r"\n", '\n'),
            (r"\r", '\r'),
            (r"\t", '\t'),
            (r"\0", '\0'),
            (r"\\", '\\'),
            (r#"\""#, '"'),
            (r"\'", '\''),
            (r"\$", '$'),
            (r"\x41", 'A'),
            (r"\x00", '\0'),
            (r"\x7f", '\x7f'),
            (r"\x7F", '\x7f'),
            (r"\u{41}", 'A'),
            (r"\u{0}", '\0'),
            (r"\u{e9}", 'é'),
            (r"\u{1F600}", '😀'),
            (r"\u{10ffff}", '\u{10ffff}'),
            (r"\u{00E9}", 'é'),
        ];
        for (text, expected) in cases {
            let escape = Escape::scan(text, 0);
            assert_eq!(escape.value, Ok(expected), "{text}");
            assert_eq!(escape.end, text.len(), "{text}");
        }
    }

    #[test]
    fn a_wrong_escape_ends_where_its_form_does() {
        use SyntaxErrorKind::{InvalidEscape, UnknownEscape};
        let cases = [
            // No such escape: it takes the character, whole.
            (r"\q", 2, UnknownEscape),
            (r"\é!", 3, UnknownEscape),
            (r"\N", 2, UnknownEscape),
            // Nothing to take: the text or the line ends.
            ("\\", 1, UnknownEscape),
            ("\\\nn", 1, UnknownEscape),
            ("\\\r\n", 1, UnknownEscape),
            // One digit, none, and a byte past ASCII.
            (r"\x4", 3, InvalidEscape),
            (r"\x4g", 3, InvalidEscape),
            (r"\x", 2, InvalidEscape),
            (r"\xg1", 2, InvalidEscape),
            (r"\x80", 4, InvalidEscape),
            (r"\xff", 4, InvalidEscape),
            // No brace, no digit (the form is whole, so all of it is taken), no closing brace, a
            // seventh digit.
            (r"\u41", 2, InvalidEscape),
            (r"\u{}", 4, InvalidEscape),
            (r"\u{41", 5, InvalidEscape),
            (r"\u{41 }", 5, InvalidEscape),
            (r"\u{1234567}", 9, InvalidEscape),
            // A surrogate, and one past the last character.
            (r"\u{d800}", 8, InvalidEscape),
            (r"\u{110000}", 10, InvalidEscape),
        ];
        for (text, end, kind) in cases {
            let escape = Escape::scan(text, 0);
            assert_eq!(escape.value, Err(kind), "{text:?}");
            assert_eq!(escape.end, end, "{text:?}");
        }
    }

    #[test]
    fn an_escape_is_scanned_from_its_own_backslash() {
        // "ab\tc": the backslash is byte 2.
        assert_eq!(
            Escape::scan(r"ab\tc", 2),
            Escape {
                end: 4,
                value: Ok('\t')
            }
        );
    }
}
