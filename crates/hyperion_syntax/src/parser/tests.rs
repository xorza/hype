use alloc::string::String;
use alloc::vec::Vec;
use core::fmt::Write;

use hyperion_source::Span;

use crate::ast::Ast;
use crate::error::{Expected, SyntaxError, SyntaxErrorKind};
use crate::node::{BinaryOp, Node, NodeId, Shown};
use crate::parser::Parser;
use crate::token::TokenKind;

/// The tree of the one statement of `fn f() { … }` around `text`, with every operator's
/// operands in parentheses, so how they group is read off the text.
fn grouped(text: &str) -> String {
    let source = std::format!("fn f() {{ {text} }}");
    let ast = Ast::parse(&source);
    assert_eq!(ast.errors(), [], "{text}");
    let mut out = String::new();
    group(&ast, &source, statement(&ast), &mut out);
    out
}

fn statement(ast: &Ast) -> NodeId {
    let Node::File { items } = ast.node(ast.root()) else {
        panic!("the root is a file");
    };
    let Node::Fn { body, .. } = ast.node(ast.list(items)[0]) else {
        panic!("the item is a function");
    };
    let Node::Block { statements } = ast.node(body.unwrap()) else {
        panic!("the body is a block");
    };
    let [statement] = *ast.list(statements) else {
        panic!("the block holds one statement");
    };
    statement
}

fn group(ast: &Ast, source: &str, id: NodeId, out: &mut String) {
    let sub = |id, out: &mut String| group(ast, source, id, out);
    match ast.node(id) {
        Node::Binary { op, lhs, rhs } => {
            out.push('(');
            sub(lhs, out);
            write!(out, " {op:?} ").unwrap();
            sub(rhs, out);
            out.push(')');
        }
        Node::Unary { op, operand } => {
            write!(out, "({op:?} ").unwrap();
            sub(operand, out);
            out.push(')');
        }
        Node::Else { value, otherwise } => {
            out.push('(');
            sub(value, out);
            out.push_str(" else ");
            sub(otherwise, out);
            out.push(')');
        }
        Node::Try { value } => {
            out.push('(');
            sub(value, out);
            out.push_str(")?");
        }
        Node::Return { value: Some(value) } => {
            out.push_str("(return ");
            sub(value, out);
            out.push(')');
        }
        Node::Paren { inner } => {
            out.push('[');
            sub(inner, out);
            out.push(']');
        }
        _ => {
            let span = ast.span(source, id);
            out.push_str(&source[span.start() as usize..span.end() as usize]);
        }
    }
}

#[test]
fn each_operator_holds_tighter_than_the_one_below_it() {
    let cases = [
        // Each pair of neighbouring levels, the looser operator first and then second.
        ("a + b * c", "(a Add (b Mul c))"),
        ("a * b + c", "((a Mul b) Add c)"),
        ("a << b + c", "(a Shl (b Add c))"),
        ("a + b >> c", "((a Add b) Shr c)"),
        ("a & b << c", "(a BitAnd (b Shl c))"),
        ("a << b & c", "((a Shl b) BitAnd c)"),
        ("a ^ b & c", "(a BitXor (b BitAnd c))"),
        ("a & b ^ c", "((a BitAnd b) BitXor c)"),
        ("a | b ^ c", "(a BitOr (b BitXor c))"),
        ("a ^ b | c", "((a BitXor b) BitOr c)"),
        ("a == b | c", "(a Eq (b BitOr c))"),
        ("a | b != c", "((a BitOr b) Ne c)"),
        ("a && b < c", "(a And (b Lt c))"),
        ("a >= b && c", "((a Ge b) And c)"),
        ("a || b && c", "(a Or (b And c))"),
        ("a && b || c", "((a And b) Or c)"),
        ("a .. b || c", "(a Range (b Or c))"),
        ("a || b ..= c", "((a Or b) RangeInclusive c)"),
        ("a else b .. c", "(a else (b Range c))"),
        ("a .. b else c", "((a Range b) else c)"),
        ("a = b else c", "(a Assign (b else c))"),
        ("a else b = c", "((a else b) Assign c)"),
        // A bit operator binds tighter than a comparison, unlike C.
        ("a & b == c", "((a BitAnd b) Eq c)"),
        // The same level groups from the left; assignment and `else` from the right.
        ("a - b - c", "((a Sub b) Sub c)"),
        ("a / b * c % d", "(((a Div b) Mul c) Rem d)"),
        ("a = b = c", "(a Assign (b Assign c))"),
        ("a += b -= c", "(a AddAssign (b SubAssign c))"),
        ("a else b else c", "(a else (b else c))"),
        // A prefix operator holds tighter than any infix one, a postfix one tighter still.
        ("-a * b", "((Neg a) Mul b)"),
        ("!a && b", "((Not a) And b)"),
        ("-a.b", "(Neg a.b)"),
        ("&a[i]", "(Ref a[i])"),
        ("*p = 1", "((Deref p) Assign 1)"),
        ("-a?", "(Neg (a)?)"),
        ("- -a", "(Neg (Neg a))"),
        ("&&a", "(Ref (Ref a))"),
        ("&&mut a", "(Ref (RefMut a))"),
        ("&mut a", "(RefMut a)"),
        ("*mut u8", "(DerefMut u8)"),
        ("dyn Shape", "(Dyn Shape)"),
        ("(a + b) * c", "([(a Add b)] Mul c)"),
        ("a < (b < c)", "(a Lt [(b Lt c)])"),
        ("return a else b", "(return (a else b))"),
    ];
    for (text, expected) in cases {
        assert_eq!(grouped(text), expected, "{text}");
    }
}

