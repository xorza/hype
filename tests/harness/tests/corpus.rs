//! The corpus runner against folders it writes itself.

use std::fs::{self, File, TryLockError};
use std::panic;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{LazyLock, Mutex};

use harness::{
    Corpus, ENDED_BY_A_SIGNAL, Fixture, FixtureModule, FixturePackage, Half, Mismatch,
    MismatchKind, Mode, NOT_ENDED, Outcome, Scratch, Suite, tests_folder,
};

/// A test function is handed nothing, so what they share is a static.
static SCRATCH: LazyLock<Scratch> =
    LazyLock::new(|| Scratch::lock(Path::new(env!("CARGO_TARGET_TMPDIR"))));

/// A fresh folder with the files given, each a text.
fn folder(name: &str, files: &[(&str, &str)]) -> PathBuf {
    let files: Vec<(&str, &[u8])> = files
        .iter()
        .map(|&(file, text)| (file, text.as_bytes()))
        .collect();
    SCRATCH.folder(name, &files)
}

fn corpus(folder: &Path) -> Corpus {
    Corpus {
        folder: folder.to_path_buf(),
        case_extension: "hype",
        expectation_extensions: &["out", "err"],
        half: Half::Whole,
    }
}

/// A case gives its text in upper case as `.out`, or as `.err` where it starts with `!`, or as
/// both where it starts with `?`.
fn shout(_name: &str, text: &str) -> Vec<Outcome> {
    let extensions = match text.chars().next() {
        Some('!') => &["err"][..],
        Some('?') => &["out", "err"],
        _ => &["out"],
    };
    extensions
        .iter()
        .map(|&extension| Outcome {
            extension,
            text: text.to_uppercase(),
        })
        .collect()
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
    let seen = Mutex::new(Vec::new());
    let mismatches = corpus(&folder).run(Mode::Compare, |name, text| {
        seen.lock().unwrap().push(name.to_owned());
        shout(name, text)
    });
    assert_eq!(mismatches, []);
    // Every case ran once, in whatever order.
    let mut seen = seen.into_inner().unwrap();
    seen.sort_unstable();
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
            // The case gives both, and one is there.
            ("h.hype", "?x"),
            ("h.err", "?X"),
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
            at("h.out", MismatchKind::Missing),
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
            ("e.hype", "?five"),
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
            text("e.err", "?FIVE"),
            text("e.hype", "?five"),
            text("e.out", "?FIVE"),
            text("notes.txt", "kept"),
        ]
    );
    assert_eq!(corpus(&folder).run(Mode::Compare, shout), []);
}

