use alloc::string::String;
use alloc::vec::Vec;

use source::{Diagnostic, FileId, Location, Place, Severity, Span};

use crate::hidden;
use crate::node::TestKind;
use crate::parser::Parser;
use crate::token::TokenKind;

/// One thing wrong with the text, and where.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SyntaxError {
    pub kind: SyntaxErrorKind,
    pub at: Span,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SyntaxErrorKind {
    /// `U+FEFF` at the start of a file.
    ByteOrderMark,
    /// A character nobody sees, but a mark at the start.
    Hidden(char),
    /// Characters that start no token.
    InvalidCharacter,
    /// A string still open where its line ends.
    UnterminatedString,
    /// A `"` that ends its line, with none that starts a line as far in, at the first.
    UnterminatedBlock,
    /// A line of a block that does not start with the white space the first one starts with.
    BlockIndent,
    /// A substitution of a block still open where its line ends.
    UnterminatedSubst,
    /// `"""`.
    TripleQuotes,
    /// A `///` with nothing below it that is documented.
    StrayDoc,
    /// A `///` or a `//!` after something else on its line.
    DocAfterCode,
    /// A `//!` that is not at the top of its file.
    ModuleDocBelow,
    /// A character literal still open where its line ends.
    UnterminatedChar,
    /// A character literal that holds no character, or more than one.
    NotOneChar,
    /// A backslash before a character that names no escape.
    UnknownEscape,
    /// A `\x` or `\u` escape that is cut short or names no character.
    InvalidEscape,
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
    /// A token that cannot stand where it is.
    Expected {
        expected: Expected,
        found: TokenKind,
    },
    /// An attribute, `pub` or `export` before an item that takes none.
    Unmarkable,
    /// A second condition before an item.
    WhenTwice,
    /// A condition before what is no item of a module and none of an `impl` block.
    WhenPlace,
    /// `...` before another parameter.
    VariadicNotLast,
    /// `async`, `unsafe`, `extern`, `pub` or `export` before `fn`, after a word it stands before.
    WordOrder,
    /// Anything but `parent` in the parentheses after `pub`.
    PubOfOther,
    /// The name of a test that is empty, has a `${}` or a `\`, or takes more than a line, at
    /// its start.
    TestName(TestKind),
    /// The string after `extern` that names no library, at its quote.
    LibraryName,
    /// An item where a statement stands, in a body.
    ItemInBody,
    /// The fields of a variant in braces, at the `{`.
    VariantInBraces,
    /// `let mut n`, at the `mut`.
    LetMut,
    /// A name with no word before it in a statement that has none before its brackets, at the name.
    NameWithoutWord,
    /// The word of a name that one before the brackets is the word of already, at the second.
    SecondWord,
    /// An arm with no `,` after it, at the `=>` of the next, whose pattern was read as the end of it.
    ArmGoesOn,
    /// A `let` where a condition starts.
    LetCondition,
    /// `comptime match` among the members of a struct, the fields of a value, the arguments of a
    /// call or the arms of a `match`.
    ComptimeMatchInList,
    /// `comptime` among the arms of a `comptime match`.
    ComptimeInPickedArms,
    /// Less than two names in parentheses after `from`.
    FromInParens,
    /// `impl` before an effect of a `uses` list.
    ImplOfEffect,
    /// The parameters of an effect, at the `[`.
    GenericEffect,
    /// `[]` with nothing in it, after a name or an expression, at the `[`.
    EmptyBrackets,
    /// `()` after a variant that has no fields, at the `(`.
    EmptyFields,
    /// A comma after one value in parentheses, which is no list.
    CommaInParens,
    /// `.await()` after what is no call, at the `await`.
    AwaitOfNoCall,
    /// `a < b < c`: comparisons do not chain.
    ChainedComparison,
    /// `a..b..c`: ranges do not chain.
    ChainedRange,
    /// `-2.5.floor()`, at the `-`: whether it is of the number or of what follows is not told.
    MinusBeforeNumber,
    /// `a = b` where a value is taken, at the operator.
    AssignmentAsValue,
    /// An operator, a call, a field or a `?` right after a block that is an expression.
    AfterBlock,
    /// A fallback after `else` with an operator of its own, at its start.
    LongFallback,
    /// `!a == b` or `!a is P`, at the `!`.
    NotBeforeComparison,
    /// `--a` or `!!a`, at the first.
    OperatorTwice,
    /// Parentheses around a whole condition, pattern or type, or around others.
    NeedlessParens,
    /// `while true`.
    WhileTrue,
    /// `-> ()`, at the `(`.
    UnitResult,
    /// One name in the braces of a `use`, at the `{`.
    OneInBraces,
    /// A decimal number with a `0` before its other digits.
    LeadingZero,
    /// An exponent with an `E` or a `+`.
    ExponentForm,
    /// A `{` that no `}` closes, by how the lines are indented.
    Unclosed,
    /// Brackets, blocks and operators nested past the parser's bound, or a chain of operators
    /// longer than it.
    TooDeep,
}

