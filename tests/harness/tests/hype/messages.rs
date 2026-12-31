//! What an error says is read by somebody in some test: a wording that none prints is one nobody has
//! seen. The compiler in Hype has every error the bootstrap has.

use std::fs;
use std::iter::Peekable;
use std::path::Path;
use std::str::Chars;

use harness::{Suite, hype_files, repository};

use crate::asked::Compiler;
use crate::compiler::files_below;
use crate::texts::{Text, strings};

/// What a file of the compiler starts its tests with, which come after its code.
const TESTS: &str = "\ntest \"";

/// The texts that no test prints, each with why.
const UNSHOWN: [(&str, &str); 3] = [
    (
        "the file is 4 GiB or larger",
        "a file of 4 GiB takes longer to write than the suite has",
    ),
    (
        "the program is too large for one executable",
        "a program of 2 GiB takes longer to write than the suite has",
    ),
    (
        "` is more than ",
        "a function of 128 MiB of code takes longer to compile than the suite has",
    ),
];

/// Those of the bootstrap.
const UNSHOWN_IN_C: [(&str, &str); 18] = [
    (
        "<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?><assembly xmlns=\"urn:schemas-microsoft-com:asm.v1\" manifestVersion=\"1.0\"><application><windowsSettings><consoleAllocationPolicy xmlns=\"http://schemas.microsoft.com/SMI/2024/WindowsSettings\">detached</consoleAllocationPolicy></windowsSettings></application></assembly>",
        "what Windows reads of an executable, and nobody else",
    ),
    (
        "` calls a function with no generated body",
        "an error of the compiler itself, which no program is known to have",
    ),
    (
        "` wrong and tells of nothing wrong in it: this is an error of its own",
        "an error of the compiler itself, which no program is known to have",
    ),
    (
        "error: no native implementation for `",
        "an error of the compiler itself, which no program is known to have",
    ),
    (
        "error: the compiler found `",
        "an error of the compiler itself, which no program is known to have",
    ),
    (
        "`${` in a string",
        "what is told of a text ends before the parser, which names it, comes to it",
    ),
    (
        "a string's text",
        "what is told of a text ends before the parser, which names it, comes to it",
    ),
    (
        "an unknown character",
        "what is told of a text ends before the parser, which names it, comes to it",
    ),
    (
        "the end of a block of text",
        "what is told of a text ends before the parser, which names it, comes to it",
    ),
    (
        "the end of a string",
        "what is told of a text ends before the parser, which names it, comes to it",
    ),
    (
        "error: the program is too large for one executable",
        "a program of 2 GiB takes longer to write than the suite has",
    ),
    (
        "error: this machine is no target: `--target` names one",
        "each machine that the tests run on is a target",
    ),
    (
        "given params(",
        "a part of a symbol, which no executable of the bootstrap names",
    ),
    (
        "given result(",
        "a part of a symbol, which no executable of the bootstrap names",
    ),
    (
        "the file is 4 GiB or larger",
        "a file of 4 GiB takes longer to read than the suite has",
    ),
    (
        "the interpreter ran out of allocation identities",
        "a program that makes 2^32 allocations takes longer than the suite has",
    ),
    (
        "the system does not let the program write its own addresses",
        "each system that the tests run on does",
    ),
    (
        "a type not known yet",
        "none of the cases or of their changed copies has it told, and nothing proves that none can",
    ),
];

