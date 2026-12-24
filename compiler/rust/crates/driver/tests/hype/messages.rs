//! What an error says is read by somebody in some test: a wording that none prints is one nobody has
//! seen. The compiler in Hype has every error the one in Rust has.

use std::fs;

use corpus::{hype_files, repository, tests_folder};
use syntax::{TokenKind, Tokens};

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
        ": error: the file is 4 GiB or larger",
        "a file of 4 GiB takes longer to write than the suite has",
    ),
    (
        "holds more than 64 MiB of `.hype` files",
        "so do as many files, and `git` to keep them",
    ),
    (
        "the program is too large for one executable",
        "so does a program of 2 GiB",
    ),
    (
        "no executable is written for `",
        "a target with no backend is told of before one is written",
    ),
];

/// The runs of text in the strings of `code`, but for those of a `panic`, which tell of a mistake of the
/// compiler's own.
fn texts(code: &str) -> Vec<String> {
    let tokens = Tokens::lex(code, &mut Vec::new());
    let ids: Vec<_> = tokens.ids().collect();
    let mut texts = Vec::new();
    let mut is_panic = false;
    for (nth, &id) in ids.iter().enumerate() {
        match tokens.get(id).kind {
            TokenKind::StrStart => {
                is_panic = nth >= 2 && tokens.text(code, ids[nth - 2]) == "panic";
            }
            TokenKind::StrText if !is_panic => {
                let mut text = String::new();
                tokens.push_text(code, id, &mut text);
                texts.push(text);
            }
            TokenKind::BlockText => texts.push(String::from(tokens.text(code, id))),
            _ => {}
        }
    }
    texts
}

/// Every text a test expects: of the suites, of the tests in Hype, and of these.
fn expected() -> String {
    let mut all = String::new();
    let mut folders = vec![tests_folder()];
    while let Some(folder) = folders.pop() {
        for entry in fs::read_dir(folder).unwrap() {
            let path = entry.unwrap().path();
            if path.is_dir() {
                folders.push(path);
            } else if path
                .extension()
                .is_some_and(|it| it == "err" || it == "out")
            {
                all += &fs::read_to_string(path).unwrap();
            }
        }
    }
    for path in hype_files() {
        let code = fs::read_to_string(repository().join(&path)).unwrap();
        let tests = if path.ends_with("/tests.hype") {
            &*code
        } else {
            code.find(TESTS).map_or("", |at| &code[at..])
        };
        for text in texts(tests) {
            all += &text;
            all.push('\n');
        }
    }
    let here = repository().join("compiler/rust/crates/driver/tests/hype");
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
    let mut count = 0;
    for path in hype_files() {
        let is_of_errors = path.ends_with("error.hype") || path.ends_with("/unbuilt.hype");
        if !(path.starts_with("compiler/") && is_of_errors) {
            continue;
        }
        let code = fs::read_to_string(repository().join(&path)).unwrap();
        let code = code.find(TESTS).map_or(&*code, |at| &code[..at]);
        for text in texts(code) {
            count += 1;
            if text.len() >= LEN_MIN && !expected.contains(&text) {
                unshown.push(text);
            }
        }
    }
    // It is the errors that were read.
    assert!(count > 500, "{count}");
    let mut known = UNSHOWN.map(|(text, _)| text);
    known.sort_unstable();
    unshown.sort_unstable();
    assert_eq!(unshown, known);
}