#[test]
fn a_run_that_did_not_end_by_itself_is_no_expectation() {
    let folder = folder(
        "unended",
        &[("a.hype", ""), ("b.hype", ""), ("b.out", "well\n")],
    );
    let unended = |name: &str, _: &str| {
        let text = if name == "a.hype" {
            format!("{ENDED_BY_A_SIGNAL}\n")
        } else {
            format!("some\n{NOT_ENDED} 10s\n")
        };
        vec![Outcome {
            extension: "out",
            text,
        }]
    };
    let blessed = corpus(&folder).run(Mode::Bless, unended);
    assert_eq!(blessed, corpus(&folder).run(Mode::Compare, unended));
    let paths: Vec<&Path> = blessed.iter().map(|one| &*one.path).collect();
    assert_eq!(paths, [folder.join("a.out"), folder.join("b.out")]);
    assert_eq!(files(&folder).len(), 3);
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

#[test]
fn work_side_by_side_is_given_back_in_order() {
    // More items than any machine has cores.
    let items: Vec<usize> = (0..5000).map(|nth| nth * 3).collect();
    assert_eq!(harness::side_by_side(&items, |nth, &item| item - nth), {
        // 3n - n.
        (0..5000).map(|nth| nth * 2).collect::<Vec<usize>>()
    });
    assert_eq!(harness::side_by_side(&[0_u8; 0], |nth, _| nth), []);
}

#[test]
fn a_panic_side_by_side_stops_no_other() {
    let begun = AtomicUsize::new(0);
    let all = panic::catch_unwind(|| {
        harness::side_by_side(&["a", "b", "c", "d", "e"], |_, &item| {
            begun.fetch_add(1, Ordering::Relaxed);
            assert!(item != "b", "why of the second");
            assert!(item != "d", "why of the {}", "fourth");
        })
    });
    assert_eq!(
        all.unwrap_err().downcast_ref::<String>().unwrap(),
        "2 of 5 panicked:\n1: \"b\"\nwhy of the second\n3: \"d\"\nwhy of the fourth\n"
    );
    assert_eq!(begun.into_inner(), 5);
}

#[test]
fn cases_are_listed_in_the_order_of_their_names() {
    let folder = folder(
        "cases",
        &[("b.hype", ""), ("a.hype", ""), ("a.out", ""), ("c.txt", "")],
    );
    assert_eq!(
        corpus(&folder).cases(),
        [folder.join("a.hype"), folder.join("b.hype")]
    );
}

#[test]
fn a_scratch_folder_is_fresh_and_its_process_has_it_alone() {
    let first = folder("fresh", &[("a", "1"), ("b", "2")]);
    let second = folder("fresh", &[("b", "3")]);
    assert_eq!(first, second);
    assert_eq!(files(&second), [(String::from("b"), String::from("3"))]);

    // Opened anew, as another process would.
    let lock = File::open(Path::new(env!("CARGO_TARGET_TMPDIR")).join(".lock")).unwrap();
    assert!(matches!(lock.try_lock(), Err(TryLockError::WouldBlock)));
}

/// The texts of `count` mutations piled on `text`, from one seed.
fn mutants(seed: u64, text: &str, count: usize) -> Vec<String> {
    let mut mutator = harness::Mutator::new(seed);
    let mut text = String::from(text);
    (0..count)
        .map(|_| {
            mutator.mutate(&mut text);
            text.clone()
        })
        .collect()
}

#[test]
fn a_mutator_gives_one_sequence_a_seed() {
    // Characters of one, two and three bytes: a cut inside one would panic.
    let text = "fn é() { \"日本\" }\n";
    let first = mutants(7, text, 300);
    assert_eq!(first, mutants(7, text, 300));
    assert_ne!(first, mutants(8, text, 300));
    // Every change does something to some text, and the empty text is taken too.
    assert!(first.iter().any(|mutant| mutant.len() > text.len()));
    assert!(first.iter().any(|mutant| mutant.len() < text.len()));
    assert_eq!(mutants(7, "", 50).len(), 50);
}

#[test]
fn a_fixture_is_split_at_its_marks() {
    // No mark: the whole text is the first file, blank or not.
    assert_eq!(
        Fixture::parse("case", "fn f() { }\n").files(),
        [("main", "fn f() { }\n")]
    );
    assert_eq!(Fixture::parse("case", "").files(), [("main", "")]);
    // A file runs to the next mark, and its text starts on the line after its own.
    let text = "use a\n//- a\nfn f() { }\n\n//- world.map  \n//- last\nx";
    assert_eq!(
        Fixture::parse("case", text).files(),
        [
            ("main", "use a\n"),
            ("a", "fn f() { }\n\n"),
            ("world.map", ""),
            ("last", "x"),
        ]
    );
    // Nothing but blank lines before the first mark is no file.
    assert_eq!(
        Fixture::parse("case", "\n//- package\nunsafe = true\n").files(),
        [("package", "unsafe = true\n")]
    );
    // A mark is a whole line's start: one further in is text.
    assert_eq!(
        Fixture::parse("case", "  //- a\nx //- b\n").files(),
        [("main", "  //- a\nx //- b\n")]
    );
}

#[test]
fn a_fixtures_files_are_of_its_packages() {
    let text = "use json.parse\n//- json/a.b\nx\n//- package\nunsafe = true\n//- json/c\n\
                //- workspace\nmembers = [\".\"]\n";
    let fixture = Fixture::parse("pair", text);
    let module = |path, text| FixtureModule { path, text };
    let built = FixturePackage {
        folder: "",
        manifest: String::from("unsafe = true\n"),
        workspace: Some("members = [\".\"]\n"),
        modules: vec![module("main", "use json.parse\n")],
    };
    let json = FixturePackage {
        folder: "json",
        manifest: String::from("name = \"corpus.json\"\n"),
        workspace: None,
        modules: vec![module("a.b", "x\n"), module("c", "")],
    };
    assert_eq!(built.manifest_path(), "package.hype");
    assert_eq!(built.workspace_path(), "workspace.hype");
    assert_eq!(built.module_path(&built.modules[0]), "src/main.hype");
    assert_eq!(json.manifest_path(), "json/package.hype");
    assert_eq!(json.module_path(&json.modules[0]), "json/src/a/b.hype");
    assert_eq!(fixture.packages(), [built, json]);

    // One with no manifest is named after its case, and one file changes alone.
    let packages = fixture.with_text(2, "name = \"mona.pair\"\n").packages();
    assert_eq!(packages[0].manifest, "name = \"mona.pair\"\n");
    assert_eq!(packages[0].modules, [module("main", "use json.parse\n")]);
    let alone = Fixture::parse("pair", "").packages();
    assert_eq!(alone[0].manifest, "name = \"corpus.pair\"\n");
}

/// A folder of `tests` that no suite names would be run by nothing.
#[test]
fn every_folder_of_the_tests_is_a_suite() {
    let mut folders: Vec<String> = fs::read_dir(tests_folder())
        .unwrap()
        .map(Result::unwrap)
        .filter(|entry| entry.file_type().unwrap().is_dir())
        .map(|entry| entry.file_name().into_string().unwrap())
        // What Python keeps of `peers.py`.
        .filter(|name| name != "__pycache__")
        .collect();
    folders.sort();
    let mut named: Vec<&str> = Suite::ALL.into_iter().map(Suite::name).collect();
    // This package, whole packages which a test names one by one, and what a job of CI holds the
    // library's packages to.
    named.extend([
        "harness",
        "packages",
        "crypto",
        "elementary",
        "gpu",
        "http",
        "kernels",
        "platform",
        "support",
        "terminal",
        "window",
        "tls",
    ]);
    named.sort_unstable();
    assert_eq!(folders, named);
}

/// A case is of the half its files put it in, one that is left out by any of them, and what stands
/// beside a case of the other half is not judged.
#[test]
fn a_half_has_its_cases_alone() {
    fn left_out(files: &[&str]) -> Vec<bool> {
        files.iter().map(|file| file.contains("late")).collect()
    }
    let folder = folder(
        "halves",
        &[
            ("a.hype", "both"),
            ("a.out", "BOTH"),
            ("b.hype", "both\n//- other\nlate"),
            ("c.hype", "late"),
            ("c.err", "of the other half"),
            ("d.hype", "//- package\nallow_effects = ()"),
            ("e.hype", "let allow_effects = 1"),
            ("e.out", "LET ALLOW_EFFECTS = 1"),
        ],
    );
    let names = |half: Half| -> Vec<String> {
        let cases = corpus(&folder).of(half).cases().into_iter();
        let names = cases.map(|case| case.file_name().unwrap().to_str().unwrap().to_owned());
        names.collect()
    };
    assert_eq!(
        names(Half::Whole),
        ["a.hype", "b.hype", "c.hype", "d.hype", "e.hype"]
    );
    assert_eq!(names(Half::OfBoth(left_out)), ["a.hype", "e.hype"]);
    assert_eq!(
        names(Half::OfHype(left_out)),
        ["b.hype", "c.hype", "d.hype"]
    );
    let both = corpus(&folder).of(Half::OfBoth(left_out));
    assert_eq!(both.run(Mode::Compare, shout), []);
}

#[test]
fn the_harness_has_no_dependency() {
    let lock = Path::new(env!("CARGO_MANIFEST_DIR")).join("Cargo.lock");
    let lock = fs::read_to_string(lock).unwrap();
    let packages: Vec<&str> = lock
        .lines()
        .filter(|line| line.starts_with("name ="))
        .collect();
    assert_eq!(packages, ["name = \"harness\""]);
}
