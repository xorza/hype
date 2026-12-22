use alloc::vec::Vec;

use crate::token::TokenKind;
use crate::tokens::Tokens;

/// Whether `text` is written as a name is: one word, and neither a keyword nor `_`.
pub fn is_name(text: &str) -> bool {
    let mut errors = Vec::new();
    let tokens = Tokens::lex(text, &mut errors);
    let first = tokens.ids().next().expect("the closing `Eof`");
    tokens.get(first).kind == TokenKind::Ident && tokens.text(text, first) == text
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_name_is_one_word_and_no_keyword() {
        for name in ["a", "_private", "__", "Map", "world2", "a_b9", "Self"] {
            assert!(is_name(name), "{name}");
        }
        // Nothing, `_` and keywords; a digit first; what is more than a word, before it, in
        // it or after it; a letter no name is written with.
        let none = [
            "", "_", "fn", "uses", "true", "2d", "my-file", "a b", " a", "a ", "a\n", "a.b", "é",
            "e\u{301}",
        ];
        for name in none {
            assert!(!is_name(name), "{name:?}");
        }
    }
}