/// Every text a test expects: of the suites, of the tests in Hype, and of these.
fn expected() -> String {
    let mut all = String::new();
    for suite in Suite::ALL {
        for entry in fs::read_dir(suite.corpus().folder).unwrap() {
            let path = entry.unwrap().path();
            let extension = path.extension();
            if extension
                .and_then(|it| it.to_str())
                .is_some_and(|it| ["err", "out", "hir", "mir"].contains(&it))
            {
                all += &fs::read_to_string(path).unwrap();
            }
        }
    }
    let tests = hype_files().into_iter().map(|path| {
        let code = fs::read_to_string(repository().join(&path)).unwrap();
        if path.ends_with("/tests.hype") {
            return code;
        }
        String::from(code.find(TESTS).map_or("", |at| &code[at..]))
    });
    let tests: Vec<String> = tests.collect();
    let tests: Vec<Text<'_>> = tests.iter().map(|code| Text::module(code)).collect();
    for text in strings(Compiler::Peer, &tests).concat() {
        all += &text;
        all.push('\n');
    }
    let here = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/hype");
    for entry in fs::read_dir(here).unwrap() {
        let path = entry.unwrap().path();
        let is_rust = path.extension().is_some_and(|it| it == "rs");
        if is_rust && path.file_name().unwrap() != "messages.rs" {
            // A string that goes on after a `\` takes up at the next line's first character.
            let code = fs::read_to_string(path).unwrap();
            for part in code.split("\\\n") {
                let part = part.trim_start().replace("\\\"", "\"");
                all += &part.replace("\\n", "\n");
            }
        }
    }
    all
}

#[test]
fn each_text_of_an_error_is_shown_by_a_test() {
    /// What a shorter text says is no sentence of its own.
    const LEN_MIN: usize = 6;

    let expected = expected();
    let mut unshown = Vec::new();
    let mut files = hype_files();
    files.retain(|path| path.starts_with("compiler/") && path.ends_with("error.hype"));
    let codes = files.iter().map(|path| {
        let mut code = fs::read_to_string(repository().join(path)).unwrap();
        code.truncate(code.find(TESTS).unwrap_or(code.len()));
        code
    });
    let codes: Vec<String> = codes.collect();
    let codes: Vec<Text<'_>> = codes.iter().map(|code| Text::module(code)).collect();
    let texts = strings(Compiler::Peer, &codes).concat();
    // It is the errors that were read.
    assert!(texts.len() > 500, "{}", texts.len());
    for text in texts {
        if text.len() >= LEN_MIN && !expected.contains(&text) {
            unshown.push(text);
        }
    }
    let mut known = UNSHOWN.map(|(text, _)| text);
    known.sort_unstable();
    unshown.sort_unstable();
    assert_eq!(unshown, known);
}

/// Stands for a byte that a string in C gives by its number.
const BYTE: char = char::REPLACEMENT_CHARACTER;

/// The strings of a file in C, those that stand beside one another as the one they are, but for the path of an `#include`.
fn strings_in_c(code: &str) -> Vec<String> {
    let mut found: Vec<String> = Vec::new();
    // Whether nothing but blanks and comments followed the last string.
    let mut goes_on = false;
    for line in code.lines().filter(|line| !line.starts_with("#include")) {
        let mut chars = line.chars().peekable();
        while let Some(first) = chars.next() {
            match first {
                '/' if chars.peek() == Some(&'/') => break,
                '"' => {
                    if !goes_on {
                        found.push(String::new());
                    }
                    read_to(&mut chars, '"', found.last_mut().unwrap());
                    goes_on = true;
                }
                '\'' => {
                    read_to(&mut chars, '\'', &mut String::new());
                    goes_on = false;
                }
                _ => goes_on = goes_on && first.is_whitespace(),
            }
        }
    }
    found
}

/// Appends the text before the next `end` of a literal in C, which is on its line.
fn read_to(chars: &mut Peekable<Chars<'_>>, end: char, text: &mut String) {
    loop {
        match chars.next().expect("a literal ends on its line") {
            '\\' => match chars.next().unwrap() {
                'n' => text.push('\n'),
                't' => text.push('\t'),
                'r' => text.push('\r'),
                'x' | '0'..='7' => text.push(BYTE),
                same @ ('\\' | '"' | '\'') => text.push(same),
                other => panic!("an escape that is not known: `{other}`"),
            },
            char if char == end => return,
            char => text.push(char),
        }
    }
}

