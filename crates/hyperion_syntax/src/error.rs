use hyperion_source::Span;

/// One thing wrong with the text, and where.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SyntaxError {
    pub kind: SyntaxErrorKind,
    pub at: Span,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SyntaxErrorKind {
    /// Characters that start no token.
    InvalidCharacter,
    /// A string still open where its line ends.
    UnterminatedString,
    /// A character literal still open where its line ends.
    UnterminatedChar,
    /// A character literal that holds no character, or more than one.
    NotOneChar,
    /// A backslash before a character that names no escape.
    UnknownEscape,
    /// A `\x` or `\u` escape that is cut short or names no character.
    InvalidEscape,
    /// A `}` in a string's text that is not written `}}`.
    LoneBrace,
    /// A number with a base prefix and no digit after it.
    NoDigits,
    /// A digit its number's base does not have.
    InvalidDigit,
    /// An underscore that is not between two digits or before the suffix.
    MisplacedUnderscore,
    /// A number's suffix with no underscore before it.
    SuffixWithoutUnderscore,
    /// A number's suffix that names no number type.
    UnknownSuffix,
    /// An integer type after a number with a point or an exponent.
    IntSuffixOnFloat,
    /// A float type after a number with a base prefix.
    FloatSuffixOnPrefixed,
}
