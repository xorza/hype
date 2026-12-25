use alloc::string::String;
use alloc::vec::Vec;

use collections::index;
use source::Span;

use crate::error::{SyntaxError, SyntaxErrorKind};
use crate::token::TokenKind as K;
use crate::tokens::Tokens;

/// Every token but the closing `Eof`, as its kind and its text, and the errors.
fn lex(text: &str) -> (Vec<(K, &str)>, Vec<SyntaxError>) {
    let mut errors = Vec::new();
    let tokens = Tokens::lex(text, &mut errors);
    let mut pairs: Vec<_> = tokens
        .ids()
        .map(|id| (tokens.get(id).kind, tokens.text(text, id)))
        .collect();
    assert_eq!(pairs.pop(), Some((K::Eof, "")));
    let eof = tokens.ids().last().unwrap();
    assert_eq!(index::to_usize(tokens.get(eof).start), text.len());
    (pairs, errors)
}

fn tokens(text: &str) -> Vec<(K, &str)> {
    let (tokens, errors) = lex(text);
    assert_eq!(errors, [], "{text:?}");
    tokens
}

fn kinds(text: &str) -> Vec<K> {
    tokens(text).into_iter().map(|(kind, _)| kind).collect()
}

fn error(kind: SyntaxErrorKind, start: u32, end: u32) -> SyntaxError {
    SyntaxError {
        kind,
        at: Span::new(start, end),
    }
}

#[test]
fn text_with_no_token_is_eof_alone() {
    for text in ["", " ", "\n\n", "// a comment", "  // one\n\t// two\r\n"] {
        assert_eq!(tokens(text), [], "{text:?}");
    }
}

#[test]
fn every_word_and_mark_is_one_token() {
    let cases = [
        ("async", K::KwAsync),
        ("await", K::KwAwait),
        ("break", K::KwBreak),
        ("catch", K::KwCatch),
        ("comptime", K::KwComptime),
        ("continue", K::KwContinue),
        ("defer", K::KwDefer),
        ("dyn", K::KwDyn),
        ("effect", K::KwEffect),
        ("else", K::KwElse),
        ("enum", K::KwEnum),
        ("export", K::KwExport),
        ("extern", K::KwExtern),
        ("fail", K::KwFail),
        ("false", K::KwFalse),
        ("fn", K::KwFn),
        ("for", K::KwFor),
        ("if", K::KwIf),
        ("impl", K::KwImpl),
        ("in", K::KwIn),
        ("let", K::KwLet),
        ("loop", K::KwLoop),
        ("match", K::KwMatch),
        ("move", K::KwMove),
        ("mut", K::KwMut),
        ("pub", K::KwPub),
        ("return", K::KwReturn),
        ("static", K::KwStatic),
        ("struct", K::KwStruct),
        ("trait", K::KwTrait),
        ("true", K::KwTrue),
        ("unsafe", K::KwUnsafe),
        ("use", K::KwUse),
        ("uses", K::KwUses),
        ("while", K::KwWhile),
        ("with", K::KwWith),
        ("x", K::Ident),
        ("Player", K::Ident),
        ("snake_case_2", K::Ident),
        ("_x", K::Ident),
        ("__", K::Ident),
        ("self", K::Ident),
        ("Self", K::Ident),
        ("i32", K::Ident),
        ("iff", K::Ident),
        ("_", K::Underscore),
        ("7", K::Int),
        ("0xff_u8", K::Int),
        ("1.5", K::Float),
        ("1e9", K::Float),
        ("'a'", K::Char),
        ("(", K::LParen),
        (")", K::RParen),
        ("[", K::LBracket),
        ("]", K::RBracket),
        ("{", K::LBrace),
        ("}", K::RBrace),
        (",", K::Comma),
        (".", K::Dot),
        ("..", K::DotDot),
        ("..=", K::DotDotEq),
        ("...", K::DotDotDot),
        (":", K::Colon),
        ("@", K::At),
        ("?", K::Question),
        ("->", K::Arrow),
        ("=>", K::FatArrow),
        ("=", K::Eq),
        ("==", K::EqEq),
        ("!", K::Bang),
        ("!=", K::BangEq),
        ("<", K::Lt),
        ("<=", K::LtEq),
        (">", K::Gt),
        (">=", K::GtEq),
        ("+", K::Plus),
        ("+=", K::PlusEq),
        ("-", K::Minus),
        ("-=", K::MinusEq),
        ("*", K::Star),
        ("*=", K::StarEq),
        ("/", K::Slash),
        ("/=", K::SlashEq),
        ("%", K::Percent),
        ("%=", K::PercentEq),
        ("&", K::Amp),
        ("&&", K::AmpAmp),
        ("&=", K::AmpEq),
        ("|", K::Pipe),
        ("||", K::PipePipe),
        ("|=", K::PipeEq),
        ("^", K::Caret),
        ("^=", K::CaretEq),
        ("<<", K::Shl),
        ("<<=", K::ShlEq),
        (">>", K::Shr),
        (">>=", K::ShrEq),
    ];
    for (text, kind) in cases {
        assert_eq!(tokens(text), [(kind, text)], "{text}");
        // The same between blanks, and against a neighbour that is no part of it.
        let spaced = std::format!(" {text}\t");
        assert_eq!(tokens(&spaced), [(kind, text)], "{text}");
        let beside = std::format!("({text})");
        assert_eq!(
            tokens(&beside),
            [(K::LParen, "("), (kind, text), (K::RParen, ")")],
            "{text}"
        );
    }
}

