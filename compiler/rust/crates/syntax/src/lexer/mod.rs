use alloc::vec::Vec;

use collections::index;
use source::Span;
use source::hidden_char::BYTE_ORDER_MARK;

use crate::error::{SyntaxError, SyntaxErrorKind};
use crate::escape::Escape;
use crate::hidden;
use crate::lexer::block::{Block, Opened};
use crate::number::Number;
use crate::token::TokenKind;
use crate::tokens::Tokens;

mod block;

/// One run over a text, from its first byte to `Eof`.
pub(crate) struct Lexer<'t, 'e> {
    text: &'t str,
    pos: usize,
    mode: Mode,
    /// The substitutions that hold the string `pos` is in, the outermost first. Each takes three
    /// bytes of the text at least, which bounds them.
    enclosing: Vec<Subst>,
    /// A text was cut off at its line's end, which closes the statement it is in, whatever its last
    /// token, so the next line is read as a new one.
    is_cut: bool,
    errors: &'e mut Vec<SyntaxError>,
}

/// What the bytes at `pos` are part of.
#[derive(Clone, Copy)]
enum Mode {
    Code,
    /// The text of a string or a block.
    Text(Quoted),
    Subst(Subst),
}

/// A substitution of `of`, whose `${` is at `open`, with `depth` brackets open inside it.
#[derive(Clone, Copy)]
struct Subst {
    of: Quoted,
    open: usize,
    depth: u32,
}

