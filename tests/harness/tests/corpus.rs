//! The corpus runner against folders it writes itself.

use std::fs::{self, File, TryLockError};
use std::panic::{self, AssertUnwindSafe};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{LazyLock, Mutex};

use harness::{
    Corpus, ENDED_BY_A_SIGNAL, Expected, Fixture, Mismatch, Mode, NOT_ENDED, Outcome, Question,
    Scratch, Settled, SettledCases, Suite, cases_folder, left_out,
};

/// A test function is handed nothing, so what they share is a static.
static SCRATCH: LazyLock<Scratch> =
    LazyLock::new(|| Scratch::lock(Path::new(env!("CARGO_TARGET_TMPDIR"))));

static NOTHING: LazyLock<Settled> = LazyLock::new(Settled::nothing);

/// No case is settled.
fn nothing() -> SettledCases<'static> {
    SettledCases {
        settled: &NOTHING,
        asked: Question::default(),
    }
}

/// A fresh folder with the files given, each a text.
fn folder(name: &str, files: &[(&str, &str)]) -> PathBuf {
    let files: Vec<(&str, &[u8])> = files
        .iter()
        .map(|&(file, text)| (file, text.as_bytes()))
        .collect();
    SCRATCH.folder(name, &files)
}

/// Of cases that give `.out`, and may give `.err` besides, but those named `err_…`, which give that alone.
fn corpus(folder: &Path) -> Corpus {
    Corpus {
        folder: folder.to_path_buf(),
        case_extension: "hype",
        expected: Expected {
            extension: "out",
            besides: &["err"],
        },
        expected_of_errors: Some(Expected {
            extension: "err",
            besides: &[],
        }),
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
            ("err_b.hype", "!two"),
            ("err_b.err", "!TWO"),
            ("notes.txt", "no part of the corpus"),
        ],
    );
    let seen = Mutex::new(Vec::new());
    let checked = corpus(&folder).checked(nothing(), |name, text| {
        seen.lock().unwrap().push(name.to_owned());
        shout(name, text)
    });
    assert_eq!(checked.mismatches, []);
    assert_eq!((checked.settled_count, checked.case_count), (0, 2));
    // Every case ran once, in whatever order.
    let mut seen = seen.into_inner().unwrap();
    seen.sort_unstable();
    assert_eq!(seen, ["a.hype", "err_b.hype"]);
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
    let expected = [
        ("a.out:2", "expected \"TOO\", the case gives \"TWO\""),
        ("b.out", "the case has no expectation"),
        (
            "e.out:2",
            "expected nothing: the text ends before it, the case gives \"TWO\"",
        ),
        (
            "f.out:2",
            "expected \"TWO\", the case gives nothing: the text ends before it",
        ),
        (
            "g.out:2",
            "expected nothing: the text ends before it, the case gives nothing: the text ends before it",
        ),
        ("h.out", "the case has no expectation"),
        ("d.err", "no case gives this expectation"),
    ];
    let expected = expected.map(|(at, told)| format!("{}: {told}", folder.join(at).display()));
    let before = files(&folder);
    let mismatches = corpus(&folder).checked(nothing(), shout).mismatches;
    let told: Vec<String> = mismatches.iter().map(Mismatch::to_string).collect();
    assert_eq!(told, expected);
    assert_eq!(files(&folder), before);
}

#[test]
fn bless_writes_what_the_cases_give() {
    let folder = folder(
        "bless",
        &[
            ("a.hype", "one"),
            ("a.out", "stale\nand longer"),
            ("c.hype", "three"),
            ("c.err", "a warning that is gone"),
            ("d.err", "left behind"),
            ("e.hype", "?five"),
            ("err_b.hype", "!two"),
            ("notes.txt", "kept"),
        ],
    );
    let told = corpus(&folder).bless(&corpus(&folder).checked(nothing(), shout).mismatches);
    let expected = [
        "a.out: lines 2 -> 1",
        "c.out: new, lines 1",
        "e.out: new, lines 1",
        "e.err: new, lines 1",
        "err_b.err: new, lines 1",
        "c.err: deleted",
        "d.err: deleted",
    ];
    assert_eq!(
        told.unwrap(),
        format!(
            "\nHYPE_BLESS=1 changed 7 in {}:\n  {}\n",
            folder.display(),
            expected.join("\n  ")
        )
    );
    let text = |name: &str, text: &str| (name.to_owned(), text.to_owned());
    assert_eq!(
        files(&folder),
        [
            text("a.hype", "one"),
            text("a.out", "ONE"),
            text("c.hype", "three"),
            text("c.out", "THREE"),
            text("e.err", "?FIVE"),
            text("e.hype", "?five"),
            text("e.out", "?FIVE"),
            text("err_b.err", "!TWO"),
            text("err_b.hype", "!two"),
            text("notes.txt", "kept"),
        ]
    );
    let mismatches = corpus(&folder).checked(nothing(), shout).mismatches;
    assert_eq!(corpus(&folder).bless(&mismatches), None);
}