#[test]
fn a_mark_is_the_longest_that_fits() {
    assert_eq!(kinds("...."), [K::DotDotDot, K::Dot]);
    assert_eq!(kinds("..=."), [K::DotDotEq, K::Dot]);
    assert_eq!(kinds("..=="), [K::DotDotEq, K::Eq]);
    assert_eq!(kinds("&&&"), [K::AmpAmp, K::Amp]);
    assert_eq!(kinds("|||"), [K::PipePipe, K::Pipe]);
    assert_eq!(kinds("-->"), [K::Minus, K::Arrow]);
    assert_eq!(kinds("==>"), [K::EqEq, K::Gt]);
    assert_eq!(kinds("!=="), [K::BangEq, K::Eq]);
    assert_eq!(kinds("<<<="), [K::Shl, K::LtEq]);
    assert_eq!(kinds(">>>="), [K::Shr, K::GtEq]);
    assert_eq!(kinds("a/b"), [K::Ident, K::Slash, K::Ident]);
    // Two slashes are a comment, wherever they stand.
    assert_eq!(kinds("a//b"), [K::Ident]);
    assert_eq!(kinds("a / /b"), [K::Ident, K::Slash, K::Slash, K::Ident]);
}

#[test]
fn lines_of_design_md() {
    assert_eq!(
        tokens("fn load(path: &Str) -> Result[Config, Error] uses Fs     // may read files"),
        [
            (K::KwFn, "fn"),
            (K::Ident, "load"),
            (K::LParen, "("),
            (K::Ident, "path"),
            (K::Colon, ":"),
            (K::Amp, "&"),
            (K::Ident, "Str"),
            (K::RParen, ")"),
            (K::Arrow, "->"),
            (K::Ident, "Result"),
            (K::LBracket, "["),
            (K::Ident, "Config"),
            (K::Comma, ","),
            (K::Ident, "Error"),
            (K::RBracket, "]"),
            (K::KwUses, "uses"),
            (K::Ident, "Fs"),
        ]
    );
    assert_eq!(
        tokens("let p: *mut u8 = raw_alloc(64_usize)"),
        [
            (K::KwLet, "let"),
            (K::Ident, "p"),
            (K::Colon, ":"),
            (K::Star, "*"),
            (K::KwMut, "mut"),
            (K::Ident, "u8"),
            (K::Eq, "="),
            (K::Ident, "raw_alloc"),
            (K::LParen, "("),
            (K::Int, "64_usize"),
            (K::RParen, ")"),
        ]
    );
    assert_eq!(
        tokens("@derive(Copy)\nstruct Vec2 { x: f32, y: f32 }\n"),
        [
            (K::At, "@"),
            (K::Ident, "derive"),
            (K::LParen, "("),
            (K::Ident, "Copy"),
            (K::RParen, ")"),
            (K::Newline, "\n"),
            (K::KwStruct, "struct"),
            (K::Ident, "Vec2"),
            (K::LBrace, "{"),
            (K::Ident, "x"),
            (K::Colon, ":"),
            (K::Ident, "f32"),
            (K::Comma, ","),
            (K::Ident, "y"),
            (K::Colon, ":"),
            (K::Ident, "f32"),
            (K::RBrace, "}"),
            (K::Newline, "\n"),
        ]
    );
    assert_eq!(
        tokens("let dmg = world.find(id)?.weapon()?.damage"),
        [
            (K::KwLet, "let"),
            (K::Ident, "dmg"),
            (K::Eq, "="),
            (K::Ident, "world"),
            (K::Dot, "."),
            (K::Ident, "find"),
            (K::LParen, "("),
            (K::Ident, "id"),
            (K::RParen, ")"),
            (K::Question, "?"),
            (K::Dot, "."),
            (K::Ident, "weapon"),
            (K::LParen, "("),
            (K::RParen, ")"),
            (K::Question, "?"),
            (K::Dot, "."),
            (K::Ident, "damage"),
        ]
    );
    assert_eq!(
        kinds("run(move || store(name.move()))"),
        [
            K::Ident,
            K::LParen,
            K::KwMove,
            K::PipePipe,
            K::Ident,
            K::LParen,
            K::Ident,
            K::Dot,
            K::KwMove,
            K::LParen,
            K::RParen,
            K::RParen,
            K::RParen,
        ]
    );
    assert_eq!(
        kinds("players.for_each(|p| total += p.hp)"),
        [
            K::Ident,
            K::Dot,
            K::Ident,
            K::LParen,
            K::Pipe,
            K::Ident,
            K::Pipe,
            K::Ident,
            K::PlusEq,
            K::Ident,
            K::Dot,
            K::Ident,
            K::RParen,
        ]
    );
    assert_eq!(
        kinds("Shape.Circle { r } => 3.14 * r * r,"),
        [
            K::Ident,
            K::Dot,
            K::Ident,
            K::LBrace,
            K::Ident,
            K::RBrace,
            K::FatArrow,
            K::Float,
            K::Star,
            K::Ident,
            K::Star,
            K::Ident,
            K::Comma,
        ]
    );
    assert_eq!(
        kinds("if v < r.min || v > r.max { return false }"),
        [
            K::KwIf,
            K::Ident,
            K::Lt,
            K::Ident,
            K::Dot,
            K::Ident,
            K::PipePipe,
            K::Ident,
            K::Gt,
            K::Ident,
            K::Dot,
            K::Ident,
            K::LBrace,
            K::KwReturn,
            K::KwFalse,
            K::RBrace,
        ]
    );
    assert_eq!(
        kinds("for i in 0..10_usize { q.hp -= 10_i32 }"),
        [
            K::KwFor,
            K::Ident,
            K::KwIn,
            K::Int,
            K::DotDot,
            K::Int,
            K::LBrace,
            K::Ident,
            K::Dot,
            K::Ident,
            K::MinusEq,
            K::Int,
            K::RBrace,
        ]
    );
}

