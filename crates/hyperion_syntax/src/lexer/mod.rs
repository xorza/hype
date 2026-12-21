use alloc::vec::Vec;

use hyperion_collections::index;
use hyperion_source::Span;

use crate::error::{SyntaxError, SyntaxErrorKind};
use crate::escape::Escape;
use crate::number::Number;
use crate::token::TokenKind;
use crate::tokens::Tokens;

/// One run over a text, from its first byte to `Eof`.
pub(crate) struct Lexer<'t, 'e> {
    text: &'t str,
    pos: usize,
    mode: Mode,
    errors: &'e mut Vec<SyntaxError>,
}

/// What the bytes at `pos` are part of. `open` is the offset of the string's opening quote, for
/// the error where its line ends first.
#[derive(Clone, Copy)]
enum Mode {
    Code,
    /// A string's text.
    Text {
        open: usize,
    },
    /// A substitution in a string, with `depth` brackets open inside it. `DESIGN.md` allows no
    /// string inside one, so a mode does not nest.
    Subst {
        open: usize,
        depth: u32,
    },
}

impl<'t, 'e> Lexer<'t, 'e> {
    pub(crate) fn run(text: &'t str, errors: &'e mut Vec<SyntaxError>) -> Tokens {
        assert!(
            u32::try_from(text.len()).is_ok(),
            "a source text is under 4 GiB"
        );
        let mut lexer = Self {
            text,
            pos: 0,
            mode: Mode::Code,
            errors,
        };
        let mut tokens = Tokens::new();
        // A string cut off at its line's end closes the statement it is in, whatever its last
        // token, so the next line is read as a new one.
        let mut is_string_cut = false;
        // Every turn but the one that cuts a string off takes a byte or ends the loop.
        loop {
            if let Mode::Text { open } = lexer.mode {
                if lexer.is_at_line_end() {
                    lexer.end_open_string(open, lexer.pos);
                    is_string_cut = true;
                    continue;
                }
            } else {
                let line_end = lexer.skip_trivia();
                if let Mode::Subst { open, .. } = lexer.mode
                    && (line_end.is_some() || lexer.is_at_end())
                {
                    lexer.end_open_string(open, line_end.unwrap_or(text.len()));
                    is_string_cut = true;
                }
                let closes_statement = is_string_cut
                    || (tokens.last_kind().is_some_and(TokenKind::ends_statement)
                        && !matches!(lexer.byte(), Some(b'.' | b')' | b']')));
                if let Some(line_end) = line_end
                    && closes_statement
                {
                    tokens.push(TokenKind::Newline, line_end);
                }
                is_string_cut = false;
                if lexer.is_at_end() {
                    tokens.push(TokenKind::Eof, text.len());
                    return tokens;
                }
            }
            let start = lexer.pos;
            let kind = lexer.token();
            debug_assert!(lexer.pos > start);
            tokens.push(kind, start);
        }
    }

    /// Where the token of `kind` that starts at `start` ends: it is lexed again, and what is
    /// wrong with it was reported the first time.
    pub(crate) fn token_end(text: &'t str, kind: TokenKind, start: u32) -> u32 {
        let mode = match kind {
            TokenKind::Eof => return start,
            TokenKind::Newline
            | TokenKind::StrStart
            | TokenKind::StrEnd
            | TokenKind::SubstOpen
            | TokenKind::SubstClose => return start + 1,
            TokenKind::StrText => Mode::Text { open: 0 },
            TokenKind::FmtSpec => Mode::Subst { open: 0, depth: 0 },
            _ => Mode::Code,
        };
        let mut lexer = Lexer {
            text,
            pos: index::to_usize(start),
            mode,
            errors: &mut Vec::new(),
        };
        let again = lexer.token();
        debug_assert_eq!(again, kind);
        index::from_usize(lexer.pos)
    }

    fn byte(&self) -> Option<u8> {
        self.byte_at(self.pos)
    }

    fn byte_at(&self, at: usize) -> Option<u8> {
        self.text.as_bytes().get(at).copied()
    }

    const fn is_at_end(&self) -> bool {
        self.pos == self.text.len()
    }

    /// A string and a character literal close on their line, and a bare carriage return is no
    /// part of either.
    fn is_at_line_end(&self) -> bool {
        matches!(self.byte(), None | Some(b'\n' | b'\r'))
    }

    fn error(&mut self, kind: SyntaxErrorKind, start: usize, end: usize) {
        self.errors.push(SyntaxError {
            kind,
            at: Span::new(index::from_usize(start), index::from_usize(end)),
        });
    }