/// What [`Corpus::check`] panics with, and that it leaves the files of `folder` as they are.
fn refused(
    folder: &Path,
    mode: Mode,
    run_case: impl Fn(&str, &str) -> Vec<Outcome> + Sync,
) -> String {
    let before = files(folder);
    let refused = panic::catch_unwind(AssertUnwindSafe(|| {
        corpus(folder).check(mode, nothing(), run_case);
    }));
    assert_eq!(files(folder), before);
    *refused.unwrap_err().downcast::<String>().unwrap()
}

#[test]
fn nothing_is_written_where_a_case_gives_what_its_name_does_not_say() {
    let folder = folder(
        "kinds",
        &[
            // Would be written, if the others were not wrong.
            ("a.hype", "one"),
            ("b.hype", "!two\nmore"),
            ("b.out", "TWO"),
            ("err_c.hype", "three"),
            ("err_c.err", "!THREE"),
            // Of a program that is right but for a warning.
            ("err_d.hype", "?four"),
        ],
    );
    let at = |case: &str| folder.join(case).display().to_string();
    let wrong = format!(
        "  {}: its suite and its name ask for `.out`, and it gives `.err`: !TWO\n  \
           {}: its suite and its name ask for `.err`, and it gives `.out`: THREE\n  \
           {}: its suite and its name ask for `.err`, and it gives `.out`: ?FOUR\n",
        at("b.hype"),
        at("err_c.hype"),
        at("err_d.hype"),
    );
    assert_eq!(
        refused(&folder, Mode::Bless, shout),
        format!("nothing is written, as 3 of the corpus give what is no expectation:\n{wrong}")
    );
    assert_eq!(
        refused(&folder, Mode::Compare, shout),
        format!(
            "4 of the corpus differ; HYPE_BLESS=1 writes what a case may give, by the bootstrap where both compilers are held to it:\n  \
             {}: the case has no expectation\n{wrong}",
            at("a.out")
        )
    );
}

#[test]
fn a_run_that_did_not_end_by_itself_is_no_expectation() {
    let folder = folder(
        "unended",
        &[
            ("a.hype", ""),
            ("b.hype", ""),
            ("b.out", "well\n"),
            ("c.hype", ""),
        ],
    );
    let unended = |name: &str, _: &str| {
        let text = match name {
            "a.hype" => format!("{ENDED_BY_A_SIGNAL}\n"),
            "b.hype" => format!("some\n{NOT_ENDED} 10s\n"),
            _ => String::from("well\n"),
        };
        vec![Outcome {
            extension: "out",
            text,
        }]
    };
    assert_eq!(
        refused(&folder, Mode::Bless, unended),
        format!(
            "nothing is written, as 2 of the corpus give what is no expectation:\n  \
             {}: the case has no expectation\n  \
             {}:1: expected \"well\", the case gives \"some\"\n",
            folder.join("a.out").display(),
            folder.join("b.out").display()
        )
    );
}

#[test]
#[should_panic(expected = "no .hype case")]
fn a_corpus_with_no_case_is_a_wrong_path() {
    let folder = folder("empty", &[("a.out", "x")]);
    let _ = corpus(&folder).checked(nothing(), shout);
}

#[test]
#[should_panic(expected = "1 of the corpus differ")]
fn check_panics_with_the_list() {
    let folder = folder("check", &[("a.hype", "x")]);
    corpus(&folder).check(Mode::Compare, nothing(), shout);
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
    // No mark: the whole text is one file, blank or not. A mark is a whole line's start, and one further in is text.
    for text in ["fn f() { }\n", "", "  //- a\nx //- b\n"] {
        let alone = Fixture::parse("src/a.hype", text);
        assert_eq!(alone.files(), [("src/a.hype", text)]);
        assert_eq!(
            alone.rewritten(|_, text| format!("{text}!")),
            format!("{text}!")
        );
    }
    // A file runs to the next mark, and its text starts on the line after its own.
    let text = "//- package.hon\nPackage(name: \"a\")\n\
                //- src/a.hype\nfn f() { }\n\n\
                //- b/src/map v2.hype  \n\
                //- src/last.hype\nx";
    let case = Fixture::parse("case", text);
    let files = [
        ("package.hon", "Package(name: \"a\")\n"),
        ("src/a.hype", "fn f() { }\n\n"),
        ("b/src/map v2.hype", ""),
        ("src/last.hype", "x"),
    ];
    assert_eq!(case.files(), files);
    assert_eq!(case.case(), "case");
    let written = case.rewritten(|path, text| format!("{}{text}", path.len()));
    let expected = "//- package.hon\n11Package(name: \"a\")\n\
                    //- src/a.hype\n10fn f() { }\n\n\
                    //- b/src/map v2.hype\n17//- src/last.hype\n13x";
    assert_eq!(written, expected);

    let changed = case.with_text(2, "y\n");
    assert_eq!(changed.files()[2], ("b/src/map v2.hype", "y\n"));
    assert_eq!(changed.files()[..2], files[..2]);
    assert_eq!(changed.files()[3], files[3]);
}