#[test]
fn every_binary_operator_is_its_own() {
    use BinaryOp as B;
    let cases = [
        ("*", B::Mul),
        ("/", B::Div),
        ("%", B::Rem),
        ("+", B::Add),
        ("-", B::Sub),
        ("<<", B::Shl),
        (">>", B::Shr),
        ("&", B::BitAnd),
        ("^", B::BitXor),
        ("|", B::BitOr),
        ("==", B::Eq),
        ("!=", B::Ne),
        ("<", B::Lt),
        ("<=", B::Le),
        (">", B::Gt),
        (">=", B::Ge),
        ("&&", B::And),
        ("||", B::Or),
        ("..", B::Range),
        ("..=", B::RangeInclusive),
        ("=", B::Assign),
        ("+=", B::AddAssign),
        ("-=", B::SubAssign),
        ("*=", B::MulAssign),
        ("/=", B::DivAssign),
        ("%=", B::RemAssign),
        ("&=", B::BitAndAssign),
        ("|=", B::BitOrAssign),
        ("^=", B::BitXorAssign),
        ("<<=", B::ShlAssign),
        (">>=", B::ShrAssign),
    ];
    for (text, op) in cases {
        let source = std::format!("fn f() {{ a {text} b }}");
        let ast = Ast::parse(&source);
        assert_eq!(ast.errors(), [], "{text}");
        let Node::Binary { op: found, .. } = ast.node(statement(&ast)) else {
            panic!("{text} is a binary operator");
        };
        assert_eq!(found, op, "{text}");
    }
}

fn errors(text: &str) -> Vec<SyntaxError> {
    Ast::parse(text).errors().to_vec()
}

#[test]
fn comparisons_do_not_chain() {
    // The second `<` is byte 15.
    let source = "fn f() { a < b < c }";
    assert_eq!(
        errors(source),
        [SyntaxError {
            kind: SyntaxErrorKind::ChainedComparison,
            at: Span::new(15, 16)
        }]
    );
    // It is still a tree, grouped from the left.
    let ast = Ast::parse(source);
    let mut out = String::new();
    group(&ast, source, statement(&ast), &mut out);
    assert_eq!(out, "((a Lt b) Lt c)");

    assert_eq!(errors("fn f() { (a < b) < c }"), []);
    assert_eq!(errors("fn f() { a < b && c < d }"), []);
    assert_eq!(errors("fn f() { a == b == c }").len(), 1);
}

#[test]
fn a_brace_after_an_expression_opens_a_block() {
    let source = "fn f() { if x == limit { } }";
    let ast = Ast::parse(source);
    assert_eq!(ast.errors(), []);
    let Node::If {
        condition,
        then,
        otherwise: None,
    } = ast.node(statement(&ast))
    else {
        panic!("the statement is an `if` with no `else`");
    };
    assert!(matches!(
        ast.node(condition),
        Node::Binary {
            op: BinaryOp::Eq,
            ..
        }
    ));
    let Node::Block { statements } = ast.node(then) else {
        panic!("the braces are a block");
    };
    assert!(statements.is_empty());
}