    fn end_open_string(&mut self, open: usize, line_end: usize) {
        self.error(SyntaxErrorKind::UnterminatedString, open, line_end);
        self.mode = Mode::Code;
    }

    /// Skips blanks, line ends and comments, and returns the first line end passed.
    fn skip_trivia(&mut self) -> Option<usize> {
        let mut line_end = None;
        while let Some(byte) = self.byte() {
            match byte {
                b' ' | b'\t' | b'\r' => self.pos += 1,
                b'\n' => {
                    line_end.get_or_insert(self.pos);
                    self.pos += 1;
                }
                b'/' if self.byte_at(self.pos + 1) == Some(b'/') => {
                    let rest = &self.text.as_bytes()[self.pos..];
                    self.pos += rest
                        .iter()
                        .position(|&byte| byte == b'\n')
                        .unwrap_or(rest.len());
                }
                _ => break,
            }
        }
        line_end
    }

    /// Takes the token at `pos`, which is its first byte, and moves the mode with it.
    fn token(&mut self) -> TokenKind {
        match self.mode {
            Mode::Code => {
                if self.byte() == Some(b'"') {
                    self.mode = Mode::Text { open: self.pos };
                    self.pos += 1;
                    TokenKind::StrStart
                } else {
                    self.code()
                }
            }
            Mode::Text { open } => self.string_piece(open),
            Mode::Subst { open, depth } => self.subst(open, depth),
        }
    }

    fn string_piece(&mut self, open: usize) -> TokenKind {
        match self.byte() {
            Some(b'"') => {
                self.pos += 1;
                self.mode = Mode::Code;
                return TokenKind::StrEnd;
            }
            Some(b'{') if self.byte_at(self.pos + 1) != Some(b'{') => {
                self.pos += 1;
                self.mode = Mode::Subst { open, depth: 0 };
                return TokenKind::SubstOpen;
            }
            _ => {}
        }
        while !self.is_at_line_end() {
            match self.text.as_bytes()[self.pos] {
                b'"' => break,
                b'{' if self.byte_at(self.pos + 1) != Some(b'{') => break,
                b'{' => self.pos += 2,
                b'}' if self.byte_at(self.pos + 1) == Some(b'}') => self.pos += 2,
                b'}' => {
                    self.error(SyntaxErrorKind::LoneBrace, self.pos, self.pos + 1);
                    self.pos += 1;
                }
                b'\\' => self.escape(),
                _ => self.pos += 1,
            }
        }
        TokenKind::StrText
    }

    fn escape(&mut self) {
        let escape = Escape::scan(self.text, self.pos);
        if let Err(kind) = escape.value {
            self.error(kind, self.pos, escape.end);
        }
        self.pos = escape.end;
    }

    fn subst(&mut self, open: usize, depth: u32) -> TokenKind {
        match (self.byte(), depth) {
            (Some(b'"'), _) => {
                // The parser reports the `}` that is missing.
                self.pos += 1;
                self.mode = Mode::Code;
                TokenKind::StrEnd
            }
            (Some(b'}'), 0) => {
                self.pos += 1;
                self.mode = Mode::Text { open };
                TokenKind::SubstClose
            }
            (Some(b':'), 0) => {
                while !self.is_at_line_end() && !matches!(self.byte(), Some(b'}' | b'"')) {
                    self.pos += 1;
                }
                TokenKind::FmtSpec
            }
            (Some(b'(' | b'[' | b'{'), _) => {
                self.mode = Mode::Subst {
                    open,
                    depth: depth + 1,
                };
                self.code()
            }
            (Some(b')' | b']' | b'}'), _) => {
                // A closing bracket with none open is the parser's to report.
                self.mode = Mode::Subst {
                    open,
                    depth: depth.saturating_sub(1),
                };
                self.code()
            }
            _ => self.code(),
        }
    }

    /// A token of code, which no mode changes: all but a `"`.
    fn code(&mut self) -> TokenKind {
        let start = self.pos;
        let byte = self.text.as_bytes()[start];
        match byte {
            b'a'..=b'z' | b'A'..=b'Z' | b'_' => {
                self.pos += self.count_while(|byte| byte.is_ascii_alphanumeric() || byte == b'_');
                TokenKind::of_word(&self.text[start..self.pos])
            }
            b'0'..=b'9' => {
                let number = Number::scan(self.text, start);
                self.errors.extend(number.error);
                self.pos = number.end;
                number.kind
            }
            b'\'' => self.char(),
            _ => {
                if let Some((kind, len)) = Self::mark(&self.text.as_bytes()[start..]) {
                    self.pos += len;
                    kind
                } else {
                    self.pos += self.count_while(|byte| !Self::starts_token_or_blank(byte));
                    self.error(SyntaxErrorKind::InvalidCharacter, start, self.pos);
                    TokenKind::Invalid
                }
            }
        }
    }

