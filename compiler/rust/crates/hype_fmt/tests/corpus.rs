//! The formatter against its suite, `fmt/`: a case, split into files as a package is, and in a
//! `.fmt` file what each becomes. And against every text there is, whose tree and comments it
//! keeps, as [`format`] itself holds each result to.

use std::fs;
use std::thread;

use hype_corpus::{
    Fixture, Mode, Mutator, Outcome, Suite, hype_files, is_manifest_path, repository, side_by_side,
};
use hype_fmt::format;
use hype_syntax::Ast;

/// A file formatted, and `None` where it has an error. What it becomes is formatted already.
fn formatted(place: &str, is_manifest: bool, text: &str) -> Option<String> {
    let parse = if is_manifest {
        Ast::parse_manifest
    } else {
        Ast::parse
    };
    let ast = parse(text);
    if !ast.errors().is_empty() {
        return None;
    }
    let once = format(&ast, text);
    let twice = format(&parse(&once), &once);
    assert_eq!(twice, once, "{place}: a second format changes it");
    Some(once)
}

#[test]
fn fmt() {
    let corpus = Suite::Fmt.corpus();
    corpus.check(Mode::from_env(), |case, text| {
        let text = Fixture::parse(case, text).rewritten(|name, text| {
            let formatted = formatted(case, Fixture::is_manifest(name), text);
            formatted.unwrap_or_else(|| panic!("{case}: {name} has an error"))
        });
        vec![Outcome {
            extension: "fmt",
            text,
        }]
    });
}

/// How many files of a case, or changes of them, are formatted, a case a turn.
fn sweep(change: impl Fn(usize, &str) -> Vec<String> + Sync) -> usize {
    let paths = hype_files();
    let counts = side_by_side(&paths, |nth, path| {
        let text = fs::read_to_string(repository().join(path)).unwrap();
        let case = Fixture::parse(path, &text);
        let format_changed = |&(name, text): &(&str, &str)| {
            let is_manifest = is_manifest_path(path)
                || path.starts_with("tests/manifest/")
                || Fixture::is_manifest(name);
            let changed = change(nth, text);
            let formatted = changed
                .iter()
                .filter_map(|text| formatted(path, is_manifest, text));
            formatted.count()
        };
        case.files().iter().map(format_changed).sum::<usize>()
    });
    counts.into_iter().sum()
}

#[test]
fn every_file_of_the_repository_keeps_what_it_says() {
    let count = sweep(|_, text| vec![String::from(text)]);
    // Most of them parse: a sweep that formats none proves nothing.
    assert!(count > 300, "{count}");
}

#[test]
fn a_changed_file_that_parses_keeps_what_it_says() {
    const CHANGES: usize = 24;
    const SEED: u64 = 0x9e37_79b9_7f4a_7c15;
    let count = sweep(|nth, text| {
        let mut mutator = Mutator::new(SEED.wrapping_mul(u64::try_from(nth).unwrap() * 2 + 1));
        // Each from the file itself, as a second change rarely leaves a text that parses.
        let change = |_| {
            let mut text = String::from(text);
            mutator.mutate(&mut text);
            text
        };
        (0..CHANGES).map(change).collect()
    });
    assert!(count > 300, "{count}");
}

/// Half of what the compiler runs on.
const STACK_BYTES: usize = 4 * 1024 * 1024;

#[test]
fn a_tree_as_deep_as_one_gets_fits_the_stack() {
    let cases = [
        ("{ ", "a", " }"),
        ("f(", "a", ")"),
        ("[", "a", "]"),
        ("(", "a", ")"),
        ("-", "a", ""),
        ("|a| ", "a", ""),
        ("if a { } else ", "{ }", ""),
        ("match a { b => ", "c", " }"),
        ("", "a", " + a"),
        ("", "a", ".b()"),
        ("", "a", " else a"),
        ("a = ", "a", ""),
    ];
    let format_all = move || {
        for (open, middle, close) in cases {
            let nested = |count: usize| {
                format!(
                    "fn f() {{ {}{middle}{} }}",
                    open.repeat(count),
                    close.repeat(count)
                )
            };
            // The deepest that parses.
            let counts: Vec<usize> = (1..=256).collect();
            let parses = |&count: &usize| Ast::parse(&nested(count)).errors().is_empty();
            let count = counts.partition_point(parses);
            assert!(count >= 60, "{open}{middle}{close}: {count}");
            assert!(formatted(open, false, &nested(count)).is_some());
        }
    };
    let thread = thread::Builder::new()
        .stack_size(STACK_BYTES)
        .spawn(format_all);
    thread.unwrap().join().unwrap();
}

/// The code of this repository is in the one style: all but the suites whose layout is a part
/// of what they test, or whose places in a file are.
#[test]
fn the_code_of_the_repository_is_formatted() {
    let mode = Mode::from_env();
    let is_styled = |path: &&String| {
        let folders = [
            "compiler/hype/",
            "examples/",
            "library/",
            "tests/packages/",
            "tests/run/",
        ];
        *path == "workspace.hype" || folders.iter().any(|folder| path.starts_with(folder))
    };
    let unformatted = |path: &String| {
        let place = repository().join(path);
        let text = fs::read_to_string(&place).unwrap();
        let styled = Fixture::parse(path, &text).rewritten(|name, text| {
            let is_manifest = Fixture::is_manifest(name) || is_manifest_path(path);
            // One with an error is there for it.
            formatted(path, is_manifest, text).unwrap_or_else(|| String::from(text))
        });
        if styled == text {
            return None;
        }
        if mode == Mode::Bless {
            fs::write(place, styled).unwrap();
            return None;
        }
        Some(format!("  {path}\n"))
    };
    let files = hype_files();
    let unformatted: String = files
        .iter()
        .filter(is_styled)
        .filter_map(unformatted)
        .collect();
    assert!(
        unformatted.is_empty(),
        "not in the one style, which HYPE_BLESS=1 writes them in:\n{unformatted}"
    );
}