/// What a text stands in.
#[derive(Clone, Copy)]
enum Quoted {
    /// A string, whose opening quote is at `open`, for the error where its line ends first.
    Str {
        open: usize,
    },
    Block(Block),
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
            enclosing: Vec::new(),
            is_cut: false,
            errors,
        };
        lexer.report_hidden();
        let mut tokens = Tokens::new();
        // Every turn but the one that cuts a string off takes a byte or ends the loop.
        loop {
            if let Mode::Text(quoted) = lexer.mode {
                if let Quoted::Str { open } = quoted
                    && lexer.is_at_line_end()
                {
                    lexer.cut(quoted, open, lexer.pos);
                    continue;
                }
            } else {
                let line_end = lexer.skip_trivia();
                if let Mode::Subst(Subst { of, open, .. }) = lexer.mode
                    && (line_end.is_some() || lexer.is_at_end())
                {
                    lexer.cut(of, open, line_end.unwrap_or(text.len()));
                    if !lexer.is_cut {
                        continue;
                    }
                }
                let closes_statement = lexer.is_cut
                    || (tokens.last_kind().is_some_and(TokenKind::ends_statement)
                        && !lexer.continues_line());
                if let Some(line_end) = line_end
                    && closes_statement
                {
                    tokens.push(TokenKind::Newline, line_end);
                }
                lexer.is_cut = false;
                if lexer.is_at_end() {
                    tokens.push(TokenKind::Eof, text.len());
                    return tokens;
                }
            }
            let start = lexer.pos;
            if lexer.is_misplaced_doc(&tokens) {
                lexer.pos = lexer.line_end(start);
                continue;
            }
            let kind = lexer.token();
            debug_assert!(lexer.pos > start);
            tokens.push(kind, start);
        }
    }

    /// Reports every character of the text that nobody sees, in whatever it stands.
    fn report_hidden(&mut self) {
        let text = self.text;
        for (at, c) in text.char_indices() {
            if hidden::hidden_at(text, at).is_none() {
                continue;
            }
            let kind = if at == 0 && c == BYTE_ORDER_MARK {
                SyntaxErrorKind::ByteOrderMark
            } else {
                SyntaxErrorKind::Hidden(c)
            };
            self.error(kind, at, at + c.len_utf8());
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
            | TokenKind::BlockStart
            | TokenKind::BlockEnd
            | TokenKind::SubstClose => return start + 1,
            TokenKind::SubstOpen => return start + 2,
            TokenKind::BlockLine => {
                let is_return = text.as_bytes()[index::to_usize(start)] == b'\r';
                return start + 1 + u32::from(is_return);
            }
            TokenKind::StrText => Mode::Text(Quoted::Str { open: 0 }),
            TokenKind::FmtSpec => Mode::Subst(Subst {
                of: Quoted::Str { open: 0 },
                open: 0,
                depth: 0,
            }),
            _ => Mode::Code,
        };
        let mut errors = Vec::new();
        let mut lexer = Lexer {
            text,
            pos: index::to_usize(start),
            mode,
            enclosing: Vec::new(),
            is_cut: false,
            errors: &mut errors,
        };
        if kind == TokenKind::BlockText {
            lexer.text_run(Lexer::is_at_block_line_end);
            return index::from_usize(lexer.pos);
        }
        let again = lexer.token();
        debug_assert_eq!(again, kind);
        index::from_usize(lexer.pos)
    }

    /// Whether what starts here goes on with the line before it.
    fn continues_line(&self) -> bool {
        let rest = &self.text.as_bytes()[self.pos..];
        match rest {
            [b'.' | b')' | b']', ..] => true,
            [b'u', b's', b'e', b's', after @ ..] => {
                let is_longer = |&byte: &u8| byte.is_ascii_alphanumeric() || byte == b'_';
                !after.first().is_some_and(is_longer)
            }
            _ => false,
        }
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

    /// Ends what the line's end at `line_end` cuts: a string or a substitution of `of`, opened at
    /// `open`, and each that it stands in on the line. The outermost is reported. Code goes on
    /// there, or the text of a block.
    fn cut(&mut self, of: Quoted, open: usize, line_end: usize) {
        let (of, open) = match self.enclosing.first() {
            Some(outer) => (outer.of, outer.open),
            None => (of, open),
        };
        self.enclosing.clear();
        match of {
            Quoted::Str { open } => {
                self.error(SyntaxErrorKind::UnterminatedString, open, line_end);
                self.mode = Mode::Code;
                self.is_cut = true;
            }
            Quoted::Block(block) => {
                let end = Block::line_text_end(self.text, line_end);
                self.error(SyntaxErrorKind::UnterminatedSubst, open, end);
                self.mode = Mode::Text(of);
                self.pos = block.settled(self.text, end);
            }
        }
    }

    /// Whether documentation starts at `pos` where none may stand, which is reported: after
    /// something else on its line, or a `//!` below anything else.
    fn is_misplaced_doc(&mut self, tokens: &Tokens) -> bool {
        if let Mode::Text(_) = self.mode {
            return false;
        }
        let Some(kind) = self.doc_kind() else {
            return false;
        };
        let line = self.text[..self.pos].rfind('\n').map_or(0, |end| end + 1);
        let is_first = self.text[line..self.pos].char_indices().all(|(at, c)| {
            c.is_ascii_whitespace() || hidden::hidden_at(self.text, line + at).is_some()
        });
        let error = if !is_first {
            SyntaxErrorKind::DocAfterCode
        } else if kind == TokenKind::ModuleDoc
            && tokens
                .last_kind()
                .is_some_and(|last| last != TokenKind::ModuleDoc)
        {
            SyntaxErrorKind::ModuleDocBelow
        } else {
            return false;
        };
        self.error(error, self.pos, self.line_end(self.pos));
        true
    }

    /// The documentation that starts at `pos`, if one does: `//!`, or three slashes and no
    /// fourth.
    fn doc_kind(&self) -> Option<TokenKind> {
        let rest = &self.text.as_bytes()[self.pos..];
        if rest.starts_with(b"//!") {
            Some(TokenKind::ModuleDoc)
        } else if rest.starts_with(b"///") && rest.get(3) != Some(&b'/') {
            Some(TokenKind::Doc)
        } else {
            None
        }
    }

    /// Where the text of the line that `from` is on ends, before its line end.
    fn line_end(&self, from: usize) -> usize {
        Block::line_text_end(self.text, Block::line_break(self.text, from))
    }

    /// Skips blanks, line ends, comments and what nobody sees, and returns the first line end
    /// passed.
    fn skip_trivia(&mut self) -> Option<usize> {
        let mut line_end = None;
        while let Some(byte) = self.byte() {
            match byte {
                b' ' | b'\t' | b'\r' => self.pos += 1,
                b'\n' => {
                    line_end.get_or_insert(self.pos);
                    self.pos += 1;
                }
                b'/' if self.byte_at(self.pos + 1) == Some(b'/') && self.doc_kind().is_none() => {
                    self.pos = self.line_end(self.pos);
                }
                _ => match hidden::hidden_at(self.text, self.pos) {
                    Some(c) => self.pos += c.len_utf8(),
                    None => break,
                },
            }
        }
        line_end
    }

    /// Takes the token at `pos`, which is its first byte, and moves the mode with it.
    fn token(&mut self) -> TokenKind {
        match self.mode {
            Mode::Code => {
                if self.byte() != Some(b'"') {
                    self.code()
                } else if self.is_at_triple() {
                    self.triple()
                } else if Block::opens_at(self.text, self.pos) {
                    self.block()
                } else {
                    self.mode = Mode::Text(Quoted::Str { open: self.pos });
                    self.pos += 1;
                    TokenKind::StrStart
                }
            }
            Mode::Text(Quoted::Str { open }) => self.string_piece(open),
            Mode::Text(Quoted::Block(block)) => self.block_piece(block),
            Mode::Subst(subst) => self.subst(subst),
        }
    }

    fn is_at_subst(&self) -> bool {
        self.byte() == Some(b'$') && self.byte_at(self.pos + 1) == Some(b'{')
    }

    fn is_at_triple(&self) -> bool {
        self.text[self.pos..].starts_with(Block::TRIPLE)
    }

    /// Three quotes, and the text up to three more, as another language has it.
    fn triple(&mut self) -> TokenKind {
        let start = self.pos;
        self.pos = Block::triple_end(self.text, start);
        let end = start + Block::TRIPLE.len();
        self.error(SyntaxErrorKind::TripleQuotes, start, end);
        TokenKind::Invalid
    }

    /// The quote that opens a block, and the way to its first piece.
    fn block(&mut self) -> TokenKind {
        let open = self.pos;
        let opened = Block::open(self.text, open);
        if !matches!(opened, Opened::Closed(_)) {
            self.error(SyntaxErrorKind::UnterminatedBlock, open, open + 1);
        }
        match opened {
            Opened::Closed(block) | Opened::Misplaced(block) => {
                self.mode = Mode::Text(Quoted::Block(block));
                self.pos = block.line_start(self.text, Block::line_break(self.text, open) + 1);
                self.check_block_line(block);
            }
            Opened::Open { next } => {
                self.pos = next.max(open + 1);
                self.is_cut = true;
            }
        }
        TokenKind::BlockStart
    }

    fn block_piece(&mut self, block: Block) -> TokenKind {
        if self.pos == block.close {
            self.pos += 1;
            self.mode = Mode::Code;
            return TokenKind::BlockEnd;
        }
        if self.is_at_block_line_end() {
            let line_end = self.pos + usize::from(self.byte() == Some(b'\r'));
            self.pos = block.line_start(self.text, line_end + 1);
            self.check_block_line(block);
            return TokenKind::BlockLine;
        }
        if self.is_at_subst() {
            return self.open_subst(Quoted::Block(block));
        }
        self.text_run(Self::is_at_block_line_end);
        self.pos = block.settled(self.text, self.pos);
        TokenKind::BlockText
    }

    fn is_at_block_line_end(&self) -> bool {
        self.byte() == Some(b'\n')
            || self.byte() == Some(b'\r') && self.byte_at(self.pos + 1) == Some(b'\n')
    }

    /// Reports the line of `block` that `pos` starts the text of where the white space it
    /// starts with is not the block's.
    fn check_block_line(&mut self, block: Block) {
        if self.pos != block.close
            && !self.is_at_block_line_end()
            && !block.is_indented(self.text, self.pos)
        {
            let end = self.line_end(self.pos);
            self.error(SyntaxErrorKind::BlockIndent, self.pos, end);
        }
    }

    fn string_piece(&mut self, open: usize) -> TokenKind {
        match self.byte() {
            Some(b'"') => {
                self.pos += 1;
                self.mode = self.enclosing.pop().map_or(Mode::Code, Mode::Subst);
                return TokenKind::StrEnd;
            }
            _ if self.is_at_subst() => return self.open_subst(Quoted::Str { open }),
            _ => {}
        }
        self.text_run(|lexer| lexer.is_at_line_end() || lexer.byte() == Some(b'"'));
        TokenKind::StrText
    }

    /// Takes text up to a substitution or where `ends` says. A brace and a `$` alone are text.
    fn text_run(&mut self, ends: impl Fn(&Self) -> bool) {
        while !ends(self) && !self.is_at_subst() {
            if self.byte() == Some(b'\\') {
                self.escape();
            } else {
                self.pos += 1;
            }
        }
    }

    fn escape(&mut self) {
        let escape = Escape::scan(self.text, self.pos);
        if let Err(kind) = escape.value {
            self.error(kind, self.pos, escape.end);
        }
        self.pos = escape.end;
    }

    const fn open_subst(&mut self, of: Quoted) -> TokenKind {
        self.mode = Mode::Subst(Subst {
            of,
            open: self.pos,
            depth: 0,
        });
        self.pos += 2;
        TokenKind::SubstOpen
    }

    fn subst(&mut self, subst: Subst) -> TokenKind {
        let Subst { of, depth, .. } = subst;
        match (self.byte(), depth) {
            (Some(b'"'), _) => {
                if self.is_at_triple() {
                    return self.triple();
                }
                self.enclosing.push(subst);
                self.mode = Mode::Text(Quoted::Str { open: self.pos });
                self.pos += 1;
                TokenKind::StrStart
            }
            (Some(b'}'), 0) => {
                self.pos += 1;
                self.mode = Mode::Text(of);
                if let Quoted::Block(block) = of {
                    self.pos = block.settled(self.text, self.pos);
                }
                TokenKind::SubstClose
            }
            (Some(b':'), 0) => {
                while !self.is_at_line_end() && !matches!(self.byte(), Some(b'}' | b'"')) {
                    self.pos += 1;
                }
                TokenKind::FmtSpec
            }
            (Some(b'(' | b'[' | b'{'), _) => {
                let depth = depth + 1;
                self.mode = Mode::Subst(Subst { depth, ..subst });
                self.code()
            }
            (Some(b')' | b']' | b'}'), _) => {
                // A closing bracket with none open is the parser's to report.
                let depth = depth.saturating_sub(1);
                self.mode = Mode::Subst(Subst { depth, ..subst });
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
            b'/' if let Some(kind) = self.doc_kind() => {
                self.pos = self.line_end(start);
                kind
            }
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
            (b'.', b'.', b'.') => (T::DotDotDot, 3),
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