    fn count_while(&self, mut is_part: impl FnMut(u8) -> bool) -> usize {
        self.text.as_bytes()[self.pos..]
            .iter()
            .take_while(|&&byte| is_part(byte))
            .count()
    }

    /// Every byte of a character outside ASCII is above 127 and starts nothing, so a run of bytes
    /// that start nothing ends between characters.
    const fn starts_token_or_blank(byte: u8) -> bool {
        byte.is_ascii_alphanumeric()
            || matches!(byte, b' ' | b'\t' | b'\r' | b'\n' | b'_' | b'\'' | b'"')
            || Self::mark(&[byte]).is_some()
    }

    /// A character literal, from its opening quote to its closing one or its line's end.
    fn char(&mut self) -> TokenKind {
        let start = self.pos;
        self.pos += 1;
        let mut count = 0_u32;
        loop {
            if self.is_at_line_end() {
                self.error(SyntaxErrorKind::UnterminatedChar, start, self.pos);
                break;
            }
            match self.text.as_bytes()[self.pos] {
                b'\'' => {
                    self.pos += 1;
                    if count != 1 {
                        self.error(SyntaxErrorKind::NotOneChar, start, self.pos);
                    }
                    break;
                }
                b'\\' => self.escape(),
                _ => {
                    let c = self.text[self.pos..].chars().next().unwrap();
                    self.pos += c.len_utf8();
                }
            }
            count += 1;
        }
        TokenKind::Char
    }

    /// The longest mark `bytes` starts with, and its length.
    const fn mark(bytes: &[u8]) -> Option<(TokenKind, usize)> {
        use TokenKind as T;
        let second = if bytes.len() > 1 { bytes[1] } else { 0 };
        let third = if bytes.len() > 2 { bytes[2] } else { 0 };
        Some(match (bytes[0], second, third) {
            (b'(', ..) => (T::LParen, 1),
            (b')', ..) => (T::RParen, 1),
            (b'[', ..) => (T::LBracket, 1),
            (b']', ..) => (T::RBracket, 1),
            (b'{', ..) => (T::LBrace, 1),
            (b'}', ..) => (T::RBrace, 1),
            (b',', ..) => (T::Comma, 1),
            (b':', ..) => (T::Colon, 1),
            (b'@', ..) => (T::At, 1),
            (b'?', ..) => (T::Question, 1),
            (b'.', b'.', b'=') => (T::DotDotEq, 3),
            (b'.', b'.', _) => (T::DotDot, 2),
            (b'.', ..) => (T::Dot, 1),
            (b'=', b'=', _) => (T::EqEq, 2),
            (b'=', b'>', _) => (T::FatArrow, 2),
            (b'=', ..) => (T::Eq, 1),
            (b'!', b'=', _) => (T::BangEq, 2),
            (b'!', ..) => (T::Bang, 1),
            (b'<', b'<', b'=') => (T::ShlEq, 3),
            (b'<', b'<', _) => (T::Shl, 2),
            (b'<', b'=', _) => (T::LtEq, 2),
            (b'<', ..) => (T::Lt, 1),
            (b'>', b'>', b'=') => (T::ShrEq, 3),
            (b'>', b'>', _) => (T::Shr, 2),
            (b'>', b'=', _) => (T::GtEq, 2),
            (b'>', ..) => (T::Gt, 1),
            (b'+', b'=', _) => (T::PlusEq, 2),
            (b'+', ..) => (T::Plus, 1),
            (b'-', b'>', _) => (T::Arrow, 2),
            (b'-', b'=', _) => (T::MinusEq, 2),
            (b'-', ..) => (T::Minus, 1),
            (b'*', b'=', _) => (T::StarEq, 2),
            (b'*', ..) => (T::Star, 1),
            (b'/', b'=', _) => (T::SlashEq, 2),
            (b'/', ..) => (T::Slash, 1),
            (b'%', b'=', _) => (T::PercentEq, 2),
            (b'%', ..) => (T::Percent, 1),
            (b'&', b'&', _) => (T::AmpAmp, 2),
            (b'&', b'=', _) => (T::AmpEq, 2),
            (b'&', ..) => (T::Amp, 1),
            (b'|', b'|', _) => (T::PipePipe, 2),
            (b'|', b'=', _) => (T::PipeEq, 2),
            (b'|', ..) => (T::Pipe, 1),
            (b'^', b'=', _) => (T::CaretEq, 2),
            (b'^', ..) => (T::Caret, 1),
            _ => return None,
        })
    }
}

#[cfg(test)]
mod tests;