#[test]
fn what_a_package_embeds_is_none_of_its_sources() {
    let text = "//- package.hon\nPackage(\n    name: \"a\",\n)\n\
                //- assets/a.hype\nfn f( {\n\
                //- src/assets.hype\nfn f() { }\n\
                //- b/assets/in/c.txt\nc\n";
    let case = Fixture::parse("case", text);
    let sources: Vec<usize> = case.sources().map(|(nth, _)| nth).collect();
    assert_eq!(sources, [0, 2]);
    assert_eq!(case.changeable(), [0, 2]);
    let written = case.rewritten(|_, _| String::from("!\n"));
    let expected = "//- package.hon\n!\n\
                    //- assets/a.hype\nfn f( {\n\
                    //- src/assets.hype\n!\n\
                    //- b/assets/in/c.txt\nc\n";
    assert_eq!(written, expected);
}

#[test]
fn a_manifest_that_gives_a_name_alone_is_not_changed() {
    let text = "//- package.hon\nPackage(name: \"a\")\n\
                //- src/a.hype\nname = \"a\"\n\
                //- b/package.hon\nPackage(\n    name: \"b\",\n    has_unsafe: true,\n)\n\
                //- workspace.hon\nWorkspace(members: ())\n";
    assert_eq!(Fixture::parse("case", text).changeable(), [1, 2, 3]);
}

#[test]
#[should_panic(expected = "case: a text stands before the first mark")]
fn a_text_before_the_first_mark_is_of_no_file() {
    let _ = Fixture::parse("case", "x\n//- src/a.hype\n");
}

#[test]
#[should_panic(expected = "case: two files are at a")]
fn a_case_has_one_file_at_a_path() {
    let _ = Fixture::parse("case", "//- a\n//- b\n//- a\n");
}