#[test]
fn a_struct_value_and_a_call_are_one_shape() {
    let args = |text: &str| -> Vec<Node> {
        let source = std::format!("fn f() {{ {text} }}");
        let ast = Ast::parse(&source);
        assert_eq!(ast.errors(), [], "{text}");
        let Node::Call { callee, args } = ast.node(statement(&ast)) else {
            panic!("{text} is a call");
        };
        assert_eq!(ast.node(callee), Node::Name);
        ast.list(args).iter().map(|&arg| ast.node(arg)).collect()
    };
    // A label is what tells a struct value from a call.
    assert!(matches!(args("Point(x: 0)")[..], [Node::Labeled { .. }]));
    assert_eq!(args("f(x)"), [Node::Name]);
    assert_eq!(args("f()"), []);
    assert!(matches!(
        args("Point(x: 0, y: 1)")[..],
        [Node::Labeled { .. }, Node::Labeled { .. }]
    ));
}

#[test]
fn a_node_spans_its_first_token_to_its_last() {
    // `f(a, b)` is bytes 9..16 and the block bytes 7..18.
    let source = "fn g() { f(a, b) }";
    let ast = Ast::parse(source);
    let call = statement(&ast);
    assert_eq!(ast.span(source, call), Span::new(9, 16));
    let Node::Call { callee, args } = ast.node(call) else {
        panic!("the statement is a call");
    };
    assert_eq!(ast.span(source, callee), Span::new(9, 10));
    assert_eq!(ast.span(source, ast.list(args)[1]), Span::new(14, 15));
    assert_eq!(ast.span(source, ast.root()), Span::new(0, 18));
    // An empty file's root is its `Eof`.
    assert_eq!(
        Ast::parse("").span("", Ast::parse("").root()),
        Span::new(0, 0)
    );
}

#[test]
fn nesting_past_the_bound_is_one_error() {
    // A sixteenth of the stack the driver runs the compiler on: the stages after this one
    // walk the same depth.
    const STACK_BYTES: usize = 512 * 1024;

    // 300 parentheses are past the 256 levels; the error is at the one that passes it.
    let deep = std::format!("fn f() {{ {}a{} }}", "(".repeat(300), ")".repeat(300));
    let found = errors(&deep);
    assert_eq!(found.len(), 1, "{found:?}");
    assert_eq!(found[0].kind, SyntaxErrorKind::TooDeep);

    // The bound is exact. Under the root stand the function, its block, and then the chain or
    // the parentheses over one name: 2 + 253 + 1 levels are the 256 allowed, one more is not.
    for piece in [" + a", ".b", "?"] {
        let chain = |links: usize| std::format!("fn f() {{ a{} }}", piece.repeat(links));
        assert_eq!(errors(&chain(253)), [], "{piece}");
        assert_eq!(errors(&chain(254)).len(), 1, "{piece}");
    }
    let nested =
        |depth: usize| std::format!("fn f() {{ {}a{} }}", "(".repeat(depth), ")".repeat(depth));
    assert_eq!(errors(&nested(253)), []);
    assert_eq!(errors(&nested(254)).len(), 1);

    // 100 are not, of each kind of nesting.
    let cases = [
        std::format!("fn f() {{ {}a{} }}", "(".repeat(100), ")".repeat(100)),
        std::format!("fn f() {{ {}a{} }}", "[".repeat(100), "]".repeat(100)),
        std::format!("fn f() {{ {}a{} }}", "{ ".repeat(100), " }".repeat(100)),
        std::format!("fn f() {{ {}a }}", "-".repeat(200)),
        std::format!("fn f() {{ a{} }}", " = a".repeat(200)),
        std::format!("fn f() {{ a{} }}", " + a".repeat(200)),
        std::format!("fn f() {{ a{} }}", ".b".repeat(200)),
        std::format!("fn f() {{ {} {{ }} }}", "if a { } else ".repeat(200)),
    ];
    for case in cases {
        assert_eq!(errors(&case), []);
    }
    // Each kind of nesting is bounded: none overflows the stack.
    let cases = [
        std::format!("fn f() {{ {}a }}", "-".repeat(5000)),
        std::format!("fn f() {{ {}a }}", "{ ".repeat(5000)),
        std::format!("fn f() {{ {}a }}", "[".repeat(5000)),
        std::format!("fn f() {{ a{} }}", " = a".repeat(5000)),
        std::format!("fn f() {{ {} }}", "if a { } else ".repeat(5000)),
        "trait A { ".repeat(5000),
        std::format!("struct S {{ {} }}", "comptime for a in b { ".repeat(5000)),
        std::format!("fn f() {{ {} }}", "|a| ".repeat(5000)),
        std::format!("fn f() {{ {} }}", "|move ".repeat(5000)),
        std::format!("fn f() {{ {} }}", "f(".repeat(5000)),
        // A chain nests the tree by its length, with no bracket in it.
        std::format!("fn f() {{ a{} }}", " + a".repeat(5000)),
        std::format!("fn f() {{ a{} }}", ".b".repeat(5000)),
        std::format!("fn f() {{ a{} }}", "()".repeat(5000)),
        std::format!("fn f() {{ a{} }}", "[b]".repeat(5000)),
        std::format!("fn f() {{ a{} }}", "?".repeat(5000)),
        std::format!("fn f() {{ a{} }}", " else a".repeat(5000)),
    ];
    let parse = move || {
        for case in cases {
            let ast = Ast::parse(&case);
            assert!(
                ast.errors()
                    .iter()
                    .any(|error| error.kind == SyntaxErrorKind::TooDeep),
                "{:?}",
                &case[..40]
            );
            // The tree is walked as deep as it was built.
            assert_well_formed(&ast, &case);
        }
    };
    std::thread::Builder::new()
        .stack_size(STACK_BYTES)
        .spawn(parse)
        .unwrap()
        .join()
        .unwrap();
}