#[test]
fn the_strings_of_a_file_in_c_are_read() {
    let code = "#include \"a b.h\"\nf(\"one \" // \"no\"\n  \"two\\n\", '\"', \"\\\"q\\\\\");\n\"x\" y \"z\"";
    assert_eq!(strings_in_c(code), ["one two\n", "\"q\\", "x", "z"]);
}

/// Whether a text is an item of the library in Hype, by which its shape is told, and no sentence.
fn is_shape(text: &str) -> bool {
    let text = text.strip_prefix("async ").unwrap_or(text);
    let text = text.strip_prefix("unsafe ").unwrap_or(text);
    let declares = ["enum ", "fn ", "struct ", "trait "];
    declares.iter().any(|word| text.starts_with(word)) && text.contains(['(', '{'])
}

#[test]
fn each_text_of_the_bootstrap_is_shown_by_a_test() {
    let blanks_as_one = |text: &str| text.split_whitespace().collect::<Vec<_>>().join(" ");
    let expected = blanks_as_one(&expected());
    let mut texts = Vec::new();
    for code in files_below(&repository().join("compiler/c/src")).into_values() {
        texts.extend(strings_in_c(&String::from_utf8(code).unwrap()));
    }
    // One of one word is a name, of an item or a register, and one with bytes is machine code.
    texts.retain(|text| text.trim().contains(' ') && !text.contains(BYTE) && !is_shape(text));
    assert!(texts.len() > 1000, "{}", texts.len());
    let mut unshown: Vec<String> = texts.iter().map(|text| blanks_as_one(text)).collect();
    unshown.retain(|text| !expected.contains(text));
    unshown.sort_unstable();
    unshown.dedup();
    let mut known = UNSHOWN_IN_C.map(|(text, _)| text);
    known.sort_unstable();
    assert_eq!(unshown, known);
}

/// By the notes of the library: a program shows each to a person and logs it, and another case breaks none.
#[test]
fn every_error_of_the_library_is_shown_and_logged() {
    // It holds what is to be closed, which no trait shows.
    const HOLDS_A_CHILD: &str = "StopError";
    // Its notes say why it gains no case.
    const CLOSED: [&str; 2] = [HOLDS_A_CHILD, "WaitError"];

    let read = |path: &str| fs::read_to_string(repository().join(path)).unwrap();
    // `core` names nothing of `std`, which has the log.
    let of_core = read("library/std/src/log/logged.hype");
    let mut wrong = Vec::new();
    let mut count = 0;
    for path in hype_files() {
        if !path.starts_with("library/") || !path.contains("/src/") || path.contains("/tests/") {
            continue;
        }
        let code = read(&path);
        let lines: Vec<&str> = code.lines().collect();
        for (nth, line) in lines.iter().enumerate() {
            let is_enum = line.starts_with("export enum ");
            if !is_enum && !line.starts_with("export struct ") {
                continue;
            }
            let name = line.split([' ', '<']).nth(2).unwrap();
            if !name.ends_with("Error") {
                continue;
            }
            count += 1;
            let above = lines[..nth].iter().rev();
            let attributes: Vec<_> = above.take_while(|line| line.starts_with('@')).collect();
            let derives = attributes.iter().find(|line| line.starts_with("@derive("));
            let is_derived = |name| derives.is_some_and(|line| line.contains(name));
            let mut lacks = |what: &str| wrong.push(format!("{path}: `{name}` {what}"));
            if is_enum && !CLOSED.contains(&name) && !attributes.contains(&&"@non_exhaustive") {
                lacks("is not `@non_exhaustive`");
            }
            if name == HOLDS_A_CHILD {
                continue;
            }
            if is_derived("Show") || !code.contains(&format!("impl Show for {name} {{")) {
                lacks("has no `Show` in words");
            }
            if !is_derived("Logged") && !of_core.contains(&format!("impl Logged for {name} {{")) {
                lacks("has no `Logged`");
            }
        }
    }
    assert!(count > 30, "{count}");
    assert_eq!(wrong, [""; 0], "{}", wrong.join("\n"));
}
