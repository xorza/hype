use collections::Id;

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
    /// A run of a string's text, its escapes as written.
    StrText,
    /// The `${` that opens a substitution in a string.
    SubstOpen,
    /// A substitution's format, from its `:` up to the closing `}`.
    FmtSpec,
    /// The `}` that closes a substitution.
    SubstClose,
    /// The `"` that closes a string.
    StrEnd,
    /// The `"` that opens a block, a text of several lines: the last on its line.
    BlockStart,
    /// A run of a line of a block, its escapes as written, with no white space its lines share.
    BlockText,
    /// A line end in a block, which its text has.
    BlockLine,
    /// The `"` that closes a block.
    BlockEnd,
    /// `///` and the rest of its line: what documents the item, field or variant below.
    Doc,
    /// `//!` and the rest of its line, at the top of a file: what documents its module.
    ModuleDoc,
    /// A line end that closes a statement.
    Newline,

    KwAsync,
    KwAwait,
    KwBreak,
    KwCatch,
    KwComptime,
    KwContinue,
    KwDefer,
    KwDyn,
    KwEffect,
    KwElse,
    KwEnum,
    KwExport,
    KwExtern,
    KwFail,
    KwFalse,
    KwFn,
    KwFor,
    KwIf,
    KwImpl,
    KwIn,
    KwIs,
    KwLet,
    KwLoop,
    KwMatch,
    KwMove,
    KwMut,
    KwPub,
    KwReturn,
    KwStatic,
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
    /// `...`, which stands for the arguments past an external function's last parameter.
    DotDotDot,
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
            "async" => Self::KwAsync,
            "await" => Self::KwAwait,
            "break" => Self::KwBreak,
            "catch" => Self::KwCatch,
            "comptime" => Self::KwComptime,
            "continue" => Self::KwContinue,
            "defer" => Self::KwDefer,
            "dyn" => Self::KwDyn,
            "effect" => Self::KwEffect,
            "else" => Self::KwElse,
            "enum" => Self::KwEnum,
            "export" => Self::KwExport,
            "extern" => Self::KwExtern,
            "fail" => Self::KwFail,
            "false" => Self::KwFalse,
            "fn" => Self::KwFn,
            "for" => Self::KwFor,
            "if" => Self::KwIf,
            "impl" => Self::KwImpl,
            "in" => Self::KwIn,
            "is" => Self::KwIs,
            "let" => Self::KwLet,
            "loop" => Self::KwLoop,
            "match" => Self::KwMatch,
            "move" => Self::KwMove,
            "mut" => Self::KwMut,
            "pub" => Self::KwPub,
            "return" => Self::KwReturn,
            "static" => Self::KwStatic,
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

    /// Whether this is a name or a keyword: what a manifest's key may be.
    pub(crate) const fn is_word(self) -> bool {
        matches!(self, Self::Ident)
            || (Self::KwAsync as u8 <= self as u8 && self as u8 <= Self::KwWith as u8)
    }

    /// The token as an error message names it.
    pub(crate) const fn describe(self) -> &'static str {
        match self {
            Self::Ident => "a name",
            Self::Underscore => "`_`",
            Self::Int | Self::Float => "a number",
            Self::Char => "a character literal",
            Self::StrStart => "a string",
            Self::StrText => "a string's text",
            Self::SubstOpen => "`${` in a string",
            Self::FmtSpec => "a format",
            Self::SubstClose => "`}` of a substitution",
            Self::StrEnd => "the end of a string",
            Self::BlockStart => "a block of text",
            Self::BlockText | Self::BlockLine => "a block's text",
            Self::BlockEnd => "the end of a block of text",
            Self::Doc | Self::ModuleDoc => "documentation",
            Self::Newline => "the end of the line",
            Self::Eof => "the end of the file",
            Self::Invalid => "an unknown character",
            Self::KwAsync => "`async`",
            Self::KwAwait => "`await`",
            Self::KwBreak => "`break`",
            Self::KwCatch => "`catch`",
            Self::KwComptime => "`comptime`",
            Self::KwContinue => "`continue`",
            Self::KwDefer => "`defer`",
            Self::KwDyn => "`dyn`",
            Self::KwEffect => "`effect`",
            Self::KwElse => "`else`",
            Self::KwEnum => "`enum`",
            Self::KwExport => "`export`",
            Self::KwExtern => "`extern`",
            Self::KwFail => "`fail`",
            Self::KwFalse => "`false`",
            Self::KwFn => "`fn`",
            Self::KwFor => "`for`",
            Self::KwIf => "`if`",
            Self::KwImpl => "`impl`",
            Self::KwIn => "`in`",
            Self::KwIs => "`is`",
            Self::KwLet => "`let`",
            Self::KwLoop => "`loop`",
            Self::KwMatch => "`match`",
            Self::KwMove => "`move`",
            Self::KwMut => "`mut`",
            Self::KwPub => "`pub`",
            Self::KwReturn => "`return`",
            Self::KwStatic => "`static`",
            Self::KwStruct => "`struct`",
            Self::KwTrait => "`trait`",
            Self::KwTrue => "`true`",
            Self::KwUnsafe => "`unsafe`",
            Self::KwUse => "`use`",
            Self::KwUses => "`uses`",
            Self::KwWhile => "`while`",
            Self::KwWith => "`with`",
            Self::LParen => "`(`",
            Self::RParen => "`)`",
            Self::LBracket => "`[`",
            Self::RBracket => "`]`",
            Self::LBrace => "`{`",
            Self::RBrace => "`}`",
            Self::Comma => "`,`",
            Self::Dot => "`.`",
            Self::DotDot => "`..`",
            Self::DotDotEq => "`..=`",
            Self::DotDotDot => "`...`",
            Self::Colon => "`:`",
            Self::At => "`@`",
            Self::Question => "`?`",
            Self::Arrow => "`->`",
            Self::FatArrow => "`=>`",
            Self::Eq => "`=`",
            Self::EqEq => "`==`",
            Self::Bang => "`!`",
            Self::BangEq => "`!=`",
            Self::Lt => "`<`",
            Self::LtEq => "`<=`",
            Self::Gt => "`>`",
            Self::GtEq => "`>=`",
            Self::Plus => "`+`",
            Self::PlusEq => "`+=`",
            Self::Minus => "`-`",
            Self::MinusEq => "`-=`",
            Self::Star => "`*`",
            Self::StarEq => "`*=`",
            Self::Slash => "`/`",
            Self::SlashEq => "`/=`",
            Self::Percent => "`%`",
            Self::PercentEq => "`%=`",
            Self::Amp => "`&`",
            Self::AmpAmp => "`&&`",
            Self::AmpEq => "`&=`",
            Self::Pipe => "`|`",
            Self::PipePipe => "`||`",
            Self::PipeEq => "`|=`",
            Self::Caret => "`^`",
            Self::CaretEq => "`^=`",
            Self::Shl => "`<<`",
            Self::ShlEq => "`<<=`",
            Self::Shr => "`>>`",
            Self::ShrEq => "`>>=`",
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
                | Self::BlockEnd
                | Self::KwTrue
                | Self::KwFalse
                | Self::RParen
                | Self::RBracket
                | Self::RBrace
                | Self::Question
                | Self::KwBreak
                | Self::KwContinue
                | Self::KwReturn
                | Self::KwStatic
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
