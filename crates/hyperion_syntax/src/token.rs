use hyperion_collections::Id;

/// What a token is. A keyword and a mark each have a kind of their own, so no later stage reads a
/// token's text to tell them apart.
#[repr(u8)]
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum TokenKind {
    /// A name: a letter or `_`, then letters, digits and `_`, all ASCII.
    Ident,
    /// `_` alone.
    Underscore,
    /// A number with no point and no exponent, its suffix included.
    Int,
    /// A number with a point or an exponent, its suffix included.
    Float,
    /// `'a'`, quotes included.
    Char,
    /// The `"` that opens a string.
    StrStart,
    /// A run of a string's text, its escapes and its `{{` and `}}` as written.
    StrText,
    /// The `{` that opens a substitution in a string.
    SubstOpen,
    /// A substitution's format, from its `:` up to the closing `}`.
    FmtSpec,
    /// The `}` that closes a substitution.
    SubstClose,
    /// The `"` that closes a string.
    StrEnd,
    /// A line end that closes a statement.
    Newline,

    KwBreak,
    KwCatch,
    KwComptime,
    KwContinue,
    KwDefer,
    KwDyn,
    KwEffect,
    KwElse,
    KwEnum,
    KwExtern,
    KwFail,
    KwFalse,
    KwFn,
    KwFor,
    KwIf,
    KwImpl,
    KwIn,
    KwLet,
    KwLoop,
    KwMatch,
    KwMove,
    KwMut,
    KwPub,
    KwReturn,
    KwStruct,
    KwTrait,
    KwTrue,
    KwUnsafe,
    KwUse,
    KwUses,
    KwWhile,
    KwWith,

    LParen,
    RParen,
    LBracket,
    RBracket,
    LBrace,
    RBrace,
    Comma,
    Dot,
    DotDot,
    DotDotEq,
    Colon,
    At,
    Question,
    /// `->`
    Arrow,
    /// `=>`
    FatArrow,
    Eq,
    EqEq,
    Bang,
    BangEq,
    Lt,
    LtEq,
    Gt,
    GtEq,
    Plus,
    PlusEq,
    Minus,
    MinusEq,
    Star,
    StarEq,
    Slash,
    SlashEq,
    Percent,
    PercentEq,
    Amp,
    AmpAmp,
    AmpEq,
    Pipe,
    PipePipe,
    PipeEq,
    Caret,
    CaretEq,
    Shl,
    ShlEq,
    Shr,
    ShrEq,

    /// The end of the text: the last token, once.
    Eof,
    /// A run of characters that start no token.
    Invalid,
}

impl TokenKind {
    /// The kind of a word: its keyword, `_`, or a name.
    pub(crate) fn of_word(word: &str) -> Self {
        match word {
            "_" => Self::Underscore,
            "break" => Self::KwBreak,
            "catch" => Self::KwCatch,
            "comptime" => Self::KwComptime,
            "continue" => Self::KwContinue,
            "defer" => Self::KwDefer,
            "dyn" => Self::KwDyn,
            "effect" => Self::KwEffect,
            "else" => Self::KwElse,
            "enum" => Self::KwEnum,
            "extern" => Self::KwExtern,
            "fail" => Self::KwFail,
            "false" => Self::KwFalse,
            "fn" => Self::KwFn,
            "for" => Self::KwFor,
            "if" => Self::KwIf,
            "impl" => Self::KwImpl,
            "in" => Self::KwIn,
            "let" => Self::KwLet,
            "loop" => Self::KwLoop,
            "match" => Self::KwMatch,
            "move" => Self::KwMove,
            "mut" => Self::KwMut,
            "pub" => Self::KwPub,
            "return" => Self::KwReturn,
            "struct" => Self::KwStruct,
            "trait" => Self::KwTrait,
            "true" => Self::KwTrue,
            "unsafe" => Self::KwUnsafe,
            "use" => Self::KwUse,
            "uses" => Self::KwUses,
            "while" => Self::KwWhile,
            "with" => Self::KwWith,
            _ => Self::Ident,
        }
    }

    /// Whether a line end after this token closes the statement: a name, a literal, a closing
    /// bracket, `?`, or a keyword that is a whole statement.
    pub(crate) const fn ends_statement(self) -> bool {
        matches!(
            self,
            Self::Ident
                | Self::Underscore
                | Self::Int
                | Self::Float
                | Self::Char
                | Self::StrEnd
                | Self::KwTrue
                | Self::KwFalse
                | Self::RParen
                | Self::RBracket
                | Self::RBrace
                | Self::Question
                | Self::KwBreak
                | Self::KwContinue
                | Self::KwReturn
        )
    }
}

/// One token: its kind and the offset of its first byte. Its end is not stored: lexing it again
/// from `start` finds it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Token {
    pub kind: TokenKind,
    pub start: u32,
}

pub type TokenId = Id<Token>;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_word_is_its_keyword_or_a_name() {
        assert_eq!(TokenKind::of_word("fn"), TokenKind::KwFn);
        assert_eq!(TokenKind::of_word("uses"), TokenKind::KwUses);
        assert_eq!(TokenKind::of_word("use"), TokenKind::KwUse);
        assert_eq!(TokenKind::of_word("_"), TokenKind::Underscore);
        for name in ["Fn", "fns", "f", "self", "Self", "__", "_x", "type", "i32"] {
            assert_eq!(TokenKind::of_word(name), TokenKind::Ident, "{name}");
        }
    }

    #[test]
    fn a_kind_is_one_byte() {
        assert_eq!(size_of::<TokenKind>(), 1);
    }
}
