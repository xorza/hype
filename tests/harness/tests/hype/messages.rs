//! What an error says is read by somebody in some test: a wording that none prints is one nobody has
//! seen. The compiler in Hype has every error the bootstrap has.

use std::fs;
use std::path::Path;

use harness::{Suite, hype_files, repository};

use crate::texts::{Text, strings};

/// What a file of the compiler starts its tests with, which come after its code.
const TESTS: &str = "\ntest \"";

/// The texts that no test prints, each with why.
const UNSHOWN: [(&str, &str); 5] = [
    (
        " has no size of its own, and an array's values each have one: it holds references to such \
         values",
        "a value with no size is told of before it is held by an array",
    ),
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
    (
        "no executable is written for `",
        "a target with no backend is told of before one is written",
    ),
];

/// Every text a test expects: of the suites, of the tests in Hype, and of these.
fn expected() -> String {
    let mut all = String::new();
    for suite in Suite::ALL {
        for entry in fs::read_dir(suite.corpus().folder).unwrap() {
            let path = entry.unwrap().path();
            let extension = path.extension();
            if extension.is_some_and(|it| it == "err" || it == "out") {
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
    for text in strings(&tests).concat() {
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
    let texts = strings(&codes).concat();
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