/// A folder of `tests/cases` that no suite names would be run by nothing.
#[test]
fn every_folder_of_the_cases_is_a_suite() {
    let mut folders: Vec<String> = fs::read_dir(cases_folder())
        .unwrap()
        .map(|entry| entry.unwrap().file_name().into_string().unwrap())
        .collect();
    folders.sort();
    let mut named: Vec<&str> = Suite::ALL.into_iter().map(Suite::name).collect();
    // Whole packages, which a test names one by one.
    named.push("packages");
    named.sort_unstable();
    assert_eq!(folders, named);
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

#[test]
fn what_is_settled_is_known_to_the_next_run() {
    let path = folder("settled", &[]).join("kept/settled");
    let [a, b] = [&b"a"[..], b"b"].map(|part| Settled::question(&[part]));
    let first = Settled::open(&path);
    assert!(!first.has(&a));
    first.add(&a);
    drop(first);
    let second = Settled::open(&path);
    assert_eq!([&a, &b].map(|it| second.has(it)), [true, false]);
    second.add(&b);
    drop(second);
    assert_eq!(fs::read(&path).unwrap(), [a, b].concat());
    let third = Settled::open(&path);
    assert_eq!([&a, &b].map(|it| third.has(it)), [true, true]);
    drop(third);

    // A run was ended as it wrote.
    fs::write(&path, &[a, b].concat()[..63]).unwrap();
    let cut = Settled::open(&path);
    assert!(!cut.has(&a));
    cut.add(&b);
    drop(cut);
    assert_eq!(fs::read(&path).unwrap(), b);

    // One short of too many, and as many.
    let mut many = vec![0; 32 * ((1 << 17) - 2)];
    many.extend(a);
    fs::write(&path, &many).unwrap();
    let last = Settled::open(&path);
    assert!(last.has(&a));
    last.add(&b);
    drop(last);
    assert!(!Settled::open(&path).has(&a));
    assert_eq!(fs::read(&path).unwrap(), b"");

    let nothing = Settled::nothing();
    nothing.add(&a);
    assert!(!nothing.has(&a));
}

#[test]
fn a_question_is_all_of_its_parts_in_their_order() {
    let questions: [&[&[u8]]; 6] = [
        &[],
        &[b""],
        &[b"ab", b"c"],
        &[b"a", b"bc"],
        &[b"abc"],
        &[b"c", b"ab"],
    ];
    let questions = questions.map(Settled::question);
    for (nth, question) in questions.iter().enumerate() {
        assert_eq!(questions.iter().position(|it| it == question), Some(nth));
    }
}

#[test]
fn a_case_that_is_settled_is_not_run_until_something_of_it_changes() {
    let folder = folder(
        "settled_cases",
        &[
            ("a.hype", "one"),
            ("a.out", "ONE"),
            ("b.hype", "two"),
            ("b.out", "TWO"),
            ("err_c.hype", "!three"),
            ("err_c.err", "!THREE"),
            ("repo.hype", "{repo}"),
            ("repo.out", "{REPO}"),
        ],
    );
    let path = SCRATCH.folder("settled_by_cases", &[]).join("settled");
    // The cases that are run, and what is wrong.
    let run = |asked: u8| {
        let ran = Mutex::new(Vec::new());
        let settled = Settled::open(&path);
        let cases = SettledCases {
            settled: &settled,
            asked: [asked; 32],
        };
        let checked = corpus(&folder).checked(cases, |name, text| {
            ran.lock().unwrap().push(String::from(name));
            shout(name, text)
        });
        let mut ran = ran.into_inner().unwrap();
        ran.sort();
        let count = ran.len() + checked.settled_count;
        assert_eq!((checked.case_count, count), (4, 4));
        (ran.join(" "), checked.mismatches.len())
    };
    let ran = |names: &str, wrong: usize| (String::from(names), wrong);
    let write = |name: &str, text: &str| fs::write(folder.join(name), text).unwrap();

    assert_eq!(run(0), ran("a.hype b.hype err_c.hype repo.hype", 0));
    assert_eq!(
        run(0),
        ran("repo.hype", 0),
        "it may read any file of the repository"
    );
    assert_eq!(
        run(1),
        ran("a.hype b.hype err_c.hype repo.hype", 0),
        "another compiler"
    );
    write("a.hype", "ONE");
    assert_eq!(run(0), ran("a.hype repo.hype", 0));
    assert_eq!(run(0), ran("repo.hype", 0));
    // What is wrong is asked each time.
    write("b.out", "TO");
    assert_eq!(run(0), ran("b.hype repo.hype", 1));
    assert_eq!(run(0), ran("b.hype repo.hype", 1));
    write("b.out", "TWO");
    assert_eq!(run(0), ran("repo.hype", 0));
    // One that no case gives, and one that a test alone reads.
    write("err_c.out", "");
    assert_eq!(run(0), ran("err_c.hype repo.hype", 1));
    assert_eq!(run(0), ran("err_c.hype repo.hype", 1));
    fs::remove_file(folder.join("err_c.out")).unwrap();
    // The last as an expectation of one target has it.
    for name in ["err_c.more", "err_c.x86_64-linux.more"] {
        for text in ["", "other"] {
            write(name, text);
            assert_eq!(run(0), ran("err_c.hype repo.hype", 0), "{name}");
            assert_eq!(run(0), ran("repo.hype", 0), "{name}");
        }
    }
}

/// As a check of each target would: where the last one is wrong, the next run would have it right by the first.
#[test]
#[should_panic(expected = "two checks of these cases ask by one question")]
fn two_checks_of_one_folder_ask_by_two_questions() {
    let folder = folder("asked_twice", &[("a.hype", "one"), ("a.out", "ONE")]);
    let path = SCRATCH.folder("asked_twice_settled", &[]).join("settled");
    let settled = Settled::open(&path);
    let asked = |nth: u8| SettledCases {
        settled: &settled,
        asked: [nth; 32],
    };
    for nth in [0, 1, 0] {
        let _ = corpus(&folder).checked(asked(nth), shout);
    }
}

#[test]
fn what_is_left_out_is_told() {
    assert_eq!(left_out("a", 0, 3), None);
    assert_eq!(
        left_out("a", 2, 3).unwrap(),
        "a: 2 of 3 were right before, HYPE_RERUN=1 asks again\n"
    );
    assert_eq!(
        left_out("a", 1, 1).unwrap(),
        "a: was right before, HYPE_RERUN=1 asks again\n"
    );
}
