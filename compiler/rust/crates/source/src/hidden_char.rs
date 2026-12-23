/// The byte order mark, in UTF-8 three bytes.
pub const BYTE_ORDER_MARK: char = '\u{feff}';

/// The digits of the number of a hidden character: each is below U+10000.
pub const CODE_DIGITS: usize = 4;

/// Whether nobody sees `c` where it stands, or a terminal acts on it: a byte order mark, a control
/// character, and one that turns the direction of text.
pub const fn is_hidden(c: char) -> bool {
    c == BYTE_ORDER_MARK || c.is_control() || turns_direction(c)
}

/// Whether `c` is one of the nine that embed, override or isolate the direction of the text after
/// them ([UAX #9](https://www.unicode.org/reports/tr9/#Explicit_Directional_Formatting_Characters)).
pub const fn turns_direction(c: char) -> bool {
    matches!(c, '\u{202a}'..='\u{202e}' | '\u{2066}'..='\u{2069}')
}
