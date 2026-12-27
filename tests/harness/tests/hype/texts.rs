//! What the parser of the compiler in C makes of texts. A test asks of thousands, so one run of
//! `compiler/c/tests/texts.c` answers for many.

use std::fmt::Write as _;
use std::process::Command;

use harness::{Fixture, Half, is_manifest_path, side_by_side};

use crate::bootstrap::BOOTSTRAP;
use crate::host::{HOST, executable_name};
use crate::run::{End, output_of};

/// The cases that hold nothing but what both compilers know.
pub(crate) const OF_BOTH: Half = Half::OfBoth(left_out);
/// The others, which the compiler in Hype alone is held to.
pub(crate) const OF_HYPE: Half = Half::OfHype(left_out);

/// A text, and the path that its errors name.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Text<'t> {
    pub(crate) path: &'t str,
    pub(crate) text: &'t str,
    pub(crate) is_manifest: bool,
}

impl<'t> Text<'t> {
    pub(crate) fn of_file(path: &'t str, text: &'t str) -> Self {
        Self {
            path,
            text,
            is_manifest: is_manifest_path(path),
        }
    }

    pub(crate) const fn module(text: &'t str) -> Self {
        Self {
            path: "",
            text,
            is_manifest: false,
        }
    }

    /// A file of a case, by its name there.
    pub(crate) fn of_case(name: &str, text: &'t str) -> Self {
        Self {
            is_manifest: Fixture::is_manifest(name),
            ..Self::module(text)
        }
    }
}

/// What is known of a text.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Facts {
    pub(crate) parses: bool,
    /// Whether it holds what the compiler in Hype alone has, for which the bootstrap leaves the
    /// file out of its package.
    pub(crate) is_left_out: bool,
    /// Whether a string of several lines is in it.
    pub(crate) has_block: bool,
}

/// What is left of an answer.
struct Answer<'t>(&'t str);

impl<'t> Answer<'t> {
    fn line(&mut self) -> &'t str {
        let (line, rest) = self.0.split_once('\n').unwrap();
        self.0 = rest;
        line
    }

    fn number(&mut self) -> usize {
        self.line().parse().unwrap()
    }

    /// A text behind its length.
    fn text(&mut self) -> String {
        let length = self.number();
        let (text, rest) = self.0.split_at(length);
        self.0 = rest;
        String::from(text)
    }
}