/// Every fenced example of `DESIGN.md` lexes with nothing wrong and no token left unknown.
#[test]
fn design_md_examples_lex_clean() {
    let design = include_str!("../../../../../../docs/DESIGN.md");
    let mut blocks = 0;
    for (nth, block) in design.split("```").enumerate() {
        // The odd pieces are inside a fence.
        if nth % 2 == 1 {
            let (tokens, errors) = lex(block);
            assert_eq!(errors, [], "{block}");
            assert!(!tokens.is_empty(), "{block}");
            blocks += 1;
        }
    }
    assert!(blocks > 0);
}

#[test]
fn a_line_end_closes_a_statement_after_a_token_that_can_end_one() {
    let enders = [
        "a", "_", "1", "1.5", "'c'", "\"s\"", "true", "false", "f()", "a[0]", "{ }", "a?", "break",
        "continue", "return",
    ];
    for ender in enders {
        let text = std::format!("{ender}\nx");
        let kinds = kinds(&text);
        assert_eq!(kinds[kinds.len() - 2..], [K::Newline, K::Ident], "{ender}");
        assert_eq!(kinds.iter().filter(|&&kind| kind == K::Newline).count(), 1);
    }

    let openers = [
        "a +",
        "a,",
        "a =",
        "a =>",
        "f() ->",
        "a:",
        "f(",
        "a[",
        "{",
        "a.",
        "a ..",
        "a ..=",
        "fn",
        "let",
        "mut",
        "else",
        "a &&",
        "!",
        "@",
        "fail",
        "a <",
        "a >",
        "return a *",
        "a |",
        "in",
        "a +=",
        "use",
        "uses",
        "async",
        "await",
        "match",
        "if",
        "-",
    ];
    for opener in openers {
        let text = std::format!("{opener}\nx");
        assert!(!kinds(&text).contains(&K::Newline), "{opener}");
    }
}

#[test]
fn a_line_that_starts_with_a_dot_a_closing_bracket_or_uses_continues() {
    assert_eq!(
        kinds("let total = price\n    .scale(2_i32)\n    .round()\n"),
        [
            K::KwLet,
            K::Ident,
            K::Eq,
            K::Ident,
            K::Dot,
            K::Ident,
            K::LParen,
            K::Int,
            K::RParen,
            K::Dot,
            K::Ident,
            K::LParen,
            K::RParen,
            K::Newline,
        ]
    );
    assert_eq!(
        kinds("f(\n    a,\n    b\n)\n"),
        [
            K::Ident,
            K::LParen,
            K::Ident,
            K::Comma,
            K::Ident,
            K::RParen,
            K::Newline,
        ]
    );
    assert_eq!(kinds("[\n    a\n]"), [K::LBracket, K::Ident, K::RBracket]);
    assert_eq!(kinds("a\n..b"), [K::Ident, K::DotDot, K::Ident]);
    // A comment and blank lines between change nothing.
    assert_eq!(kinds("a\n\n  // c\n  .b"), [K::Ident, K::Dot, K::Ident]);
    // `uses` starts nothing of its own.
    assert_eq!(
        kinds("fn f()\n    // c\n    uses A"),
        [K::KwFn, K::Ident, K::LParen, K::RParen, K::KwUses, K::Ident,]
    );
    assert_eq!(kinds("a\nuses"), [K::Ident, K::KwUses]);
    for longer in ["uses_a", "uses1", "usesA", "use", "used"] {
        assert_eq!(kinds(&std::format!("a\n{longer}"))[1], K::Newline);
    }
    // A closing brace does not continue: a block's last statement ends at its line.
    assert_eq!(
        kinds("{\n    a\n}"),
        [K::LBrace, K::Ident, K::Newline, K::RBrace]
    );
    assert_eq!(
        kinds("a\n(b)"),
        [K::Ident, K::Newline, K::LParen, K::Ident, K::RParen]
    );
}