#[test]
fn what_is_missing_is_named() {
    // The `)` is missing where the `{` is, byte 12.
    assert_eq!(
        errors("fn f(a: i32 { }"),
        [SyntaxError {
            kind: SyntaxErrorKind::Expected {
                expected: Expected::CommaOr(TokenKind::RParen),
                found: TokenKind::LBrace
            },
            at: Span::new(12, 13)
        }]
    );
    // The lexer's error for a character is the only one at it.
    assert_eq!(
        errors("fn f() { a # }"),
        [SyntaxError {
            kind: SyntaxErrorKind::InvalidCharacter,
            at: Span::new(11, 12)
        }]
    );
}

#[test]
fn a_manifest_is_lines_of_key_and_value() {
    let source = "unsafe = true\nname = \"a\"\n";
    let ast = Ast::parse_manifest(source);
    assert_eq!(ast.errors(), []);
    let Node::Manifest { entries } = ast.node(ast.root()) else {
        panic!("the root is a manifest");
    };
    let keys: Vec<_> = ast
        .list(entries)
        .iter()
        .map(|&entry| {
            let Node::Entry { key, value } = ast.node(entry) else {
                panic!("a line is an entry");
            };
            (ast.tokens().text(source, key), ast.node(value))
        })
        .collect();
    assert!(matches!(
        keys[..],
        [("unsafe", Node::True), ("name", Node::Str { .. })]
    ));
    assert!(matches!(
        Ast::parse_manifest("").node(Ast::parse_manifest("").root()),
        Node::Manifest { entries } if entries.is_empty()
    ));
}

#[test]
fn design_md_examples_parse_clean() {
    let design = include_str!("../../../../DESIGN.md");
    let mut blocks = 0;
    for (nth, block) in design.split("```").enumerate() {
        // The odd pieces are inside a fence.
        if nth % 2 == 0 {
            continue;
        }
        // An example leaves a body out as `{ ... }`.
        let block = block.replace("{ ... }", "{ }");
        // An example is code, items and statements mixed, or a manifest.
        let code = Ast::parse_snippet(&block);
        let manifest = Ast::parse_manifest(&block);
        assert!(
            code.errors().is_empty() || manifest.errors().is_empty(),
            "{block}\n{:?}",
            code.errors()
        );
        blocks += 1;
    }
    assert!(blocks > 0);
}

/// A fixed sequence of numbers that look random: xorshift64*, so a run that fails fails again.
struct Random(u64);

impl Random {
    fn next(&mut self) -> u64 {
        self.0 ^= self.0 >> 12;
        self.0 ^= self.0 << 25;
        self.0 ^= self.0 >> 27;
        self.0.wrapping_mul(0x2545_f491_4f6c_dd1d)
    }

    /// A number under `bound`, which is not zero.
    fn below(&mut self, bound: usize) -> usize {
        usize::try_from(self.next() % u64::try_from(bound).unwrap()).unwrap()
    }

    /// A place in `text` between two characters, its ends included.
    fn boundary(&mut self, text: &str) -> usize {
        let mut at = self.below(text.len() + 1);
        while !text.is_char_boundary(at) {
            at -= 1;
        }
        at
    }

