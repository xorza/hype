use alloc::string::String;

use source::hidden_char::{self, BYTE_ORDER_MARK, CODE_DIGITS};

/// The character at `at` where no source text holds it as it is: a hidden one, but a tab and a line
/// end.
pub(crate) fn hidden_at(text: &str, at: usize) -> Option<char> {
    let mut chars = text[at..].chars();
    let c = chars.next()?;
    let is_wrong = match c {
        '\t' | '\n' => false,
        '\r' => chars.next() != Some('\n'),
        _ => hidden_char::is_hidden(c),
    };
    is_wrong.then_some(c)
}

/// What is wrong with the hidden character `c`.
pub(crate) fn message(c: char) -> String {
    let what = match c {
        '\r' => "is a carriage return with no line end after it",
        BYTE_ORDER_MARK => "is invisible",
        _ if hidden_char::turns_direction(c) => "is invisible and turns the text after it around",
        _ => "is a control character",
    };
    alloc::format!("U+{:0width$X} {what}", u32::from(c), width = CODE_DIGITS)
}