#[test]
fn a_newline_token_is_the_first_line_end_after_the_statement() {
    let starts = |text: &str| -> Vec<(K, u32)> {
        let mut errors = Vec::new();
        let tokens = Tokens::lex(text, &mut errors);
        assert_eq!(errors, []);
        tokens
            .ids()
            .map(|id| tokens.get(id))
            .map(|token| (token.kind, token.start))
            .collect()
    };
    // Blank lines and comments after a statement give one `Newline`, at the first line end.
    assert_eq!(
        starts("a // c\n\n// d\n\nb"),
        [(K::Ident, 0), (K::Newline, 6), (K::Ident, 14), (K::Eof, 15)]
    );
    // Of `\r\n` it is the `\n`.
    assert_eq!(
        starts("a\r\nb\r\n"),
        [
            (K::Ident, 0),
            (K::Newline, 2),
            (K::Ident, 3),
            (K::Newline, 5),
            (K::Eof, 6)
        ]
    );
    // None before the first token, and none where the text ends with no line end.
    assert_eq!(starts("\n\na"), [(K::Ident, 2), (K::Eof, 3)]);
}

#[test]
fn a_string_is_lexed_in_pieces() {
    assert_eq!(
        tokens(r#""hello""#),
        [
            (K::StrStart, "\""),
            (K::StrText, "hello"),
            (K::StrEnd, "\"")
        ]
    );
    assert_eq!(tokens(r#""""#), [(K::StrStart, "\""), (K::StrEnd, "\"")]);
    // Escapes stay in the text as written; a brace and a `$` alone are text, and `//` is no
    // comment in a string.
    assert_eq!(
        tokens(r#""a\n\"b\u{e9} {x} }{ $5 $ // é""#),
        [
            (K::StrStart, "\""),
            (K::StrText, r#"a\n\"b\u{e9} {x} }{ $5 $ // é"#),
            (K::StrEnd, "\""),
        ]
    );
    assert_eq!(
        tokens(r#"print("${p.name}: ${p.hp} hp")"#),
        [
            (K::Ident, "print"),
            (K::LParen, "("),
            (K::StrStart, "\""),
            (K::SubstOpen, "${"),
            (K::Ident, "p"),
            (K::Dot, "."),
            (K::Ident, "name"),
            (K::SubstClose, "}"),
            (K::StrText, ": "),
            (K::SubstOpen, "${"),
            (K::Ident, "p"),
            (K::Dot, "."),
            (K::Ident, "hp"),
            (K::SubstClose, "}"),
            (K::StrText, " hp"),
            (K::StrEnd, "\""),
            (K::RParen, ")"),
        ]
    );
    // One substitution: a `{` with no `$` before it and a `$` with no `{` after it open none.
    assert_eq!(
        tokens(r#""${a} {b} $c""#),
        [
            (K::StrStart, "\""),
            (K::SubstOpen, "${"),
            (K::Ident, "a"),
            (K::SubstClose, "}"),
            (K::StrText, " {b} $c"),
            (K::StrEnd, "\""),
        ]
    );
    // Braces around a substitution, and a `$` before one.
    assert_eq!(
        tokens(r#""{$${x}}""#),
        [
            (K::StrStart, "\""),
            (K::StrText, "{$"),
            (K::SubstOpen, "${"),
            (K::Ident, "x"),
            (K::SubstClose, "}"),
            (K::StrText, "}"),
            (K::StrEnd, "\""),
        ]
    );
    // A `$` that ends the text.
    assert_eq!(
        tokens(r#""a$""#),
        [(K::StrStart, "\""), (K::StrText, "a$"), (K::StrEnd, "\""),]
    );
    // `\$` keeps a `${` text.
    assert_eq!(
        tokens(r#""\${a}""#),
        [
            (K::StrStart, "\""),
            (K::StrText, r"\${a}"),
            (K::StrEnd, "\""),
        ]
    );
}

#[test]
#[expect(
    clippy::literal_string_with_formatting_args,
    reason = "Hype source, whose formats are written as Rust's"
)]
fn a_substitution_holds_brackets_and_a_format() {
    // The braces of a block inside one are its own: the last `}` closes the substitution.
    assert_eq!(
        kinds(r#""${if a { b } else { c }}""#),
        [
            K::StrStart,
            K::SubstOpen,
            K::KwIf,
            K::Ident,
            K::LBrace,
            K::Ident,
            K::RBrace,
            K::KwElse,
            K::LBrace,
            K::Ident,
            K::RBrace,
            K::SubstClose,
            K::StrEnd,
        ]
    );
    assert_eq!(
        tokens(r#""${price:.2} ${id:x}${n:5}""#),
        [
            (K::StrStart, "\""),
            (K::SubstOpen, "${"),
            (K::Ident, "price"),
            (K::FmtSpec, ":.2"),
            (K::SubstClose, "}"),
            (K::StrText, " "),
            (K::SubstOpen, "${"),
            (K::Ident, "id"),
            (K::FmtSpec, ":x"),
            (K::SubstClose, "}"),
            (K::SubstOpen, "${"),
            (K::Ident, "n"),
            (K::FmtSpec, ":5"),
            (K::SubstClose, "}"),
            (K::StrEnd, "\""),
        ]
    );
    // A colon inside brackets is the expression's own.
    assert_eq!(
        kinds(r#""${f(P(x: 1)):>4}""#),
        [
            K::StrStart,
            K::SubstOpen,
            K::Ident,
            K::LParen,
            K::Ident,
            K::LParen,
            K::Ident,
            K::Colon,
            K::Int,
            K::RParen,
            K::RParen,
            K::FmtSpec,
            K::SubstClose,
            K::StrEnd,
        ]
    );
    assert_eq!(
        tokens(r#""${a[i]}${'}'}""#),
        [
            (K::StrStart, "\""),
            (K::SubstOpen, "${"),
            (K::Ident, "a"),
            (K::LBracket, "["),
            (K::Ident, "i"),
            (K::RBracket, "]"),
            (K::SubstClose, "}"),
            (K::SubstOpen, "${"),
            (K::Char, "'}'"),
            (K::SubstClose, "}"),
            (K::StrEnd, "\""),
        ]
    );
}

/// The text a string's pieces stand for, all of it text.
fn text_of(text: &str) -> String {
    let mut errors = Vec::new();
    let tokens = Tokens::lex(text, &mut errors);
    assert_eq!(errors, [], "{text:?}");
    let mut out = String::new();
    for id in tokens.ids() {
        if let K::StrText | K::BlockText | K::BlockLine = tokens.get(id).kind {
            tokens.push_text(text, id, &mut out);
        }
    }
    out
}

#[test]
fn a_block_is_its_lines_less_the_white_space_they_share() {
    // A line end is one byte in the text, whichever the file has.
    let written = "\"\r\n  a\r\n\r\n   b \r\n\".len";
    assert_eq!(
        tokens(written),
        [
            (K::BlockStart, "\""),
            (K::BlockText, "a"),
            (K::BlockLine, "\r\n"),
            (K::BlockLine, "\r\n"),
            (K::BlockText, " b "),
            (K::BlockEnd, "\""),
            (K::Dot, "."),
            (K::Ident, "len"),
        ]
    );
    let cases = [
        (written, "a\n\n b "),
        ("\"\n\"", ""),
        ("  f(\"\n  \")", ""),
        // Blanks after the quote that opens it, and a blank line of any white space.
        ("\" \t\n \n\n\"", "\n"),
        ("\"\n\ta\n\t\tb\n\"", "a\n\tb"),
        // The least of the lines, wherever it is.
        ("\"\n    a\n  b\n   c\n\"", "  a\nb\n c"),
        // A blank line may have less than the others, and keeps what it has more.
        ("\"\n  a\n \n    \n\"", "a\n\n  "),
        // As far in as the line that opens it, wherever on that line it opens.
        ("  f(\"\n   a\n  \")", "a"),
        ("  f(\"\n   a\n    \"\n  \")", "a\n \""),
        // Its quotes are text, and nothing in it is a comment or documentation.
        (
            "\"\n \"a\" \"\" \"\"\" // /// $ {\n\"",
            "\"a\" \"\" \"\"\" // /// $ {",
        ),
        // Its escapes are those of a string.
        ("\"\n \\x20 \\\\n \\${a}\\n\\\"\n\"", "  \\n ${a}\n\""),
    ];
    for (written, text) in cases {
        assert_eq!(text_of(written), text, "{written:?}");
    }
    // Its end closes a statement, and two quotes open no block.
    assert_eq!(
        kinds("\"\n\"\n\"\""),
        [
            K::BlockStart,
            K::BlockEnd,
            K::Newline,
            K::StrStart,
            K::StrEnd
        ]
    );
}

#[test]
fn a_block_that_is_not_closed_ends_at_a_line_no_deeper() {
    use SyntaxErrorKind::{BlockIndent, UnterminatedBlock};
    // The quote is byte 4: what stands deeper is its text, and the line after a statement of its own.
    let (found, errors) = lex("x = \"\n  a\n\ny");
    assert_eq!(
        found,
        [
            (K::Ident, "x"),
            (K::Eq, "="),
            (K::BlockStart, "\""),
            (K::Newline, "\n"),
            (K::Ident, "y"),
        ]
    );
    assert_eq!(errors, [error(UnterminatedBlock, 4, 5)]);
    // A quote less far in closes it, and so does one behind other white space.
    for text in ["  \"\n    a\n \"", "\t\"\n\t\ta\n \""] {
        let (found, errors) = lex(text);
        let found: Vec<K> = found.into_iter().map(|(kind, _)| kind).collect();
        assert_eq!(
            found,
            [K::BlockStart, K::BlockText, K::BlockEnd],
            "{text:?}"
        );
        let at = u32::try_from(text.find('"').unwrap()).unwrap();
        assert_eq!(errors, [error(UnterminatedBlock, at, at + 1)], "{text:?}");
    }
    // With nothing below, the text has no more.
    assert_eq!(lex("\"").1, [error(UnterminatedBlock, 0, 1)]);
    assert_eq!(lex("\"\n  a").1, [error(UnterminatedBlock, 0, 1)]);
    // A tab is not the spaces of the first line: `b` is byte 8.
    assert_eq!(lex("\"\n  a\n\t\tb\n\"").1, [error(BlockIndent, 8, 9)]);
}

#[test]
fn three_quotes_are_one_mistake() {
    use SyntaxErrorKind::TripleQuotes;
    for text in ["\"\"\"\na\n\"\"\"", "\"\"\"a\"\"\"", "\"\"\"\"\n\"\"\"\""] {
        let (found, errors) = lex(text);
        assert_eq!(found, [(K::Invalid, text)]);
        assert_eq!(errors, [error(TripleQuotes, 0, 3)]);
    }
    // With none below that close it, only they are.
    let (found, errors) = lex("\"\"\"\nb");
    assert_eq!(found, [(K::Invalid, "\"\"\""), (K::Ident, "b")]);
    assert_eq!(errors, [error(TripleQuotes, 0, 3)]);
}

#[test]
fn documentation_is_a_token_a_line() {
    assert_eq!(
        tokens("//! a\r\n//!\n// b\n  /// c //\n///\n//// d\nx"),
        [
            (K::ModuleDoc, "//! a"),
            (K::ModuleDoc, "//!"),
            (K::Doc, "/// c //"),
            (K::Doc, "///"),
            (K::Ident, "x"),
        ]
    );
    // One that stands elsewhere is reported, and passed as a comment is.
    let (pairs, errors) = lex("x /// a\n//! b");
    assert_eq!(pairs, [(K::Ident, "x"), (K::Newline, "\n")]);
    assert_eq!(
        errors,
        [
            error(SyntaxErrorKind::DocAfterCode, 2, 7),
            error(SyntaxErrorKind::ModuleDocBelow, 8, 13)
        ]
    );
}

#[test]
fn what_is_wrong_in_a_string() {
    use SyntaxErrorKind::{InvalidEscape, UnknownEscape};
    // `\q` is bytes 2..4 and `\x9` bytes 7..10. The `}` between them is text.
    let (tokens, errors) = lex(r#""a\q }.\x9""#);
    assert_eq!(
        tokens,
        [
            (K::StrStart, "\""),
            (K::StrText, r"a\q }.\x9"),
            (K::StrEnd, "\""),
        ]
    );
    assert_eq!(
        errors,
        [error(UnknownEscape, 2, 4), error(InvalidEscape, 7, 10),]
    );
}

#[test]
fn a_substitution_holds_strings_that_hold_more() {
    let (tokens, errors) = lex(r#""a${f("}\"", "${b:x}")}c" d"#);
    assert_eq!(
        tokens,
        [
            (K::StrStart, "\""),
            (K::StrText, "a"),
            (K::SubstOpen, "${"),
            (K::Ident, "f"),
            (K::LParen, "("),
            (K::StrStart, "\""),
            (K::StrText, "}\\\""),
            (K::StrEnd, "\""),
            (K::Comma, ","),
            (K::StrStart, "\""),
            (K::SubstOpen, "${"),
            (K::Ident, "b"),
            (K::FmtSpec, ":x"),
            (K::SubstClose, "}"),
            (K::StrEnd, "\""),
            (K::RParen, ")"),
            (K::SubstClose, "}"),
            (K::StrText, "c"),
            (K::StrEnd, "\""),
            (K::Ident, "d"),
        ]
    );
    assert_eq!(errors, []);

    // Two quotes are an empty string, and three are nothing.
    let (tokens, errors) = lex(r#""${""}${"""}""#);
    assert_eq!(
        tokens,
        [
            (K::StrStart, "\""),
            (K::SubstOpen, "${"),
            (K::StrStart, "\""),
            (K::StrEnd, "\""),
            (K::SubstClose, "}"),
            (K::SubstOpen, "${"),
            (K::Invalid, r#"""""#),
            (K::SubstClose, "}"),
            (K::StrEnd, "\""),
        ]
    );
    assert_eq!(errors, [error(SyntaxErrorKind::TripleQuotes, 8, 11)]);
}

#[test]
fn a_string_open_at_its_line_end_is_cut_there() {
    use SyntaxErrorKind::UnterminatedString;
    // The quote is byte 8 and the line ends at byte 12: the next line is a statement of its own.
    let (tokens, errors) = lex("let s = \"abc\nlet t = 1_i32\n");
    assert_eq!(
        tokens,
        [
            (K::KwLet, "let"),
            (K::Ident, "s"),
            (K::Eq, "="),
            (K::StrStart, "\""),
            (K::StrText, "abc"),
            (K::Newline, "\n"),
            (K::KwLet, "let"),
            (K::Ident, "t"),
            (K::Eq, "="),
            (K::Int, "1_i32"),
            (K::Newline, "\n"),
        ]
    );
    assert_eq!(errors, [error(UnterminatedString, 8, 12)]);

    // Open in a substitution, before `\r\n`: the error runs to the `\n`, as trivia is skipped.
    let (tokens, errors) = lex("\"${a +\r\n.b");
    assert_eq!(
        tokens,
        [
            (K::StrStart, "\""),
            (K::SubstOpen, "${"),
            (K::Ident, "a"),
            (K::Plus, "+"),
            (K::Newline, "\n"),
            (K::Dot, "."),
            (K::Ident, "b"),
        ]
    );
    assert_eq!(errors, [error(UnterminatedString, 0, 7)]);

    // Open where the text ends, in each mode.
    assert_eq!(lex("\"ab").1, [error(UnterminatedString, 0, 3)]);
    assert_eq!(lex("\"${a").1, [error(UnterminatedString, 0, 4)]);
    assert_eq!(lex("\"${a:x").1, [error(UnterminatedString, 0, 6)]);
    assert_eq!(lex("\"${").1, [error(UnterminatedString, 0, 3)]);
    // The one that is not closed may be any of them, and the outermost is reported.
    assert_eq!(lex("\"${a + \"b\n").1, [error(UnterminatedString, 0, 9)]);
    assert_eq!(
        lex("\"${f(\"x\", \"${b\n").1,
        [error(UnterminatedString, 0, 14)]
    );
    // A backslash before the line end escapes nothing and does not join the lines.
    let (tokens, errors) = lex("\"a\\\nb");
    assert_eq!(
        tokens,
        [
            (K::StrStart, "\""),
            (K::StrText, "a\\"),
            (K::Newline, "\n"),
            (K::Ident, "b"),
        ]
    );
    assert_eq!(
        errors,
        [
            error(SyntaxErrorKind::UnknownEscape, 2, 3),
            error(UnterminatedString, 0, 3)
        ]
    );
}

#[test]
fn character_literals() {
    use SyntaxErrorKind::{NotOneChar, UnknownEscape, UnterminatedChar};
    for text in [
        "'a'",
        "'é'",
        r"'\n'",
        r"'\''",
        r"'\\'",
        "'\"'",
        r"'\u{1F600}'",
        "'{'",
        "' '",
    ] {
        assert_eq!(tokens(text), [(K::Char, text)], "{text}");
    }
    let cases = [
        ("''", "''", error(NotOneChar, 0, 2)),
        ("'ab'", "'ab'", error(NotOneChar, 0, 4)),
        (r"'a\n'", r"'a\n'", error(NotOneChar, 0, 5)),
        (r"'\q'", r"'\q'", error(UnknownEscape, 1, 3)),
        ("'a", "'a", error(UnterminatedChar, 0, 2)),
        ("'", "'", error(UnterminatedChar, 0, 1)),
    ];
    for (text, token, expected) in cases {
        let (tokens, errors) = lex(text);
        assert_eq!(tokens, [(K::Char, token)], "{text}");
        assert_eq!(errors, [expected], "{text}");
    }
    // Open at its line end: the next line is untouched.
    let (tokens, errors) = lex("'a + b\nc");
    assert_eq!(
        tokens,
        [(K::Char, "'a + b"), (K::Newline, "\n"), (K::Ident, "c")]
    );
    assert_eq!(errors, [error(UnterminatedChar, 0, 6)]);
}

#[test]
fn a_wrong_number_is_one_token_with_one_error() {
    use SyntaxErrorKind::{SuffixWithoutUnderscore, UnknownSuffix};
    // `5u8` is bytes 8..11.
    let (tokens, errors) = lex("let x = 5u8 + 0x1_f32 + 2_px");
    assert_eq!(
        tokens,
        [
            (K::KwLet, "let"),
            (K::Ident, "x"),
            (K::Eq, "="),
            (K::Int, "5u8"),
            (K::Plus, "+"),
            (K::Int, "0x1_f32"),
            (K::Plus, "+"),
            (K::Int, "2_px"),
        ]
    );
    assert_eq!(
        errors,
        [
            error(SuffixWithoutUnderscore, 9, 11),
            error(UnknownSuffix, 26, 28)
        ]
    );
    assert_eq!(
        kinds("5.drop() 1..2 1.5.x"),
        [
            K::Int,
            K::Dot,
            K::Ident,
            K::LParen,
            K::RParen,
            K::Int,
            K::DotDot,
            K::Int,
            K::Float,
            K::Dot,
            K::Ident,
        ]
    );
}

#[test]
fn characters_that_start_no_token_are_one_invalid_token() {
    use SyntaxErrorKind::InvalidCharacter;
    let (tokens, errors) = lex("a # b");
    assert_eq!(
        tokens,
        [(K::Ident, "a"), (K::Invalid, "#"), (K::Ident, "b")]
    );
    assert_eq!(errors, [error(InvalidCharacter, 2, 3)]);

    // "日" and "本" are three bytes each: the run is bytes 4..11.
    let (tokens, errors) = lex("x = 日本; y");
    assert_eq!(
        tokens,
        [
            (K::Ident, "x"),
            (K::Eq, "="),
            (K::Invalid, "日本;"),
            (K::Ident, "y"),
        ]
    );
    assert_eq!(errors, [error(InvalidCharacter, 4, 11)]);

    for text in ["#", "$", ";", "\\", "`", "~", "é", "\u{a0}"] {
        let (tokens, errors) = lex(text);
        assert_eq!(tokens, [(K::Invalid, text)], "{text:?}");
        let len = u32::try_from(text.len()).unwrap();
        assert_eq!(errors, [error(InvalidCharacter, 0, len)], "{text:?}");
    }
    // It is no token that ends a statement.
    assert_eq!(lex("#\na").0, [(K::Invalid, "#"), (K::Ident, "a")]);
}

#[test]
fn what_nobody_sees_is_told_of_and_passed_over() {
    use SyntaxErrorKind::{ByteOrderMark, Hidden};
    let letters = [(K::Ident, "a"), (K::Ident, "b")];
    for (text, tokens, errors) in [
        // A mark is three bytes, and what is after it on its line is the first there.
        (
            "\u{feff}a b",
            &letters[..],
            &[error(ByteOrderMark, 0, 3)][..],
        ),
        (
            "\u{feff}//! a",
            &[(K::ModuleDoc, "//! a")],
            &[error(ByteOrderMark, 0, 3)],
        ),
        ("a\u{feff}b", &letters, &[error(Hidden('\u{feff}'), 1, 4)]),
        ("a\u{0}b", &letters, &[error(Hidden('\0'), 1, 2)]),
        ("a\u{7f}b", &letters, &[error(Hidden('\u{7f}'), 1, 2)]),
        ("a\u{85}b", &letters, &[error(Hidden('\u{85}'), 1, 3)]),
        ("a\rb", &letters, &[error(Hidden('\r'), 1, 2)]),
        ("a\tb", &letters, &[]),
        (
            "// \u{202a}\u{202e}",
            &[],
            &[
                error(Hidden('\u{202a}'), 3, 6),
                error(Hidden('\u{202e}'), 6, 9),
            ],
        ),
        (
            "// \u{2066}\u{2069}",
            &[],
            &[
                error(Hidden('\u{2066}'), 3, 6),
                error(Hidden('\u{2069}'), 6, 9),
            ],
        ),
        // Their neighbours are seen, or turn nothing.
        ("// \u{2029}\u{202f}\u{2065}\u{206a}\u{a0}", &[], &[]),
        (
            "\"\u{202e}\"",
            &[
                (K::StrStart, "\""),
                (K::StrText, "\u{202e}"),
                (K::StrEnd, "\""),
            ],
            &[error(Hidden('\u{202e}'), 1, 4)],
        ),
        (
            "'\u{1}'",
            &[(K::Char, "'\u{1}'")],
            &[error(Hidden('\u{1}'), 1, 2)],
        ),
        ("'\\u{202e}'", &[(K::Char, "'\\u{202e}'")], &[]),
    ] {
        assert_eq!(lex(text), (tokens.to_vec(), errors.to_vec()), "{text:?}");
    }
}

#[test]
fn a_file_is_left_out_by_a_word_what_is_of_c_the_cases_of_a_test_a_bench_or_an_f16() {
    let left_out = [
        ("async fn f() { }", true),
        ("fn f() { g(async || { }) }", true),
        ("fn f() { g().await() }", true),
        ("unsafe extern \"a.dll\" fn f()", true),
        ("unsafe extern fn f()", false),
        ("unsafe extern fn f(a: i32) -> i32 { a }", true),
        ("extern fn f(\n    a: i32,\n)\n        uses Out {\n}", true),
        ("unsafe extern fn f()\nfn g() { }", false),
        ("struct S { f: extern fn(i32) -> i32 }", true),
        ("@cases(3)\ntest \"a\" fn(a: u8) { }", true),
        ("@cases", true),
        ("@cases// A comment.\n", true),
        ("bench \"a\" fn(b: Bench) { }", true),
        ("fn f() { }\n// Of it.\nbench \"a\" { }", true),
        (
            "@when(bench)\nfn bench(bench: &Str) { bench(\"a\") }",
            false,
        ),
        ("fn f(a: &[f16]) { }", true),
        ("f16// A comment.", true),
        ("1.5_f16// A comment.", true),
        ("1//5_f16", false),
        ("fn f() { g(1.5_f16) }", true),
        ("fn f() { g(5_f16) }", true),
        ("let a = 2.5e-3_f16 // It.\n", true),
        ("fn f(a_f16: u8) { }", false),
        // No digits of an `f16`: a number in hex.
        ("fn f() { g(0x5_f16, 1.5_f32, F16, f160) }", false),
        ("// f16\nfn f() { g(\"f16\", \"${1.5}\") }", false),
        ("@casesof(3)\nfn cases() { }", false),
        // No word of the code.
        ("// async\nfn f() -> &Str { \"async extern\" }", false),
        ("fn asyncs(extern_: &Str) { }", false),
        ("", false),
    ];
    for (text, is_left_out) in left_out {
        assert_eq!(Tokens::leaves_out(text), is_left_out, "{text:?}");
    }
}

#[test]
fn an_impl_for_an_f16_is_blank_and_what_is_beside_it_stays_where_it_was() {
    let texts = [
        (
            "impl A for u8 { }\nimpl A for f16 {\n    fn a() { if b { 'é' } }\n}\nfn c() { }",
            Some(
                "impl A for u8 { }\n                \n                            \n \nfn c() { }",
            ),
        ),
        ("impl[T] A[T] for f16 { }", Some("                        ")),
        // One the file is left out by.
        ("impl f16 { }", None),
        ("impl A for u8 { fn a() { for f16 in b { } } }", None),
        ("fn a() { for f16 in b { } }", None),
        ("impl A[f16] for u8 { }", None),
        ("}", None),
        ("impl A for f16 {", None),
        ("", None),
    ];
    for (text, left) in texts {
        assert_eq!(Tokens::without_halves(text).as_deref(), left, "{text:?}");
    }
}