    /// `text` with a piece cut out, doubled, moved or replaced by a token.
    fn mutate(&mut self, text: &mut String) {
        const PIECES: [&str; 28] = [
            "{", "}", "(", ")", "[", "]", "\"", "'", "\n", " ", ",", ".", ":", "=", "=>", "|", "@",
            "?", "..", "fn", "if", "else", "comptime", "let", "x", "1_u8", "\\", "é",
        ];
        let (a, b) = (self.boundary(text), self.boundary(text));
        let (start, end) = (a.min(b), a.max(b));
        match self.below(5) {
            0 => text.replace_range(start..end, ""),
            1 => {
                let piece = String::from(&text[start..end]);
                text.insert_str(end, &piece);
            }
            2 => {
                let piece = String::from(&text[start..end]);
                text.replace_range(start..end, "");
                let at = self.boundary(text);
                text.insert_str(at, &piece);
            }
            3 => text.truncate(start),
            _ => text.insert_str(start, PIECES[self.below(PIECES.len())]),
        }
    }
}

/// What holds for the tree of any text.
fn assert_well_formed(ast: &Ast, text: &str) {
    let token_count = ast.tokens().count();
    let node_count = ast.root().index() + 1;
    let mut reached = alloc::vec![0_u32; node_count as usize];
    // Each node still to visit, with how many stand above it.
    let mut pending = alloc::vec![(ast.root(), 0_u16)];
    while let Some((id, above)) = pending.pop() {
        reached[id.index() as usize] += 1;
        // What lets a walk of the tree recurse.
        assert!(above <= Parser::DEPTH_MAX, "{text:?}");
        let (first, last) = ast.token_range(id);
        assert!(first <= last);
        assert!(last.index() < token_count);
        ast.node(id).fields(|_, shown| match shown {
            Shown::Node(Some(child)) => pending.push((child, above + 1)),
            Shown::List(list) => {
                pending.extend(ast.list(list).iter().map(|&child| (child, above + 1)));
            }
            Shown::Token(Some(token)) => assert!(token.index() < token_count),
            Shown::Token(None) | Shown::Node(None) | Shown::Tag(_) => {}
        });
    }
    // A tree: no node hangs under two parents, and each hangs under the root, but what an
    // `Error` node replaced, which is left where it was built.
    let times_min = u32::from(ast.errors().is_empty());
    for (index, &times) in reached.iter().enumerate() {
        let id = NodeId::new(u32::try_from(index).unwrap());
        assert!(
            (times_min..=1).contains(&times),
            "{:?} at {:?} is reached {times} times in {text:?}",
            ast.node(id),
            ast.span(text, id)
        );
    }
    assert!(matches!(
        ast.node(ast.root()),
        Node::File { .. } | Node::Manifest { .. }
    ));
    for error in ast.errors() {
        // A span that can be shown: inside the text, between characters.
        assert!(
            text.get(error.at.start() as usize..error.at.end() as usize)
                .is_some()
        );
    }
    ast.dump(text, &mut String::new());
}

#[test]
fn any_text_gives_a_tree() {
    const MUTANTS_PER_CASE: usize = 150;
    let mut random = Random(0x9e37_79b9_7f4a_7c15);
    let mut cases = 0;
    for folder in ["tests/syntax", "tests/manifest"] {
        let folder = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join(folder);
        let mut paths: Vec<_> = std::fs::read_dir(folder)
            .unwrap()
            .map(|entry| entry.unwrap().path())
            .filter(|path| {
                path.extension()
                    .is_some_and(|extension| extension == "hype")
            })
            .collect();
        // The order of a folder's entries is the system's, and the sequence must not be.
        paths.sort();
        for path in paths {
            let case = std::fs::read_to_string(path).unwrap();
            assert_well_formed(&Ast::parse(&case), &case);
            assert_well_formed(&Ast::parse_manifest(&case), &case);
            cases += 1;
            let mut text = case.clone();
            for nth in 0..MUTANTS_PER_CASE {
                // Mutations pile up for a while, then start over from the case.
                if nth % 10 == 0 {
                    text.clone_from(&case);
                }
                random.mutate(&mut text);
                assert_well_formed(&Ast::parse(&text), &text);
                assert_well_formed(&Ast::parse_manifest(&text), &text);
            }
        }
    }
    assert!(cases > 0);
}