/// What `read` takes of the answer to `question` for each of the texts.
fn asked<T: Send>(question: &str, texts: &[Text<'_>], read: fn(&mut Answer<'_>) -> T) -> Vec<T> {
    const TEXTS_PER_RUN: usize = 512;
    let runs: Vec<&[Text<'_>]> = texts.chunks(TEXTS_PER_RUN).collect();
    let program = BOOTSTRAP.with_file_name(executable_name("texts", *HOST));
    let answers = side_by_side(&runs, |_, texts| {
        let mut input = String::new();
        for text in *texts {
            let grammar = if text.is_manifest { 'm' } else { 'f' };
            let length = text.text.len();
            write!(input, "{grammar} {length} {}\n{}", text.path, text.text).unwrap();
        }
        let output = output_of(Command::new(&program).arg(question), input.as_bytes());
        let errors = String::from_utf8_lossy(&output.stderr);
        assert_eq!(output.end, End::Status(0), "{question}: {errors}");
        let output = String::from_utf8(output.stdout).unwrap();
        let mut answer = Answer(&output);
        let read: Vec<T> = texts.iter().map(|_| read(&mut answer)).collect();
        assert_eq!(answer.0, "", "{question}");
        read
    });
    answers.into_iter().flatten().collect()
}

pub(crate) fn facts(texts: &[Text<'_>]) -> Vec<Facts> {
    asked("facts", texts, |answer| {
        let line = answer.line().as_bytes();
        let [parses, is_left_out, has_block] = line else {
            panic!("three facts: {line:?}")
        };
        let [parses, is_left_out, has_block] =
            [parses, is_left_out, has_block].map(|fact| *fact == b'1');
        Facts {
            parses,
            is_left_out,
            has_block,
        }
    })
}

/// The errors of each text as they print, and its tree.
#[expect(
    clippy::redundant_closure_for_method_calls,
    reason = "the method is of one lifetime, where the closure is of any"
)]
pub(crate) fn trees(texts: &[Text<'_>]) -> Vec<String> {
    asked("tree", texts, |answer| answer.text())
}

/// The runs of text in the strings of each module, but for those of a `panic`.
pub(crate) fn strings(texts: &[Text<'_>]) -> Vec<Vec<String>> {
    asked("strings", texts, |answer| {
        (0..answer.number()).map(|_| answer.text()).collect()
    })
}

/// How many levels the text that `nested` gives for a count of them has at most, so that it parses.
pub(crate) fn deepest(nested: impl Fn(usize) -> String) -> usize {
    let texts: Vec<String> = (1..=256).map(nested).collect();
    let texts: Vec<Text<'_>> = texts.iter().map(|text| Text::module(text)).collect();
    facts(&texts).partition_point(|facts| facts.parses)
}

fn left_out(texts: &[&str]) -> Vec<bool> {
    let texts: Vec<Text<'_>> = texts.iter().copied().map(Text::module).collect();
    let facts = facts(&texts).into_iter();
    facts.map(|facts| facts.is_left_out).collect()
}

#[test]
fn only_async_code_still_leaves_a_file_out() {
    let left_out = [
        ("async fn f() { }", true),
        ("fn f() { g(async || { }) }", true),
        ("fn f() { g().await() }", true),
        ("unsafe extern \"a.dll\" fn f()", false),
        ("unsafe extern fn f()", false),
        ("unsafe extern fn f(a: i32) -> i32 { a }", false),
        ("extern fn f(\n    a: i32,\n)\n        uses Out {\n}", false),
        ("unsafe extern fn f()\nfn g() { }", false),
        ("struct S { f: extern fn(i32) -> i32 }", false),
        ("@cases(3)\ntest \"a\" fn(a: u8) { }", false),
        ("@cases", false),
        ("@cases// A comment.\n", false),
        ("bench \"a\" fn(b: Bench) { }", false),
        ("fn f() { }\n// Of it.\nbench \"a\" { }", false),
        (
            "@when(bench)\nfn bench(bench: &Str) { bench(\"a\") }",
            false,
        ),
        ("fn f(a: &[f16]) { g(5_f16, 1.5_f16) }", false),
        ("// f16\nfn f() { g(\"f16\", \"${1.5}\") }", false),
        ("@casesof(3)\nfn cases() { }", false),
        // No word of the code.
        ("// async\nfn f() -> &Str { \"async extern\" }", false),
        ("fn asyncs(extern_: &Str) { }", false),
        ("", false),
    ];
    let given = facts(&left_out.map(|(text, _)| Text::module(text)));
    for ((text, is_left_out), facts) in left_out.into_iter().zip(given) {
        assert_eq!(facts.is_left_out, is_left_out, "{text:?}");
    }
}

#[test]
fn a_text_is_told_by_its_grammar_and_its_path() {
    let texts = [
        Text::module("fn f() { }"),
        Text::module("name = \"a.b\""),
        Text::of_file("a b/package.hype", "name = \"a.b\""),
        Text::of_file("a b/package.hype", "fn"),
        Text::module("let a = `"),
        Text::module(""),
    ];
    let parses: Vec<bool> = facts(&texts).iter().map(|facts| facts.parses).collect();
    assert_eq!(parses, [true, false, true, false, false, true]);
    let trees = trees(&texts);
    let first = trees[3].lines().next().unwrap();
    assert_eq!(
        first,
        "a b/package.hype:1:3: error: expected `=`, found the end of the file"
    );
    assert_eq!(trees[5], "File\n");
}

#[test]
fn the_strings_of_a_text_are_those_that_somebody_reads() {
    let texts = [
        "fn f() { g(\"a \\\"b\\\" ${c} d\"); panic(\"no ${c} one\") }",
        "",
        "let a = \"\n    one\n    two\n\"\n",
    ];
    let given = strings(&texts.map(Text::module));
    assert_eq!(given[0], ["a \"b\" ", " d"]);
    assert_eq!(given[1], [""; 0]);
    assert_eq!(given[2], ["one", "two"]);
}
