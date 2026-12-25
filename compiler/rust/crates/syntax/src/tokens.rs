use alloc::string::String;
use alloc::vec::Vec;

use collections::{Id, index};
use source::Span;

use crate::error::SyntaxError;
use crate::escape;
use crate::lexer::Lexer;
use crate::node::TestKind;
use crate::token::{Token, TokenId, TokenKind};

/// The tokens of one text, a column a field. The last one is always `Eof`.
#[derive(Debug)]
pub struct Tokens {
    kinds: Vec<TokenKind>,
    starts: Vec<u32>,
}

/// Whether a name is `f16`, or a number has the suffix, which in hex is digits. `text` is up to the next token.
fn names_f16(text: &str) -> bool {
    let token = text.split_whitespace().next().unwrap_or_default();
    let is_number = token.starts_with(|c: char| c.is_ascii_digit());
    token == "f16" || is_number && token.ends_with("_f16") && !token.starts_with("0x")
}

impl Tokens {
    /// Lexes `text`, which is under 4 GiB, as a `SourceFile`'s is. Total: what is wrong goes to
    /// `errors` and the tokens around it still come out.
    pub fn lex(text: &str, errors: &mut Vec<SyntaxError>) -> Self {
        Lexer::run(text, errors)
    }

    /// Whether a file of the text `text` holds what the compiler in Hype alone checks: one of the
    /// words `async` and `await`, the library of an `extern`, a variable of one, a function that C
    /// calls or its type, the marker `@cases` of a test, or an `f16`. This one leaves it out of its package.
    pub fn leaves_out(text: &str) -> bool {
        use TokenKind as K;
        let Self { kinds, starts } = Self::lex(text, &mut Vec::new());
        kinds
            .iter()
            .enumerate()
            .any(|(at, kind)| match (kind, &kinds[at + 1..]) {
                (K::KwAsync | K::KwAwait, _)
                | (
                    K::KwExtern,
                    [K::StrStart | K::KwLet | K::KwMut, ..] | [K::KwFn, K::LParen, ..],
                ) => true,
                // One with a body, which starts on the line of the declaration.
                (K::KwExtern, [K::KwFn, rest @ ..]) => rest
                    .iter()
                    .take_while(|&&kind| kind != K::Newline)
                    .any(|&kind| kind == K::LBrace),
                (K::At, [K::Ident, _, ..]) => {
                    let name = index::to_usize(starts[at + 1])..index::to_usize(starts[at + 2]);
                    text[name].trim_end() == "cases"
                }
                (K::Ident | K::Int | K::Float, _)
                    if names_f16(
                        &text[index::to_usize(starts[at])..index::to_usize(starts[at + 1])],
                    ) =>
                {
                    true
                }
                // A `bench`, with or without an attribute or a comment above it.
                (K::Ident, [K::StrStart | K::BlockStart, ..])
                    if at == 0 || kinds[at - 1] == K::Newline =>
                {
                    let name = index::to_usize(starts[at])..index::to_usize(starts[at + 1]);
                    TestKind::of_word(text[name].trim_end()) == Some(TestKind::Bench)
                }
                _ => false,
            })
    }

    /// `text` with a space for each byte of its `impl` blocks for `f16`, so what is left stands where it did. They stand in
    /// the file of their trait, which this compiler needs. `None` where there is none.
    pub fn without_halves(text: &str) -> Option<String> {
        use TokenKind as K;
        let tokens = Self::lex(text, &mut Vec::new());
        let Self { kinds, starts } = &tokens;
        let start = |at: usize| index::to_usize(starts[at]);
        let mut left: Option<Vec<u8>> = None;
        let mut depth = 0_u32;
        // The `impl` of the item, and whether it is for an `f16`.
        let mut head = None;
        for (at, &kind) in kinds.iter().enumerate() {
            match kind {
                K::KwImpl if depth == 0 => head = Some((at, false)),
                K::KwFor if depth == 0 && kinds[at + 1] == K::Ident => {
                    if let Some((_, is_half)) = &mut head {
                        *is_half = names_f16(&text[start(at + 1)..start(at + 2)]);
                    }
                }
                K::LBrace => depth += 1,
                K::RBrace => {
                    depth = depth.saturating_sub(1);
                    if depth > 0 {
                        continue;
                    }
                    if let Some((from, true)) = head.take() {
                        let left = left.get_or_insert_with(|| text.as_bytes().to_vec());
                        for byte in &mut left[start(from)..=start(at)] {
                            if *byte != b'\n' {
                                *byte = b' ';
                            }
                        }
                    }
                }
                _ => {}
            }
        }
        left.map(|left| String::from_utf8(left).expect("each character is whole or gone"))
    }

    pub(crate) const fn new() -> Self {
        Self {
            kinds: Vec::new(),
            starts: Vec::new(),
        }
    }

    pub(crate) fn push(&mut self, kind: TokenKind, start: usize) {
        self.kinds.push(kind);
        self.starts.push(index::from_usize(start));
    }

    pub(crate) fn last_kind(&self) -> Option<TokenKind> {
        self.kinds.last().copied()
    }

    /// The count of tokens, the closing `Eof` among them.
    pub(crate) fn count(&self) -> u32 {
        index::from_usize(self.kinds.len())
    }

    pub(crate) fn kind_at(&self, index: u32) -> TokenKind {
        self.kinds[index::to_usize(index)]
    }

    /// The id of every token, in order.
    pub fn ids(&self) -> impl Iterator<Item = TokenId> + use<> {
        (0..self.count()).map(Id::new)
    }

    pub fn get(&self, id: TokenId) -> Token {
        let slot = index::to_usize(id.index());
        Token {
            kind: self.kinds[slot],
            start: self.starts[slot],
        }
    }

    /// Where the token is in `text`, the text these tokens were lexed from.
    pub fn span(&self, text: &str, id: TokenId) -> Span {
        let Token { kind, start } = self.get(id);
        Span::new(start, Lexer::token_end(text, kind, start))
    }

    /// Appends the text the token of a `StrText`, a `LineEnd` or a `Char` node stands for to
    /// `out`. The tree has no error, so every escape is whole.
    pub fn push_text(&self, text: &str, id: TokenId, out: &mut String) {
        let written = self.text(text, id);
        match self.get(id).kind {
            TokenKind::StrText | TokenKind::BlockText => escape::unescape(written, out),
            TokenKind::Char => escape::unescape(&written[1..written.len() - 1], out),
            TokenKind::BlockLine => out.push('\n'),
            kind => unreachable!("{kind:?} is no text of a string"),
        }
    }

    /// The token as written in `text`, the text these tokens were lexed from.
    pub fn text<'t>(&self, text: &'t str, id: TokenId) -> &'t str {
        let span = self.span(text, id);
        &text[index::to_usize(span.start())..index::to_usize(span.end())]
    }
}
