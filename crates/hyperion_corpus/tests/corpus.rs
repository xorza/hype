//! The corpus runner against folders it writes itself.

use std::fs;
use std::path::{Path, PathBuf};

use hyperion_corpus::{Corpus, Mismatch, MismatchKind, Mode, Outcome};

/// A fresh folder under the target directory with the files given.
fn folder(name: &str, files: &[(&str, &str)]) -> PathBuf {
    let folder = Path::new(env!("CARGO_TARGET_TMPDIR")).join(name);
    if folder.exists() {
        fs::remove_dir_all(&folder).unwrap();
    }
    fs::create_dir_all(&folder).unwrap();
    for (file, text) in files {
        fs::write(folder.join(file), text).unwrap();
    }
    folder
}

const fn corpus(folder: &Path) -> Corpus<'_> {
    Corpus {
        folder,
        case_extension: "hype",
        expectation_extensions: &["out", "err"],
    }
}

/// A case gives its text in upper case as `.out`, or as `.err` where it starts with `!`.
fn shout(_name: &str, text: &str) -> Outcome {
    Outcome {
        extension: if text.starts_with('!') { "err" } else { "out" },
        text: text.to_uppercase(),
    }
}

fn files(folder: &Path) -> Vec<(String, String)> {
    let mut files: Vec<_> = fs::read_dir(folder)
        .unwrap()
        .map(|entry| entry.unwrap().path())
        .map(|path| {
            let name = path.file_name().unwrap().to_str().unwrap().to_owned();
            (name, fs::read_to_string(path).unwrap())
        })
        .collect();
    files.sort();
    files
}

#[test]
fn a_corpus_that_matches_has_no_mismatch() {
    let folder = folder(
        "matches",
        &[
            ("a.hype", "one\n"),
            ("a.out", "ONE\n"),
            ("b.hype", "!two"),
            ("b.err", "!TWO"),
            ("notes.txt", "no part of the corpus"),
        ],
    );
    let mut seen = Vec::new();
    let mismatches = corpus(&folder).run(Mode::Compare, |name, text| {
        seen.push(name.to_owned());
        shout(name, text)
    });
    assert_eq!(mismatches, []);
    // Every case ran, in the order of the names.
    assert_eq!(seen, ["a.hype", "b.hype"]);
}

#[test]
fn every_mismatch_is_listed() {
    let folder = folder(
        "mismatches",
        &[
            // Line 2 differs.
            ("a.hype", "one\ntwo\n"),
            ("a.out", "ONE\nTOO\n"),
            // No expectation.
            ("b.hype", "x"),
            // The expectation has the other extension.
            ("c.hype", "!x"),
            ("c.out", "!X"),
            // No case.
            ("d.err", "left behind"),
            // The case gives a line more, and one less.
            ("e.hype", "one\ntwo"),
            ("e.out", "ONE\n"),
            ("f.hype", "one"),
            ("f.out", "ONE\nTWO"),
            // The same lines, with and without a last line end.
            ("g.hype", "one\n"),
            ("g.out", "ONE"),
        ],
    );
    let at = |file: &str, kind| Mismatch {
        path: folder.join(file),
        kind,
    };
    let differs = |line, expected: Option<&str>, actual: Option<&str>| MismatchKind::Differs {
        line,
        expected: expected.map(str::to_owned),
        actual: actual.map(str::to_owned),
    };
    let mismatches = corpus(&folder).run(Mode::Compare, shout);
    assert_eq!(
        mismatches,
        [
            at("a.out", differs(2, Some("TOO"), Some("TWO"))),
            at("b.out", MismatchKind::Missing),
            at("c.err", MismatchKind::Missing),
            at("e.out", differs(2, None, Some("TWO"))),
            at("f.out", differs(2, Some("TWO"), None)),
            at("g.out", differs(2, None, None)),
            at("c.out", MismatchKind::Stale),
            at("d.err", MismatchKind::Stale),
        ]
    );
    let shown = mismatches[0].to_string();
    assert!(
        shown.ends_with("a.out:2: expected \"TOO\", the case gives \"TWO\""),
        "{shown}"
    );
    let shown = mismatches[3].to_string();
    assert!(
        shown.ends_with(
            "e.out:2: expected nothing: the text ends before it, the case gives \"TWO\""
        ),
        "{shown}"
    );
}

#[test]
fn bless_writes_what_the_cases_give() {
    let folder = folder(
        "bless",
        &[
            ("a.hype", "one"),
            ("a.out", "stale"),
            ("b.hype", "!two"),
            ("b.out", "of the other extension"),
            ("c.hype", "three"),
            ("d.err", "left behind"),
            ("notes.txt", "kept"),
        ],
    );
    assert_eq!(corpus(&folder).run(Mode::Bless, shout), []);
    let text = |name: &str, text: &str| (name.to_owned(), text.to_owned());
    assert_eq!(
        files(&folder),
        [
            text("a.hype", "one"),
            text("a.out", "ONE"),
            text("b.err", "!TWO"),
            text("b.hype", "!two"),
            text("c.hype", "three"),
            text("c.out", "THREE"),
            text("notes.txt", "kept"),
        ]
    );
    assert_eq!(corpus(&folder).run(Mode::Compare, shout), []);
}

#[test]
#[should_panic(expected = "no .hype case")]
fn a_corpus_with_no_case_is_a_wrong_path() {
    let folder = folder("empty", &[("a.out", "x")]);
    corpus(&folder).run(Mode::Compare, shout);
}

#[test]
#[should_panic(expected = "1 of the corpus differ")]
fn check_panics_with_the_list() {
    let folder = folder("check", &[("a.hype", "x")]);
    corpus(&folder).check(Mode::Compare, shout);
}