/// What the parser was looking for where it found something else.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Expected {
    Token(TokenKind),
    /// A comma, or the token that closes the list.
    CommaOr(TokenKind),
    Item,
    Expression,
    /// A manifest's key: a name or a keyword.
    Key,
    /// The end of a statement or an item: its line's end.
    LineEnd,
}

impl SyntaxError {
    /// The error as a reader sees it, in `file`.
    pub fn diagnostic(&self, file: FileId) -> Diagnostic {
        Diagnostic {
            severity: Severity::Error,
            message: self.kind.message(),
            place: Place::Span(Location {
                file,
                span: self.at,
            }),
            notes: Vec::new(),
        }
    }
}

impl SyntaxErrorKind {
    fn message(self) -> String {
        let text = match self {
            Self::ByteOrderMark => {
                "this file starts with a byte order mark: run `hype fmt` to remove it"
            }
            Self::Hidden(c) => return hidden::message(c),
            Self::InvalidCharacter => "no token starts with this character",
            Self::UnterminatedString => "the string is not closed on its line",
            Self::UnterminatedBlock => {
                "the text is not closed: the `\"` that closes it starts a line as far in as this one"
            }
            Self::BlockIndent => {
                "the lines of a text start with the same white space, of spaces or of tabs"
            }
            Self::UnterminatedSubst => "the substitution is not closed on its line",
            Self::TripleQuotes => {
                "a text of several lines starts after a `\"` that ends its line, and a `\"` that \
                 starts a line as far in closes it"
            }
            Self::StrayDoc => {
                "`///` stands right before an item, a field or a variant, above its attributes"
            }
            Self::DocAfterCode => "documentation stands on a line of its own",
            Self::ModuleDocBelow => "`//!` stands at the top of a file, above everything else",
            Self::UnterminatedChar => "the character literal is not closed on its line",
            Self::NotOneChar => "a character literal holds exactly one character",
            Self::UnknownEscape => "no escape has this name",
            Self::InvalidEscape => "the escape is cut short or names no character",
            Self::NoDigits => "the number has no digit",
            Self::InvalidDigit => "the number's base has no such digit",
            Self::MisplacedUnderscore => {
                "an underscore in a number stands between two digits or before the suffix"
            }
            Self::SuffixWithoutUnderscore => "a number's suffix follows an underscore, as `5_u8`",
            Self::UnknownSuffix => "the suffix names no number type",
            Self::IntSuffixOnFloat => {
                "an integer type cannot follow a number with a point or an exponent"
            }
            Self::FloatSuffixOnPrefixed => "a float type cannot follow a number with a base prefix",
            Self::Unmarkable => "an attribute, `pub` or `export` cannot stand before this",
            Self::WhenTwice => {
                "one condition stands before an item: `@when(test && options.audio)`"
            }
            Self::WhenPlace => "a condition stands before an item that has a name, or an `impl`",
            Self::VariadicNotLast => "`...` is the last parameter",
            Self::WordOrder => {
                "the words before `fn` stand in one order: `pub async unsafe extern fn`"
            }
            Self::PubOfOther => {
                "`pub` takes `parent` alone, as `pub(parent)`: `pub` is seen in its package, and \
                 `export` in every one"
            }
            Self::TestName(TestKind::Bench) => {
                "a bench is named by a text of one line, which is not empty and has no \
                 `${}` and no `\\`"
            }
            Self::TestName(TestKind::Test) => {
                "a test is named by a text of one line, which is not empty and has no \
                 `${}` and no `\\`"
            }
            Self::LibraryName => {
                "a library is named by a text of one line, which is not empty and has no \
                 `${}` and no `\\`"
            }
            Self::Unclosed => "nothing closes this `{`",
            Self::ItemInBody => "an item cannot stand inside a body",
            Self::VariantInBraces => {
                "the fields of a variant stand in parentheses, as `Circle(r: f32)`"
            }
            Self::LetMut => "a variable is declared by `mut` alone, as `mut n = 1`",
            Self::NameWithoutWord => {
                "a new name takes a `let` or a `mut`, before it or before the brackets around it"
            }
            Self::SecondWord => {
                "this name has its `let` or `mut` already, before the brackets: where only some \
                 change, each name takes its own and the brackets none"
            }
            Self::ArmGoesOn => {
                "an arm ends with a `,`: with none, a line below that starts with `.` goes on with it"
            }
            Self::LetCondition => {
                "a condition tests a pattern by `is`, as `if find(id) is Some(p)`"
            }
            Self::ComptimeMatchInList => {
                "a `comptime match` stands in no list: as an argument it is written in \
                 parentheses, `f((comptime match x { … }))`"
            }
            Self::ComptimeInPickedArms => {
                "the arms of a `comptime match` are written out, with no `comptime` among them"
            }
            Self::FromInParens => {
                "one name after `from` stands alone, and several in parentheses, as `from (a, b)`"
            }
            Self::GenericEffect => {
                "an effect takes no generic parameters, as its name alone stands for what implements it"
            }
            Self::EmptyBrackets => "`[]` with nothing in it is left out",
            Self::EmptyFields => "a variant with no fields is written with no `()`",
            Self::CommaInParens => {
                "one value in parentheses takes no comma, and a tuple names its fields, as `(x: 1)`"
            }
            Self::ImplOfEffect => "an effect stands alone, as `uses Out`, or after `dyn`",
            Self::AwaitOfNoCall => {
                "`.await()` stands right after the call it waits for, as `fetch(url).await()`"
            }
            Self::ChainedComparison => "comparisons do not chain: put one of them in parentheses",
            Self::ChainedRange => "ranges do not chain: put one of them in parentheses",
            Self::MinusBeforeNumber => {
                "a `-` before a number that something follows takes parentheses: \
                 `(-2.5).floor()` or `-(2.5.floor())`"
            }
            Self::AssignmentAsValue => {
                "an assignment gives no value: it is a statement, or all that an arm or a closure does"
            }
            Self::AfterBlock => {
                "nothing goes on after the `}` of an expression: put the expression in \
                 parentheses, or give it a name"
            }
            Self::LongFallback => {
                "a fallback with an operator takes parentheses: `(x else a) || b` or `x else (a || b)`"
            }
            Self::NotBeforeComparison => {
                "a `!` before a comparison takes parentheses: `!(a == b)` or `(!a) == b`"
            }
            Self::OperatorTwice => {
                "`--` and `!!` are no operators, and two that undo each other say nothing"
            }
            Self::NeedlessParens => "these parentheses hold nothing apart: leave them out",
            Self::WhileTrue => "a loop with no condition is `loop { … }`",
            Self::UnitResult => "a function that returns nothing has no `-> ()`",
            Self::OneInBraces => "one name is used with no braces, as `use core.vec.Vec`",
            Self::LeadingZero => {
                "a number starts with no `0` before its digits: one in base 8 is `0o17`"
            }
            Self::ExponentForm => "an exponent is written `1e5` or `1e-5`",
            Self::TooDeep => {
                return alloc::format!(
                    "nested deeper than {} levels, a chain of operators counted by its length",
                    Parser::DEPTH_MAX
                );
            }
            Self::Expected { expected, found } => {
                let mut message = String::from("expected ");
                match expected {
                    Expected::Token(kind) => message.push_str(kind.describe()),
                    Expected::CommaOr(kind) => message.extend(["`,` or ", kind.describe()]),
                    Expected::Item => message.push_str("an item"),
                    Expected::Expression => message.push_str("an expression"),
                    Expected::Key => message.push_str("a key"),
                    Expected::LineEnd => message.push_str("the end of the line"),
                }
                message.extend([", found ", found.describe()]);
                return message;
            }
        };
        String::from(text)
    }
}
