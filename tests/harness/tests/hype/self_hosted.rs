//! The compiler in Hype against the one in C, which builds it: on every suite, on the packages of
//! the repository and on changed copies of the cases. `cargo gate-self` runs these, a lane of its
//! own. Checking the library is most of what a run costs, so no case has it checked that need not.

use std::collections::{BTreeMap, HashSet};
use std::fmt::Write as _;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::slice;
#[cfg(unix)]
use std::thread;

use harness::{
    Corpus, Executable, Fixture, Mode, Mutator, Outcome, Suite, hype_files, is_manifest_path,
    repository, side_by_side,
};

use crate::bootstrap::{BOOTSTRAP, bootstrap};
#[cfg(unix)]
use crate::compiler::scratch_left_in;
use crate::compiler::{COMPILER, PACKAGE, checkers, hype};
use crate::host::{HOST, LINUX_HOSTS, TARGETS, WINDOWS, executable_name, mark_of_hype};
#[cfg(unix)]
use crate::links_among_modules_are_told;
use crate::program::Program;
use crate::random_program::RandomPrograms;
use crate::run::{End, Run, WELL, ended, gave, printed, transcript};
use crate::texts::{OF_BOTH, OF_HYPE, Text, facts, trees};
use crate::{
    SCRATCH, children_beside, copy_tree, leave_out, library_beside, lists_addresses,
    repository_beside, starts_others, std_and_a_program, with_dot_names, workspace,
};

#[test]
#[ignore = "`cargo gate-self` runs it"]
fn a_bootstrap_reads_the_rest_of_a_file_with_an_impl_for_f16() {
    let root = SCRATCH.folder(
        "self/subset",
        &[
            ("package.hype", b"name = \"test.subset\"\n"),
            (
                "src/main.hype",
                b"use mixed.value\nfn main() { let n = value() }\n",
            ),
            (
                "src/half.hype",
                b"fn half() {\n    let v = 1.0_f16// A half.\n}\n",
            ),
            (
                "src/mixed.hype",
                b"pub trait Run { fn fire() }\n\
                impl Run for f16 {\n    fn fire() { if true { 1.0_f16.drop() } }\n}\n\
                pub fn value() -> i64 { 0x5_f16 }\n",
            ),
            ("src/other.hype", b"async fn f() {}\n"),
            ("src/other/child.hype", b"fn local() -> u8 { 5 }\n"),
        ],
    );
    for compiler in checkers() {
        let run = ended(
            Command::new(compiler).args(["check", "--dump", "mir"]),
            &root,
        );
        assert_eq!(run.end, End::Status(0), "{}", run.stderr);
        let names: Vec<_> = run
            .stdout
            .lines()
            .filter(|line| !line.starts_with(' ') && !line.ends_with(':'))
            .collect();
        if compiler == COMPILER.as_path() {
            assert_eq!(
                names,
                [
                    "half.half",
                    "main.main",
                    "mixed.<f16 as Run>.fire",
                    "mixed.value",
                    "other.f",
                    "other.child.local"
                ]
            );
        } else {
            assert_eq!(names, ["main.main", "mixed.value"]);
        }
    }
}

/// A run of `check` shared by the compilers.
#[derive(Debug)]
struct Check {
    folder: PathBuf,
    package: String,
    dump: &'static str,
    target: &'static str,
    expects: Expects,
}

/// What is known of a check before it runs.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Expects {
    /// Nothing is wrong. An error leaves the dump out, and two runs without one are the same.
    Dump,
    /// Each file is read, and what is wrong is told of the code: a file that is not there leaves both
    /// compilers with nothing to differ in.
    Read,
    /// A path of it may lead nowhere, and a manifest may be none.
    Anything,
    /// Both compilers refuse it, or neither does and the dumps are the same. What each says of a
    /// program that parses and is wrong is held by the cases: past them, the bootstrap tells some
    /// errors in other words, and goes on from an error to others.
    Verdict,
}

/// What a check gives by the compiler in Hype, and by the bootstrap.
#[derive(Debug)]
struct Runs {
    given: Run,
    expected: Run,
}

impl Runs {
    fn agree(&self, expects: Expects) -> bool {
        let refuses = |run: &Run| run.end == End::Status(1) && run.stderr.contains(": error: ");
        self.given == self.expected
            || expects == Expects::Verdict && refuses(&self.given) && refuses(&self.expected)
    }
}

impl Check {
    /// The first difference from the bootstrap, or nothing.
    fn difference(&self) -> String {
        let runs = self.runs();
        let is_expected = match self.expects {
            Expects::Dump => runs.expected.end == End::Status(0),
            Expects::Read => !runs.expected.is_unread(),
            Expects::Anything | Expects::Verdict => true,
        };
        if !is_expected {
            let place = self.folder.join(&self.package);
            return format!("{}: {}", place.display(), runs.expected.stderr);
        }
        self.difference_of(runs)
    }

    fn runs(&self) -> Runs {
        let Self {
            folder,
            package,
            dump,
            target,
            expects: _,
        } = self;
        let args = ["check", "--dump", dump, "--target", target, package];
        Runs {
            given: hype(folder, &args),
            expected: bootstrap(folder, &args),
        }
    }

    fn difference_of(&self, runs: Runs) -> String {
        if runs.agree(self.expects) {
            return String::new();
        }
        let first = first_difference(runs.given, runs.expected);
        let place = self.folder.join(&self.package);
        format!(
            "{} for {}, {}:\n{first}",
            place.display(),
            self.target,
            self.dump
        )
    }
}

/// Changed cases, each a package in the folder of its name, which the compilers check as one
/// workspace: `core` is read once for all of them, which is most of what one alone costs.
#[derive(Debug)]
struct Batch {
    folder: PathBuf,
    members: Vec<String>,
    dump: &'static str,
    expects: Expects,
}

impl Batch {
    const MEMBERS_MAX: usize = 64;

    /// What differs from the bootstrap. An error in one member leaves out the dump of
    /// all, so those with none are checked again without the others. One that has an error then had it hidden,
    /// as what is told once a program is, and each is checked alone.
    fn difference(&self) -> String {
        let (all, runs) = self.together(&self.members);
        // The manifests are the test's own.
        for file in ["/package.hype:", "workspace.hype:"] {
            let errors = &runs.expected.stderr;
            assert!(!errors.contains(file), "{errors}");
        }
        let refused = self.refused(&runs.expected);
        if !runs.agree(self.expects) || self.refused(&runs.given) != refused {
            return self.apart(&self.members, all.difference_of(runs));
        }
        let mut right = self.members.clone();
        right.retain(|member| !refused.contains(&member.as_str()));
        if right.is_empty() {
            return String::new();
        }
        let (again, runs) = self.together(&right);
        if runs.given == runs.expected && !runs.expected.stderr.contains("error: ") {
            return String::new();
        }
        self.apart(&right, again.difference_of(runs))
    }

    /// The members in which a run of them all tells of an error.
    fn refused(&self, run: &Run) -> Vec<&str> {
        let places = run
            .stderr
            .lines()
            .filter_map(|line| line.split_once(": error: "));
        let folders = places.filter_map(|(place, _)| place.split_once('/'));
        let wrong: HashSet<&str> = folders.map(|(folder, _)| folder).collect();
        let members = self.members.iter().map(String::as_str);
        members.filter(|member| wrong.contains(member)).collect()
    }

    fn together(&self, members: &[String]) -> (Check, Runs) {
        let text = format!("members = [\"{}\"]\n", members.join("\", \""));
        fs::write(self.folder.join("workspace.hype"), text).unwrap();
        let check = self.check(self.folder.clone());
        let runs = check.runs();
        (check, runs)
    }

    /// What is different in each of `members` alone, or where nothing is, `together`.
    fn apart(&self, members: &[String], together: String) -> String {
        fs::remove_file(self.folder.join("workspace.hype")).unwrap();
        let alone = members
            .iter()
            .map(|member| self.check(self.folder.join(member)).difference());
        let alone: String = alone.collect();
        if alone.is_empty() { together } else { alone }
    }

    fn check(&self, folder: PathBuf) -> Check {
        Check {
            folder,
            package: String::from("."),
            dump: self.dump,
            target: TARGETS[0].0,
            expects: self.expects,
        }
    }
}

/// A build of a package by the compiler in Hype, and what that and the program give.
#[derive(Debug)]
struct Build {
    /// Where it is run from, and the package's path from there.
    above: PathBuf,
    package: String,
    target: &'static str,
    /// Never where `build` puts it itself: that is the compiler these run.
    output: PathBuf,
    built: String,
    /// What the executable gives, where it runs on this machine.
    ran: Option<String>,
}

impl Build {
    /// What is different from what is expected, or nothing. The compiler holds each register it
    /// reads to what was put there.
    fn difference(&self) -> String {
        let Self {
            above,
            package,
            target,
            output,
            built,
            ran,
        } = self;
        let path = output.to_str().unwrap();
        let args = ["build", "--verify", "--target", target, "--output", path];
        let given = transcript(hype(above, &[&args[..], &[package]].concat()));
        if given != *built {
            return format!("{package} for {target}:\n{given}expected:\n{built}");
        }
        let Some(ran) = ran else {
            return String::new();
        };
        let given = transcript(ended(&mut Command::new(output), above));
        if given == *ran {
            String::new()
        } else {
            format!("{package} on {target}:\n{given}expected:\n{ran}")
        }
    }
}

/// The first line that two runs do not share, with the few before it: a dump is long.
pub(crate) fn first_difference(run: Run, expected: Run) -> String {
    const LINES_BEFORE: usize = 3;
    let (run, expected) = (transcript(run), transcript(expected));
    let given: Vec<&str> = run.lines().collect();
    let wanted: Vec<&str> = expected.lines().collect();
    let same = given.iter().zip(&wanted).take_while(|(a, b)| a == b);
    let at = same.count();
    let before = given[at.saturating_sub(LINES_BEFORE)..at].join("\n");
    let line = |lines: &[&str]| String::from(lines.get(at).copied().unwrap_or("the end"));
    format!(
        "{before}\nline {}, given:\n{}\nexpected:\n{}\n",
        at + 1,
        line(&given),
        line(&wanted)
    )
}

fn hold(checks: &[Check]) {
    assert!(!checks.is_empty());
    let wrong = side_by_side(checks, |_, check| check.difference()).concat();
    assert!(wrong.is_empty(), "{wrong}");
}

/// A case of a suite, written as a package.
#[derive(Debug)]
pub(crate) struct Case {
    pub(crate) folder: PathBuf,
    /// Whether its manifest names the standard library.
    has_library: bool,
}

impl Case {
    fn above(&self) -> PathBuf {
        self.folder.parent().unwrap().to_path_buf()
    }

    pub(crate) fn name(&self) -> String {
        String::from(self.folder.file_name().unwrap().to_str().unwrap())
    }
}

/// The cases of a corpus, each a package in a folder of its name, all beside the library in the
/// folder of the corpus in `group`.
pub(crate) fn cases(group: &str, corpus: &Corpus) -> Vec<Case> {
    let suite = corpus.folder.file_name().unwrap().to_str().unwrap();
    let group = format!("{group}/{suite}");
    library_beside(&group);
    let cases = corpus.cases();
    let written = cases.iter().map(|path| {
        let text = fs::read_to_string(path).unwrap();
        let file = path.file_name().unwrap().to_str().unwrap();
        let folder = Program::of_case(&group, file, &text).folder();
        let manifest = fs::read_to_string(folder.join("package.hype")).unwrap();
        Case {
            has_library: manifest.contains("library/std"),
            folder,
        }
    });
    written.collect()
}

/// The cases of a suite that both compilers check, beside what both have of the library.
fn cases_of_both(suite: Suite) -> Vec<Case> {
    let cases = cases("self", &suite.corpus().of(OF_BOTH));
    leave_out(&cases[0].above().join("library"));
    cases
}

/// The checks of a suite whose cases may be wrong, each alone, for the first target.
fn checks_apart(suite: Suite, dump: &'static str) -> Vec<Check> {
    let cases = cases_of_both(suite).into_iter();
    let checks = cases.map(|case| Check {
        folder: case.folder,
        package: String::from("."),
        dump,
        target: TARGETS[0].0,
        expects: Expects::Read,
    });
    checks.collect()
}

/// The checks of a suite whose cases have nothing wrong, for the first target: of the programs
/// with the library as one workspace, which has it checked once, and of every other case alone.
/// What each lists as `allow_unsafe` is the workspace's to say.
fn checks_together(suite: Suite) -> Vec<Check> {
    let (together, alone): (Vec<_>, Vec<_>) = cases_of_both(suite)
        .into_iter()
        .partition(|case| case.has_library);
    let root = together[0].folder.parent().unwrap();
    let members: Vec<String> = together
        .iter()
        .map(|case| case.folder.file_name().unwrap().to_str().unwrap())
        .map(|name| format!("    \"{name}\",\n"))
        .collect();
    for case in &together {
        let path = case.folder.join("package.hype");
        let manifest = fs::read_to_string(&path).unwrap();
        let of_member: Vec<&str> = manifest
            .split_inclusive('\n')
            .filter(|line| !line.starts_with("allow_unsafe = "))
            .collect();
        fs::write(path, of_member.concat()).unwrap();
    }
    let text = format!(
        "members = [\n{}]\nallow_unsafe = [\"hype.std\"]\n",
        members.concat()
    );
    fs::write(root.join("workspace.hype"), text).unwrap();
    let folders = alone.iter().map(|case| case.folder.as_path());
    let checks = folders.chain([root]).map(|folder| Check {
        folder: folder.to_path_buf(),
        package: String::from("."),
        dump: "mir",
        target: TARGETS[0].0,
        expects: Expects::Dump,
    });
    checks.collect()
}

/// What the backend is given of each program, which the compiler in Hype alone has.
#[test]
#[ignore = "`cargo gate-self` runs it"]
fn ir() {
    library_beside("ir");
    Suite::Ir.corpus().check(Mode::from_env(), |case, text| {
        let Program { above, name } = Program::of_case("ir", case, text);
        let args = ["check", "--dump", "ir", "--target", TARGETS[0].0, &name];
        let run = hype(&above, &args);
        assert_eq!(run.end, End::Status(0), "{}", run.stderr);
        vec![Outcome {
            extension: "ir",
            text: run.stdout,
        }]
    });
}

/// The cases with a file that the bootstrap leaves out: the errors and the bodies of each.
#[test]
#[ignore = "`cargo gate-self` runs it"]
fn a_case_of_this_compiler_alone_is_checked() {
    library_beside("alone");
    for (suite, form) in [(Suite::Check, "hir"), (Suite::Mir, "mir")] {
        let corpus = suite.corpus().of(OF_HYPE);
        corpus.check(Mode::from_env(), |name, text| {
            Program::of_case("alone", name, text).checked(&COMPILER, form)
        });
    }
    // Only so is what one gives written down: `a_program_gives_what_its_case_says` holds each to it.
    library_beside("alone-run");
    let corpus = Suite::Run.corpus().of(OF_HYPE);
    corpus.check(Mode::from_env(), |name, text| {
        let Program { above, name } = Program::of_case("alone-run", name, text);
        let output = format!("{name}.exe");
        let built = hype(&above, &["build", "--output", &output, &name]);
        assert_eq!(transcript(built), "--- status 0\n", "{name}");
        let given = ended(&mut Command::new(above.join(output)), &above);
        vec![Outcome {
            extension: "out",
            text: transcript(given),
        }]
    });
}

/// Those of the library, of the compiler in Hype and of the examples.
#[test]
#[ignore = "`cargo gate-self` runs it"]
fn the_packages_of_the_repository_pass_their_tests() {
    let above = repository_beside("self-tests");
    let run = hype(&above, &["test"]);
    assert_eq!(run.end, End::Status(0), "{}{}", run.stdout, run.stderr);
    // A test that no longer runs is no failure of its own.
    let mut left_out = members_with_tests();
    assert!(left_out.len() > 20, "{left_out:?}");
    left_out.retain(|name| !run.stdout.contains(&format!("test {name}/")));
    assert_eq!(left_out, [""; 0], "{}", run.stdout);
}

/// The names of the packages of the workspace that have a test.
fn members_with_tests() -> Vec<String> {
    let read = |path: &str| fs::read_to_string(repository().join(path)).unwrap();
    let workspace = read("workspace.hype");
    let (_, members) = workspace.split_once("members = [").unwrap();
    let (members, _) = members.split_once(']').unwrap();
    let files = hype_files();
    let has_test = |member: &str| {
        let sources = format!("{member}/src/");
        let mut files = files.iter().filter(|path| path.starts_with(&sources));
        files.any(|path| read(path).lines().any(|line| line.starts_with("test \"")))
    };
    let members = members.split('"').skip(1).step_by(2);
    let members = members.filter(|member| has_test(member));
    let name_of = |member: &str| {
        let manifest = read(&format!("{member}/package.hype"));
        let name = manifest.lines().find_map(|line| {
            let line = line.strip_prefix("name = \"")?;
            line.strip_suffix('"')
        });
        String::from(name.unwrap())
    };
    members.map(name_of).collect()
}

/// The parser in C is held to `tests/syntax` and `tests/manifest` alone, and the one in Hype to what it
/// prints: of those, of every other Hype file of the repository, and of
/// changes of the cases of both suites, most of which do not parse.
#[test]
#[ignore = "`cargo gate-self` runs it"]
fn a_file_is_parsed_as_the_bootstrap_parses_it() {
    /// How many files one run is given: a process each would cost more than the parsing, and a
    /// command line has a length.
    const FILES_PER_RUN: usize = 32;
    const MUTANTS_PER_CASE: usize = 16;
    const SEED: u64 = 0x9e37_79b9_7f4a_7c15;

    let root = repository();
    let (manifests, sources): (Vec<_>, Vec<_>) = hype_files()
        .into_iter()
        .partition(|path| is_manifest_path(path) || path.starts_with("tests/manifest/"));

    let mut mutator = Mutator::new(SEED);
    // Changes of the cases of a suite, one piled on the other, and the folder they lie in.
    let mut mutants_of = |suite: &str, paths: &[String]| {
        let mut mutants = Vec::new();
        for path in paths.iter().filter(|path| path.starts_with(suite)) {
            let mut text = fs::read_to_string(root.join(path)).unwrap();
            for _ in 0..MUTANTS_PER_CASE {
                mutator.mutate(&mut text);
                mutants.push((format!("{}.hype", mutants.len()), text.clone()));
            }
        }
        let written: Vec<(&str, &[u8])> = mutants
            .iter()
            .map(|(path, text)| (path.as_str(), text.as_bytes()))
            .collect();
        let folder = SCRATCH.folder(&format!("self/{suite}"), &written);
        let paths: Vec<String> = mutants.into_iter().map(|(path, _)| path).collect();
        (folder, paths)
    };
    let (source_folder, source_mutants) = mutants_of("tests/syntax/", &sources);
    let (manifest_folder, manifest_mutants) = mutants_of("tests/manifest/", &manifests);

    let runs: Vec<(&Path, bool, &[String])> = [
        (root.as_path(), true, &manifests),
        (root.as_path(), false, &sources),
        (source_folder.as_path(), false, &source_mutants),
        (manifest_folder.as_path(), true, &manifest_mutants),
    ]
    .into_iter()
    .flat_map(|(folder, is_manifest, paths)| {
        assert!(!paths.is_empty());
        let runs = paths.chunks(FILES_PER_RUN);
        runs.map(move |paths| (folder, is_manifest, paths))
    })
    .collect();
    let given = |folder: &Path, is_manifest: bool, paths: &[String]| {
        let flag = is_manifest.then_some("--manifest");
        let mut command = Command::new(&*COMPILER);
        ended(command.arg("syntax").args(flag).args(paths), folder)
    };
    let wrong = side_by_side(&runs, |_, &(folder, is_manifest, paths)| {
        let read = |path: &String| fs::read_to_string(folder.join(path)).unwrap();
        let texts: Vec<String> = paths.iter().map(read).collect();
        let texts = paths.iter().zip(&texts).map(|(path, text)| Text {
            path,
            text,
            is_manifest,
        });
        let expected = trees(&texts.collect::<Vec<_>>());
        if given(folder, is_manifest, paths) == printed(&expected.concat()) {
            return String::new();
        }
        let alone: String = paths
            .iter()
            .zip(expected)
            .filter_map(|(path, expected)| {
                let run = given(folder, is_manifest, slice::from_ref(path));
                let expected = printed(&expected);
                (run != expected).then(|| {
                    let place = folder.join(path);
                    format!(
                        "{}:\n{}\n",
                        place.display(),
                        first_difference(run, expected)
                    )
                })
            })
            .collect();
        assert!(!alone.is_empty(), "wrong together alone: {paths:?}");
        alone
    });
    let wrong = wrong.concat();
    assert!(wrong.is_empty(), "{wrong}");
}

/// How many of each thing that nests stand in one another at most, in both compilers: one more, and the text is
/// told to be too deep, with nothing said beside that. What stands around them takes the rest of the 256 levels.
#[test]
#[ignore = "`cargo gate-self` runs it"]
fn what_nests_is_as_deep_as_the_bootstrap_has_it() {
    /// What is before the nest, what opens a level, what is in the innermost, what closes a level, and the
    /// most levels.
    type Nest<'text> = (&'text str, &'text str, &'text str, &'text str, usize);

    let nests: [Nest<'_>; 12] = [
        ("fn f() { ", "[", "1", "]", 253),
        ("fn f() { ", "g(", "1", ")", 253),
        ("fn f() { ", "|| ", "1", "", 253),
        // Three levels each: two operators and the parentheses.
        ("fn f() { ", "2 * (1 + ", "1", ")", 84),
        // A text and its substitution.
        ("fn f() { ", "\"${", "1", "}\"", 126),
        // A block and the statement it is.
        ("fn f() {\n", "{\n", "", "}\n", 127),
        ("fn f() {\n", "comptime if a {\n", "", "}\n", 84),
        (
            "fn f() {\n",
            "comptime match x {\n_ => {\n",
            "",
            "}\n}\n",
            63,
        ),
        ("fn f() { let ", "A(", "a", ")", 252),
        ("struct S { a: ", "*", "u8", "", 253),
        ("struct S { a: ", "V[", "u8", "]", 253),
        ("struct S { a: ", "fn(", "", ")", 254),
    ];
    let texts: Vec<(String, String)> = nests
        .iter()
        .enumerate()
        .flat_map(|(nth, &(before, open, inner, close, most))| {
            let end = match before {
                "fn f() { let " => " = b }\n",
                before if before.ends_with('\n') => "}\n",
                _ => " }\n",
            };
            [most, most + 1].map(|count| {
                let (open, close) = (open.repeat(count), close.repeat(count));
                (
                    format!("{nth}_{count}.hype"),
                    format!("{before}{open}{inner}{close}{end}"),
                )
            })
        })
        .collect();
    let files: Vec<(&str, &[u8])> = texts
        .iter()
        .map(|(path, text)| (path.as_str(), text.as_bytes()))
        .collect();
    let folder = SCRATCH.folder("self/nests", &files);
    let sources: Vec<Text<'_>> = texts
        .iter()
        .map(|(path, text)| Text::of_file(path, text))
        .collect();
    for (nth, ((path, _), expected)) in texts.iter().zip(trees(&sources)).enumerate() {
        let errors = expected.matches(": error: ").count();
        let told = "error: nested deeper than 256 levels, ";
        let is_past = nth % 2 == 1;
        assert_eq!(errors, usize::from(is_past), "{path}");
        assert_eq!(expected.contains(told), is_past, "{path}");
        assert_eq!(
            hype(&folder, &["syntax", path]),
            printed(&expected),
            "{path}"
        );
    }
}

/// Takes out of the workspace the packages that the bootstrap is not held to, as the compiler does not use them.
fn leave_out_members(root: &Path) {
    let path = root.join("workspace.hype");
    let text = fs::read_to_string(&path).unwrap();
    let apart = [
        "library/crypto",
        "tests/crypto",
        "library/tls",
        "tests/tls",
        "library/http",
        "tests/http",
        "library/platform",
        "tests/platform",
        "library/window",
        "tests/window",
        "library/gpu",
        "tests/gpu",
        "examples/triangle",
    ];
    let of_both = |line: &&str| !apart.iter().any(|folder| line.contains(folder));
    let kept: Vec<&str> = text.lines().filter(of_both).collect();
    // Each package and its entry among the dependencies, two members of `tests/crypto`, three of `tests/tls`, two of `tests/http`, one
    // of `tests/platform`, one of `tests/window`, one of `tests/gpu` and one of
    // `examples`.
    assert_eq!(text.lines().count() - kept.len(), 23);
    fs::write(path, kept.join("\n")).unwrap();
}

/// The errors, the warnings and the bodies of each case, and of whole packages: some wrong, the
/// library for each target, and the workspace of the repository.
#[test]
#[ignore = "`cargo gate-self` runs it"]
fn a_package_is_checked_as_the_bootstrap_checks_it() {
    let mut checks = Vec::new();
    let root = repository_beside("self/of-both");
    // Where the repository has them, as one names the library by its path.
    let packages = root.join("tests/packages");
    copy_tree(&crate::packages(), &packages, 0);
    leave_out(&root);
    leave_out_members(&root);
    // Building core on its own exposes its typed bodies. Methods generated directly as MIR,
    // such as the built-in Show for an integer, have no source body to print there.
    for (package, dump) in [(".", "mir"), ("library/core", "hir")] {
        checks.push(Check {
            folder: root.clone(),
            package: String::from(package),
            dump,
            target: TARGETS[0].0,
            expects: Expects::Dump,
        });
    }
    for (target, _) in TARGETS {
        for package in ["library/core", "library/std"] {
            checks.push(Check {
                folder: root.clone(),
                package: String::from(package),
                dump: "mir",
                target,
                expects: Expects::Dump,
            });
        }
    }
    for entry in fs::read_dir(&packages).unwrap() {
        checks.push(Check {
            folder: packages.clone(),
            package: entry.unwrap().file_name().into_string().unwrap(),
            dump: "hir",
            target: TARGETS[0].0,
            expects: Expects::Read,
        });
    }
    // A member alone, whose `core` the workspace has.
    checks.push(Check {
        folder: packages,
        package: String::from("own_core/app"),
        dump: "mir",
        target: TARGETS[0].0,
        expects: Expects::Dump,
    });
    for (suite, dump) in [
        (Suite::Check, "hir"),
        (Suite::Mir, "mir"),
        (Suite::Build, "mir"),
    ] {
        checks.extend(checks_apart(suite, dump));
    }
    for suite in [Suite::Run, Suite::Target, Suite::Interpret] {
        checks.extend(checks_together(suite));
    }
    hold(&checks);
}

/// Machine code and the executable around it: of the compiler itself for every target, and of
/// each case that is no error, whose program gives what its `.out` says. A case of `run/` is built
/// for this machine and for one other target, which come in turn. Cost: a build that fails for one
/// target alone is found only where the case has its turn, and what a program gives there is not
/// known here: each target is a machine of CI's.
#[test]
#[ignore = "`cargo gate-self` runs it"]
fn a_program_gives_what_its_case_says() {
    let targets = TARGETS.map(|(target, _)| target);
    let is_host = |target: &str| target == *HOST;
    let (here, others): (Vec<_>, Vec<_>) = targets.into_iter().partition(|&it| is_host(it));
    // The longest first, so that none is left to run alone at the end.
    let root = COMPILER.ancestors().nth(3).unwrap();
    let compilers = SCRATCH.folder("self/compilers", &[]);
    // Under the name of the second, as an executable for Windows states that of its PDB.
    let third = |target: &str| {
        let folder = compilers.join(target);
        fs::create_dir_all(&folder).unwrap();
        folder.join(executable_name("hype", target))
    };
    let output =
        |above: &Path, name: &str, target: &str| above.join(format!("{name}-{target}.exe"));
    let mut builds: Vec<Build> = targets
        .into_iter()
        .map(|target| Build {
            above: root.to_path_buf(),
            package: String::from(PACKAGE),
            target,
            output: third(target),
            built: String::from(WELL),
            ran: None,
        })
        .collect();
    for (nth, (case, expected)) in expected("self/executables", Suite::Run).enumerate() {
        let other = others[nth % others.len()];
        builds.extend(here.iter().chain([&other]).map(|&target| Build {
            above: case.above(),
            package: case.name(),
            target,
            output: output(&case.above(), &case.name(), target),
            built: String::from(WELL),
            ran: is_host(target).then(|| expected.clone()),
        }));
    }
    for (case, expected) in expected("self/executables", Suite::Build) {
        builds.extend(targets.map(|target| Build {
            above: case.above(),
            package: case.name(),
            target,
            output: output(&case.above(), &case.name(), target),
            built: expected.clone(),
            ran: None,
        }));
    }
    for (case, expected) in expected("self/executables", Suite::Target) {
        for target in targets {
            let part = |command: &str| {
                let start = format!("=== {target}: {command}\n");
                let (_, from) = expected.split_once(&start)?;
                Some(from.split_once("=== ").map_or(from, |(part, _)| part))
            };
            // The interpreter alone knows the types of what it answers, and refuses some.
            let ran = part("interpret").filter(|ran| !ran.contains("error: the interpreter "));
            builds.push(Build {
                above: case.above(),
                package: case.name(),
                target,
                output: output(&case.above(), &case.name(), target),
                built: String::from(part("build").unwrap()),
                ran: ran.filter(|_| is_host(target)).map(String::from),
            });
        }
    }
    let wrong = side_by_side(&builds, |_, build| build.difference()).concat();
    assert!(wrong.is_empty(), "{wrong}");

    // The one built by itself builds itself again, and they are the same.
    let [second, third] = [COMPILER.clone(), third(*HOST)].map(|path| fs::read(path).unwrap());
    assert!(second == third, "the second and the third compiler differ");
}

/// The same seeds give the same results with every compiler. Hype also builds the async form.
#[test]
#[ignore = "`cargo gate-self` runs it"]
fn programs_made_at_random_do_the_same() {
    const PROGRAMS: u64 = 8;
    /// Checking the library is most of what a build of one seed costs.
    const SEEDS_PER_PROGRAM: u64 = 8;
    library_beside("self/random");
    let firsts: Vec<u64> = (0..PROGRAMS).map(|nth| nth * SEEDS_PER_PROGRAM).collect();
    let wrong = side_by_side(&firsts, |_, &first| {
        let programs = RandomPrograms::of(first..first + SEEDS_PER_PROGRAM);
        let package =
            |kind: &str, text: &str| Program::new("self/random", &format!("{kind}{first}"), text);
        let plain = package("plain", &programs.plain());
        let waiting = package("waiting", &programs.waiting());
        let run = |compiler: &Path, program: &Program| {
            let Program { above, name } = program;
            let output = program.folder().join("built.exe");
            let verify = (compiler == COMPILER.as_path()).then_some("--verify");
            let mut build = Command::new(compiler);
            build
                .args(["build", "--output"])
                .arg(&output)
                .args(verify)
                .arg(name);
            let built = ended(&mut build, above);
            if built.end != End::Status(0) {
                return transcript(built);
            }
            let result = ended(&mut Command::new(&output), above);
            fs::remove_file(output).unwrap();
            transcript(result)
        };
        let expected = run(&BOOTSTRAP, &plain);
        assert!(expected.ends_with(WELL), "{first}: {expected}");
        let count = usize::try_from(SEEDS_PER_PROGRAM).unwrap() * RandomPrograms::LINES_PER_SEED;
        assert_eq!(expected.lines().count(), count + 1, "{first}: {expected}");
        let mut wrong = String::new();
        for program in [&plain, &waiting] {
            let given = run(&COMPILER, program);
            if given != expected {
                let same = given.lines().zip(expected.lines());
                let same = same.take_while(|(a, b)| a == b).count();
                let seed = first + u64::try_from(same / RandomPrograms::LINES_PER_SEED).unwrap();
                write!(
                    wrong,
                    "{} from seed {seed} on:\n{given}expected:\n{expected}",
                    program.name
                )
                .unwrap();
            }
        }
        wrong
    });
    let wrong = wrong.concat();
    assert!(wrong.is_empty(), "{wrong}");
}

#[test]
#[ignore = "`cargo gate-self` runs it"]
fn a_program_the_one_in_hype_builds_starts_others() {
    let package = children_beside("self/children");
    let targets = TARGETS.map(|(target, _)| target);
    let built = side_by_side(&targets, |_, target| {
        hype(&package, &["build", "--verify", "--target", target])
    });
    for (target, built) in targets.iter().zip(built) {
        assert_eq!(built, printed(""), "{target}");
    }
    starts_others(&package);
}

/// The cases of a suite, each with what its `.out` says.
fn expected(group: &str, suite: Suite) -> impl Iterator<Item = (Case, String)> {
    let corpus = suite.corpus();
    let paths = corpus.cases();
    let expected = paths
        .into_iter()
        .map(|path| fs::read_to_string(path.with_extension("out")).unwrap());
    cases(group, &corpus).into_iter().zip(expected)
}

#[test]
#[ignore = "`cargo gate-self` runs it"]
fn an_executable_of_the_one_in_hype_lists_each_address_its_data_holds() {
    lists_addresses("self/tables", hype, mark_of_hype);
}

/// The system puts a program at another address each time, whether or not it loads a library, and what it says of
/// its own addresses is right. No one writes to them once it has started.
#[test]
#[ignore = "`cargo gate-self` runs it"]
fn a_program_is_at_an_address_no_one_knows() {
    const PROGRAM: &str = "\
use core.alloc.Heap
use std.env.Env
use std.out.Out

EXTERN
comptime NAMES = [\"a\", \"b\"]

fn main(heap: Heap) uses Env, Out {
    CALL
    let names = &NAMES
    let at: *Array[&Str, 2] = names
    Out.print(\"${names[0]}${names[1]} ${at.address()}\")
    let args = Env.args() catch _ { return }
    if args.len() > 1 {
        let at: *mut usize = at.cast_mut().cast()
        unsafe { at.write(0) }
        Out.print(\"written\")
    }
}
";
    library_beside("self/moved");
    let mut programs = vec![("bare", *HOST, "", "")];
    for target in &*LINUX_HOSTS {
        let declared = "unsafe extern \"libc.so.6\" fn getpid() -> i32";
        programs.push(("linked", target, declared, "unsafe { getpid() }.drop()"));
    }
    for (name, target, declared, call) in programs {
        let text = PROGRAM.replace("EXTERN", declared).replace("CALL", call);
        let text = format!(
            "//- package\nname = \"corpus.{name}\"\nunsafe = true\nallow_unsafe = [\"hype.std\"]\n\
             dependencies = (std: (path: \"../library/std\"))\n//- main\n{text}"
        );
        let program = Program::of_case("self/moved", name, &text);
        let args = ["build", "--verify", "--target", target, &program.name];
        assert_eq!(hype(&program.above, &args), printed(""));
        let run = |args: &[&str]| ended(program.native_of(target).args(args), &program.above);
        let address = |run: &Run| {
            let line = run.stdout.lines().next().unwrap();
            line.strip_prefix("ab ").unwrap().parse::<u64>().unwrap()
        };
        let runs = [(); 8].map(|()| run(&[]));
        for one in &runs {
            assert_eq!((one.end, &*one.stderr), (End::Status(0), ""));
        }
        let addresses: HashSet<u64> = runs.iter().map(address).collect();
        // Windows chooses one for as long as the system runs.
        if *HOST != WINDOWS {
            assert!(addresses.len() > 1, "{name}: {addresses:?}");
        }
        let written = run(&["write"]);
        assert_eq!(written.end, End::FAULT, "{name}");
        assert_eq!(written.stdout.lines().count(), 1, "{name}");
    }
}

/// An executable for Windows and one for macOS load each library that a function it calls is declared of, and
/// no other. On Linux each is named.
#[test]
#[ignore = "`cargo gate-self` runs it"]
fn an_executable_loads_the_libraries_its_functions_name() {
    const PROGRAM: &str = "\
//- package
name = \"mona.sockets\"
unsafe = true
allow_unsafe = [\"hype.std\"]
dependencies = (std: (path: \"../library/std\"))
//- main
unsafe extern \"ws2_32.dll\" fn WSASetLastError(error: i32)
unsafe extern fn GetTickCount64() -> u64
unsafe extern \"ws2_32.dll\" fn WSAGetLastError() -> i32
unsafe extern \"bcrypt.dll\" fn BCryptCloseAlgorithmProvider(handle: usize, flags: u32) -> i32
unsafe extern \"unused.dll\" fn unused()

fn main() -> u8 {
    unsafe {
        WSASetLastError(7)
        if GetTickCount64() == 0 || BCryptCloseAlgorithmProvider(0, 0) == 0 { return 1 }
        WSASetLastError(7)
        u8.wrapping_from(WSAGetLastError())
    }
}

fn never_called() { unsafe { unused() } }
";
    library_beside("self/libraries");
    let program = Program::of_case("self/libraries", "sockets", PROGRAM);
    let built = |target: &str| {
        let args = ["build", "--verify", "--target", target, &program.name];
        transcript(hype(&program.above, &args))
    };
    assert_eq!(built(WINDOWS), "--- status 0\n");
    let file = fs::read(program.executable(WINDOWS)).unwrap();
    let mut slots = Vec::new();
    let libraries: Vec<(String, Vec<String>)> = Executable::pe_imports(&file)
        .into_iter()
        .map(|(library, functions)| {
            slots.extend(functions.iter().map(|&(_, slot)| slot));
            let mut names: Vec<_> = functions.into_iter().map(|(name, _)| name).collect();
            names.sort_unstable();
            (library, names)
        })
        .collect();
    let of = |library: &str| {
        let found: Vec<_> = libraries
            .iter()
            .filter(|(name, _)| name == library)
            .collect();
        assert_eq!(found.len(), 1, "{libraries:?}");
        found[0].1.join(" ")
    };
    assert_eq!(libraries.len(), 3, "{libraries:?}");
    assert_eq!(of("ws2_32.dll"), "WSAGetLastError WSASetLastError");
    assert_eq!(of("bcrypt.dll"), "BCryptCloseAlgorithmProvider");
    assert!(of("kernel32.dll").contains("GetTickCount64"));
    slots.sort_unstable();
    let count = slots.len();
    slots.dedup();
    assert_eq!(slots.len(), count, "a slot each");
    if *HOST == WINDOWS {
        assert_eq!(
            ended(&mut program.native(), &program.above),
            gave(7, "", "")
        );
    }

    assert_eq!(built("aarch64-macos"), "--- status 0\n");
    let file = fs::read(program.executable("aarch64-macos")).unwrap();
    let libraries = Executable::macho_imports(&file);
    let paths: Vec<_> = libraries.iter().map(|(path, _)| &**path).collect();
    let system = "/usr/lib/libSystem.B.dylib";
    assert_eq!(paths, [system, "ws2_32.dll", "bcrypt.dll"]);
    // The program ends by `exit`, which writes what C holds of its files, and a panic by `_exit`.
    for function in ["_GetTickCount64", "_exit", "__exit"] {
        assert!(
            libraries[0].1.iter().any(|name| name == function),
            "{function}"
        );
    }
    assert_eq!(libraries[1].1, ["_WSASetLastError", "_WSAGetLastError"]);
    assert_eq!(libraries[2].1, ["_BCryptCloseAlgorithmProvider"]);

    let of_linux = format!(
        "\
--- stderr
{}/src/main.hype:2:18: error: an external function names its library on Linux, as `extern \"libc.so.6\"`, and `GetTickCount64` names none
unsafe extern fn GetTickCount64() -> u64
                 ^^^^^^^^^^^^^^
--- status 1
",
        program.name
    );
    assert_eq!(built("x86_64-linux"), of_linux);
}

/// A program whose stack is full says so and ends as one that panicked, whichever thread's it is and however
/// much of it a function takes at once. Any other fault ends it as the system has it. On Linux a program that
/// loads a library has threads of another kind.
#[test]
#[ignore = "`cargo gate-self` runs it"]
fn a_program_with_no_stack_left_says_so() {
    const PROGRAM: &str = "\
use core.cmp.{max, min}
use core.ptr.dangling
use std.env.Env
use std.out.Out
use std.threads.Threads
LIBRARY
fn down(n: u64) -> u64 { if n == 0 { 0 } else { down(n + 1) + 1 } }

fn wide(n: u64) -> u64 {
    let room: Array[u64, 10000] = Array.filled(n)
    if n == 0 { 0 } else { wide(n + 1) + room[usize.from(n % 10000)] }
}

fn here() -> usize {
    mut byte = 0_u8
    let at: *mut u8 = &mut byte
    at.address()
}

fn main() uses Env, Out, Threads {
    Out.print(\"started\")
    CALL
    let args = Env.args() catch _ { return }
    match args[1] {
        \"down\" => { down(1).drop() },
        \"wide\" => { wide(1).drop() },
        \"thread\" => {
            let first = here()
            Threads.run(2, |_| {
                let apart = max(first, here()) - min(first, here())
                // The first thread waits for the other to end the program.
                while apart < 0x100000 && here() != 0 { }
                down(1).drop()
            })
        },
        _ => {
            let nowhere: *mut u64 = dangling()
            unsafe { nowhere.write(1) }
        },
    }
}
";
    library_beside("self/stack");
    let mut programs = vec![("alone", *HOST, "", "")];
    for target in &*LINUX_HOSTS {
        programs.push((
            "linked",
            target,
            "unsafe extern \"libc.so.6\" fn getpid() -> i32\n",
            "unsafe { getpid() }.drop()",
        ));
    }
    for (name, target, library, call) in programs {
        let main = PROGRAM.replace("LIBRARY\n", library).replace("CALL", call);
        let text = format!(
            "//- package\nname = \"corpus.{name}\"\nunsafe = true\nallow_unsafe = [\"hype.std\"]\n\
             dependencies = (std: (path: \"../library/std\"))\n//- main\n{main}"
        );
        let program = Program::of_case("self/stack", name, &text);
        let args = ["build", "--verify", "--target", target, &program.name];
        assert_eq!(hype(&program.above, &args), printed(""));
        for how in ["down", "wide", "thread"] {
            assert_eq!(
                ended(program.native_of(target).arg(how), &program.above),
                gave(101, "started\n", "panic: out of stack\n"),
                "{name} {target} {how}"
            );
        }
        let faulted = ended(program.native_of(target).arg("nowhere"), &program.above);
        assert_eq!((faulted.end, &*faulted.stderr), (End::FAULT, ""), "{name}");
    }
}

#[test]
#[ignore = "`cargo gate-self` runs it"]
fn a_name_that_starts_with_a_dot_is_no_module() {
    let folder = with_dot_names("self/dot_names");
    for command in ["check", "fmt"] {
        assert_eq!(hype(&folder, &[command]), printed(""), "{command}");
    }
}

#[cfg(unix)]
#[test]
#[ignore = "`cargo gate-self` runs it"]
fn a_link_is_no_module() {
    links_among_modules_are_told("self/module_links", |folder| hype(folder, &["check"]));
}

/// Whoever starts a program finds a whole one, also while it is built again.
#[cfg(unix)]
#[test]
#[ignore = "`cargo gate-self` runs it"]
fn a_program_is_there_while_it_is_built_again() {
    let folder = SCRATCH.folder(
        "self/built_again",
        &[
            ("package.hype", b"name = \"mona.game\"\nunsafe = true\n"),
            ("src/main.hype", b"fn main() { }\n"),
        ],
    );
    let build = || {
        let mut command = Command::new(&*COMPILER);
        command.args(["build", "--output", "game", "--target", "x86_64-linux"]);
        command
    };
    assert_eq!(ended(&mut build(), &folder), printed(""));
    let whole = fs::read(folder.join("game")).unwrap();
    for _ in 0..5 {
        let again = thread::scope(|scope| {
            let again = scope.spawn(|| ended(&mut build(), &folder));
            while !again.is_finished() {
                assert_eq!(fs::read(folder.join("game")).unwrap(), whole);
            }
            again.join().unwrap()
        });
        assert_eq!(again, printed(""));
    }
    assert_eq!(scratch_left_in(&folder), [""; 0]);
}

/// The first line of what is told, as the usage below it names each compiler's own commands.
#[test]
#[ignore = "`cargo gate-self` runs it"]
fn a_command_line_is_refused_as_the_bootstrap_refuses_it() {
    let lines: [&[&str]; 14] = [
        &[],
        &["nope"],
        &["--check"],
        &["check", "a", "b"],
        &["check", "-"],
        &["check", "--fast"],
        &["check", "--target"],
        &["check", "--target", "x"],
        &["check", "--dump", "x"],
        &["check", "--dump", "hir", "--dump", "mir"],
        &["build", "--check"],
        &["build", "--output", "a", "--output", "b"],
        &["help", "x"],
        &["help", "--x"],
    ];
    let folder = SCRATCH.folder("self/usage", &[]);
    for args in lines {
        let refused = |mut run: Run| {
            let (error, usage) = run.stderr.split_once("\n\n").unwrap();
            assert!(usage.starts_with("Usage: "), "{usage}");
            run.stderr.truncate(error.len());
            run
        };
        let expected = refused(bootstrap(&folder, args));
        assert_eq!(expected.end, End::Status(2), "{args:?}");
        assert_eq!(refused(hype(&folder, args)), expected, "{args:?}");
    }
}

/// What a manifest gets wrong, which no case of a suite holds.
#[test]
#[ignore = "`cargo gate-self` runs it"]
fn a_manifest_is_read_as_the_bootstrap_reads_it() {
    let manifests = [
        "",
        "// Nothing set.\n",
        "unsafe = true\nversion = \"1.0.0\"\n",
        "name = \"\"",
        "name = \"game\"",
        "name = \"mona.game\"",
        "name = \"mona.game.extra\"",
        "name = \"Mona.game\"",
        "name = \"mona.g\\x61me\"",
        "name = 1",
        "name = mona.game",
        "name = \"${a}.b\"",
        "name = \"game\"\nname = \"mona.game\"",
        "name = \"a.b\"\nname = \"a.b\"",
        "name \"a.b\"",
        "unsafe = true\ntitle = 1\n",
    ];
    // Each of these is of a manifest that names its package, after them.
    let lines = [
        "title = \"game\"",
        "unsafe true",
        "unsafe =",
        "= true",
        "unsafe = true false",
        "unsafe = false",
        "unsafe = true\nunsafe = true",
        "unsafe = 1",
        "unsafe = (a: true)",
        "a = 1\nunsafe = true\nunsafe = false\nb = 2",
        "unsafe = 1\nunsafe = true",
        "version = 1",
        "version = \"${a}\"",
        "version = \"1.0.0\"\nversion = \"1.0.0\"",
        "version = \"\"",
        "version = \"1.2\"",
        "version = \"1.2.3\"",
        "version = \"1.2.3.4\"",
        "version = \"01.2.3\"",
        "version = \"0.10.0\"",
        "version = \"1.2.3-a\"",
        "version = \"1.2.3+b\"",
        "version = \"1.2.4294967295\"",
        "version = \"1.2.4294967296\"",
        "version = \"1.2.18446744073709551616\"",
        "executable = \"game\"",
        "executable = \"my-game\"",
        "executable = 1",
        "executable = \"a\"\nexecutable = \"b\"",
        "dependencies = ()",
        "dependencies = \"std\"",
        "dependencies = (1, 2)",
        "dependencies = (a: 1)",
        "dependencies = (a: (b: \"x\"))",
        "dependencies = (a: (path: \"x\", path: \"y\"))",
        "dependencies = (a: (path: 1))",
        "dependencies = (a: (path: \"x\"), a: (path: \"y\"))",
        "dependencies = (std: (path: \"../std\"), json: (path: \"\"))",
        "allow_unsafe = true",
        "allow_unsafe = [1, \"std\", \"a.b\", \"a.b\"]",
        "allow_unsafe = [\"a.b\"]",
    ];
    let named = lines.map(|lines| format!("{lines}\nname = \"mona.game\"\n"));
    let manifests: Vec<&str> = manifests
        .into_iter()
        .chain(named.iter().map(String::as_str))
        .collect();
    let paths: Vec<[String; 2]> = (0..manifests.len())
        .map(|nth| ["package", "src/main"].map(|file| format!("{nth}/{file}.hype")))
        .collect();
    let files: Vec<(&str, &[u8])> = paths
        .iter()
        .zip(&manifests)
        .flat_map(|([manifest, main], text)| {
            [
                (manifest.as_str(), text.as_bytes()),
                (
                    main.as_str(),
                    &b"unsafe fn risky() { }\nfn main() { }\n"[..],
                ),
            ]
        })
        .collect();
    let folder = SCRATCH.folder("self/manifests", &files);
    let checks: Vec<Check> = (0..manifests.len())
        .map(|nth| Check {
            folder: folder.clone(),
            package: nth.to_string(),
            dump: "hir",
            target: TARGETS[0].0,
            expects: Expects::Anything,
        })
        .collect();
    hold(&checks);
}

#[test]
#[ignore = "`cargo gate-self` runs it"]
fn only_the_compiler_that_checks_the_effect_lists_accepts_them() {
    let entry = "allow_effects = (Net: [\"mona.client\"])";
    let manifest = "name = \"mona.app\"\n";
    let package = format!("{manifest}{entry}\n");
    let group = format!("members = [\"app\"]\n{entry}\n");
    let main = b"fn main() { let allow_effects = 1_u8 }\n";
    let root = SCRATCH.folder(
        "self/effect_lists",
        &[
            ("alone/package.hype", package.as_bytes()),
            ("alone/src/main.hype", main),
            ("group/workspace.hype", group.as_bytes()),
            ("group/app/package.hype", manifest.as_bytes()),
            ("group/app/src/main.hype", main),
        ],
    );
    for (folder, file, kind) in [
        ("alone", "package", "manifest"),
        ("group", "workspace", "workspace"),
    ] {
        let refused = format!(
            "{file}.hype:2:1: error: a {kind} has no key of this name\n{entry}\n^^^^^^^^^^^^^\n"
        );
        for compiler in checkers() {
            let expected = if compiler == COMPILER.as_path() {
                printed("")
            } else {
                gave(1, "", &refused)
            };
            let run = ended(Command::new(compiler).arg("check"), &root.join(folder));
            assert_eq!(run, expected, "{compiler:?}, {folder}");
        }
    }
}

/// What a workspace's file gets wrong, and what a member of it does.
#[test]
#[ignore = "`cargo gate-self` runs it"]
fn a_workspace_is_read_as_the_bootstrap_reads_it() {
    const SHARED: &str = "members = [\"a\"]\ndependencies = (b: (path: \"b\"))\n";
    let files = [
        "",
        "members = []",
        "members = [\"a\"]",
        "members = [\"a\", \"b\"]",
        "members = \"a\"",
        "members = [1, \"a\", \"a\"]",
        "members = [\"\", \"/a\", \"a/\", \"./a\", \"../a\", \"a/../b\", \"a//b\", \"C:/a\", \"a\\\\b\"]",
        "members = [\"${a}\"]",
        "members [\"a\"]",
        "members = [\"a\"]\nmembers = []",
        "members = [\"a\"]\nname = \"mona.a\"",
        "members = [\"a\"]\nallow_unsafe = [1, \"a\", \"a.b\", \"a.b\"]",
        "members = [\"a\"]\ndependencies = (b: workspace)",
        "members = [\"a\"]\ndependencies = 1",
        "title = 1\ndependencies = (fn: (path: \"b\"), b: 1)",
        "members = [\"gone\"]",
        "members = [\"file\"]",
        "members = [\"file/a\"]",
        // The options of `b` are set for every member, whether or not it takes the entry.
        "members = [\"a\"]\ndependencies = (b: (path: \"b\", options: (loud: true, size: 9)))",
        "members = [\"a\", \"b\"]\ndependencies = (b: (path: \"b\", options: (size: 300, other: 1)))",
        "members = [\"b\"]\ndependencies = (b: (path: \"b\", options: (loud: true)), c: (path: \"b\", options: (loud: false)))",
    ]
    .map(|file| (file, "dependencies = ()"));
    let members = [
        "dependencies = (b: workspace)",
        "dependencies = (b: (path: \"../b\"))",
        "dependencies = (b: elsewhere)",
        "dependencies = (c: workspace)",
        "dependencies = (c: (path: \"../b\"), b: workspace)",
        "dependencies = (c: (path: \"../b\", options: (loud: true)))",
        "pins = ()\nallow_unsafe = []",
    ]
    .map(|member| (SHARED, member));
    let alone = [("members = []", "dependencies = (b: workspace)")];
    let wrong = [("title = 1", "dependencies = (b: workspace)")];
    let cases: Vec<(&str, &str)> = [&files[..], &members, &alone, &wrong].concat();
    let mut checks = Vec::new();
    for (nth, (workspace, member)) in cases.iter().enumerate() {
        let member = format!("{member}\nname = \"mona.a\"\n");
        let folder = SCRATCH.folder(
            &format!("self/workspaces/{nth}"),
            &[
                ("workspace.hype", workspace.as_bytes()),
                ("file", b""),
                ("a/package.hype", member.as_bytes()),
                ("a/src/main.hype", b"fn main() { 1 }\n"),
                (
                    "b/package.hype",
                    b"name = \"mona.b\"\nunsafe = true\noptions = (loud: false, size: 8_u8)\n",
                ),
                (
                    "b/src/lib.hype",
                    b"use options\n\nexport fn f() { 2 }\nfn g() -> u8 { options.size }\n",
                ),
            ],
        );
        for package in [".", "a", "b"] {
            checks.push(Check {
                folder: folder.clone(),
                package: String::from(package),
                dump: "hir",
                target: TARGETS[0].0,
                expects: Expects::Anything,
            });
        }
    }
    hold(&checks);

    // Set though no member takes the entry, and the same of one alone as among all.
    let root = SCRATCH.folder(
        "self/workspace_options",
        &[
            (
                "workspace.hype",
                b"members = [\"b\"]\ndependencies = (b: (path: \"b\", options: (size: 9)))\n",
            ),
            (
                "b/package.hype",
                b"name = \"mona.b\"\noptions = (size: 8_u8)\n",
            ),
            (
                "b/src/lib.hype",
                b"use options\n\nfn g() -> u8 { options.size }\n",
            ),
        ],
    );
    for package in [".", "b"] {
        for compiler in checkers() {
            let mut check = Command::new(compiler);
            let dump = ended(check.args(["check", "--dump", "hir", package]), &root).stdout;
            assert!(
                dump.contains("options.size() -> u8\n  Literal 9: u8\n"),
                "{compiler:?} {dump}"
            );
        }
    }
}

#[test]
#[ignore = "`cargo gate-self` runs it"]
fn a_command_in_a_workspace_does_what_the_bootstrap_does() {
    let root = workspace("self/commands");
    leave_out(&root.with_file_name("library"));
    let programs = || {
        ["app", "tool"].map(|name| {
            let folder = root.join("build").join(*HOST);
            let program = folder.join(executable_name(name, *HOST));
            fs::remove_file(program).is_ok()
        })
    };
    let same = |folder: &Path, args: &[&str]| {
        let expected = (bootstrap(folder, args), programs());
        let given = (hype(folder, args), programs());
        assert_eq!(given, expected, "{args:?}");
        expected
            .1
            .into_iter()
            .filter(|&is_written| is_written)
            .count()
    };
    let above = root.parent().unwrap();
    assert_eq!(same(&root, &["build"]), 2);
    assert_eq!(same(above, &["build", "./workspace"]), 2);
    // Every `/` after the dot is one with it: none leads to the root.
    assert_eq!(same(above, &["build", ".//workspace"]), 2);
    assert_eq!(same(&root, &["build", ".///.//app"]), 1);
    assert_eq!(same(&root, &["build", "app"]), 1);
    assert_eq!(same(&root.join("app"), &["build"]), 1);
    for args in [
        &["build", "--output", "program"][..],
        &["build", "libs/lib"],
        &["build", "workspace.hype"],
        &["check"],
        &["check", "alone"],
        &["check", "--dump", "mir", "app"],
    ] {
        assert_eq!(same(&root, args), 0, "{args:?}");
    }

    let with_std = std_and_a_program("self/std_and_a_program");
    assert_eq!(hype(&with_std, &["build"]), gave(0, "", ""));

    let write = |file: &str, text: &str| fs::write(root.join(file), text).unwrap();
    // Two packages of one name are no program, in which each function has a name of its own.
    let manifest = fs::read_to_string(root.join("libs/lib/package.hype")).unwrap();
    write(
        "libs/lib/package.hype",
        &manifest.replace("mona.lib", "mona.app"),
    );
    for args in [&["check"][..], &["build", "app"]] {
        assert_eq!(same(&root, args), 0, "{args:?}");
    }
    assert_eq!(hype(&root, &["build", "app"]).end, End::Status(1));
    write("libs/lib/package.hype", &manifest);
    // Two members of one executable's name.
    let manifest = fs::read_to_string(root.join("tool/package.hype")).unwrap();
    write(
        "tool/package.hype",
        &format!("{manifest}executable = \"app\"\n"),
    );
    assert_eq!(same(&root, &["build"]), 0);
    assert_eq!(same(&root.join("tool"), &["build"]), 0);
    write("tool/package.hype", &manifest);
    write("app/src/main.hype", "fn main() { 1 }\n");
    write(
        "libs/lib/src/number.hype",
        "export fn one() -> u8 { true }\n",
    );
    for args in [&["check"][..], &["build"], &["check", "app"]] {
        same(&root, args);
    }
    same(&root, &["check", ".//app"]);
    let error = hype(&root, &["check", ".//app"]).stderr;
    assert!(error.starts_with("app/src/main.hype:1:"), "{error}");
    write("workspace.hype", "members = [\"libs/lib\"]\n");
    same(&root, &["build"]);
    write("workspace.hype", "members = [1, 2]\ntitle = 1\n= 3\n");
    for args in [&["check"][..], &["build"], &["check", "app"]] {
        same(&root, args);
    }
    write("workspace.hype", "members = [\"libs/lib\"]\n");
    write("libs/workspace.hype", "members = [\"lib\"]\n");
    same(&root, &["check"]);
    same(&root.join("libs"), &["check"]);
}

/// A long function takes memory by its length, not by its square: 4,000 formatted writes are checked
/// in 92 MB, of which the library takes 44, and 4,000 more take 48 more. Only Linux holds a process to such a limit.
#[test]
#[ignore = "`cargo gate-self` runs it"]
fn the_check_of_a_long_function_takes_memory_by_its_length() {
    if !HOST.ends_with("-linux") {
        return;
    }
    library_beside("self/long");
    for (write_count, limit_mb) in [(4000, 92), (8000, 140)] {
        let mut text = String::from("use core.fmt.Writer\n\nfn write(out: &mut Writer) {\n");
        for nth in 0..write_count {
            writeln!(
                text,
                "    let a{nth} = 1_i64\n    out.write(\"${{a{nth}}}\")"
            )
            .unwrap();
        }
        text.push_str("}\n\nfn main() { }\n");
        let program = Program::new("self/long", &format!("writes_{write_count}"), &text);
        for compiler in checkers() {
            let limited = format!(
                "ulimit -c 0 && ulimit -d {} && exec \"$@\"",
                limit_mb * 1024
            );
            let mut command = Command::new("sh");
            command
                .args(["-c", &limited, "sh"])
                .arg(compiler)
                .args(["check", "."]);
            assert_eq!(ended(&mut command, &program.folder()), printed(""));
        }
    }
}

/// A function of 1.2 MB of code for aarch64 is built, though a conditional branch across it reaches 1 MiB: a thousand
/// lines copy a row of 128 bytes 16 times each. The test it begins with goes past them all, and each check of an index to
/// the panics after them.
#[test]
#[ignore = "`cargo gate-self` runs it"]
fn a_function_is_longer_than_a_conditional_branch_reaches() {
    let mut text = String::from(
        "//- package\nname = \"corpus.far\"\nallow_unsafe = [\"hype.std\"]\ndependencies = (std: (path: \"../library/std\"))\n\
         //- main\nuse core.panic.assert\n\ncomptime Rows = Array[Array[u64, 16], 16]\n\n\
         @cold\nfn long(rows: &mut Rows, is_on: bool, at: usize) -> u64 {\n    if is_on {\n",
    );
    for nth in 0..1_000 {
        writeln!(
            text,
            "        let r{nth} = rows[at + {}]\n        *rows = [{}]",
            nth % 7,
            vec![format!("r{nth}"); 16].join(", ")
        )
        .unwrap();
    }
    text.push_str(
        "    }\n    rows[3][2]\n}\n\nfn main() {\n    \
         let row = [5_u64, 5, 5, 5, 5, 5, 5, 5, 5, 5, 5, 5, 5, 5, 5, 5]\n    \
         mut other = row\n    other[2] = 9\n    \
         mut rows = [other, row, row, row, row, row, row, row, row, row, row, row, row, row, row, row]\n    \
         assert(long(&mut rows, false, 0) == 5)\n    assert(long(&mut rows, true, 0) == 9)\n}\n",
    );
    library_beside("self/far");
    let program = Program::of_case("self/far", "far", &text);
    for (target, _) in TARGETS {
        let args = ["build", "--target", target, &program.name];
        assert_eq!(transcript(hype(&program.above, &args)), "--- status 0\n");
    }
    assert_eq!(ended(&mut program.native(), &program.above), printed(""));
}

/// A body that awaits 2,000 calls is built in 120 MB, with 150 bytes a call for a debugger, and goes on after each where it left off: every
/// third gives its value at once, so a place is come to from the call before it too. On one processor,
/// as each more has a thread and memory of its own. Only Linux holds a process to that.
#[test]
#[ignore = "`cargo gate-self` runs it"]
fn the_build_of_a_long_async_body_takes_memory_by_its_length() {
    const LIMIT_MB: usize = 120;

    if !HOST.ends_with("-linux") {
        return;
    }
    library_beside("self/waits");
    let mut text = String::from(
        "//- package\nname = \"corpus.long\"\nunsafe = true\nallow_unsafe = [\"hype.std\"]\n\
         dependencies = (std: (path: \"../library/std\"))\n//- main\nuse core.panic.assert\n\n\
         @intrinsic\nunsafe fn start_run(job: &mut async fn())\n\n\
         @intrinsic\nunsafe fn resume(job: &mut async fn(), task: *mut u8) -> bool\n\n\
         @intrinsic\nasync unsafe fn end_turn()\n\n\
         async fn given(n: u32) -> u32 {\n    \
         if n % 3 != 0 {\n        unsafe { end_turn().await() }\n    }\n    n\n}\n\n\
         async fn long(sum: &mut u32) {\n",
    );
    let mut sum = 0_u32;
    for nth in 0..2_000_u32 {
        sum = sum.wrapping_mul(31).wrapping_add(nth);
        writeln!(
            text,
            "    let n{nth} = given({nth}).await()\n    *sum = sum.wrapping_mul(31).wrapping_add(n{nth})"
        )
        .unwrap();
    }
    write!(
        text,
        "}}\n\n\
         fn turns(job: &mut async fn()) -> u32 {{\n    \
         unsafe {{ start_run(job) }}\n    \
         mut task = 0_u8\n    mut count = 1_u32\n    \
         while !unsafe {{ resume(job, &mut task) }} {{\n        count += 1\n    }}\n    \
         count\n}}\n\n\
         fn main() {{\n    mut sum = 0_u32\n    \
         assert(turns(async || long(&mut sum).await()) == 1334)\n    \
         assert(sum == {sum})\n}}\n"
    )
    .unwrap();
    let program = Program::of_case("self/waits", "long", &text);
    let limited = format!(
        "ulimit -c 0 && ulimit -d {} && exec taskset -c 0 \"$@\"",
        LIMIT_MB * 1024
    );
    let mut build = Command::new("sh");
    build
        .args(["-c", &limited, "sh"])
        .arg(&*COMPILER)
        .args(["build", "."]);
    assert_eq!(ended(&mut build, &program.folder()), printed(""));
    let debug = fs::metadata(program.executable(*HOST).with_extension("debug")).unwrap();
    assert!(debug.len() < 2_000 * 150, "{}", debug.len());
    assert_eq!(ended(&mut program.native(), &program.folder()), printed(""));
}

/// The nesting bound is on syntax. The next type in the chain can be declared before or after
/// this one. Each wrapper holds one value, so a chain has the size of its one leaf.
#[test]
#[ignore = "`cargo gate-self` runs it"]
fn a_chain_of_named_types_may_be_longer_than_the_syntax_nests() {
    const LAST: usize = 256;

    let mut text =
        String::from("use core.box.Box\nuse core.mem.size_of\nstruct After0 { value: u64 }\n");
    for index in 0..LAST {
        let next = index + 1;
        writeln!(
            text,
            "struct Before{index} {{ next: Held[Array[(item: Before{next}), 1]] }}"
        )
        .unwrap();
        writeln!(text, "struct After{next} {{ next: After{index} }}").unwrap();
    }
    writeln!(text, "struct Before{LAST} {{ value: u8 }}").unwrap();
    writeln!(text, "comptime WIDE = size_of[After{LAST}]()").unwrap();
    text.push_str(
        "struct Held[T] { contents: T }\n\
         comptime NARROW = size_of[Before0]()\n\
         fn wide(a: Array[u8, WIDE]) -> Array[u8, 8] { a }\n\
         fn narrow(a: Array[u8, NARROW]) -> Array[u8, 1] { a }\n\
         struct Point { x: i32 }\n\
         impl Point { fn y(self: &Self) -> i32 { self.x } }\n",
    );
    // A type nests 512 deep at most, the `Point` in its boxes among it.
    let boxes = |count: usize, held: &str| "Box[".repeat(count) + held + &"]".repeat(count);
    writeln!(text, "comptime Inner = {}", boxes(200, "Point")).unwrap();
    writeln!(text, "comptime Middle = {}", boxes(200, "Inner")).unwrap();
    writeln!(text, "comptime Outer = {}", boxes(111, "Middle")).unwrap();
    text.push_str("fn of_boxes(at: &Outer) -> i32 { at.x + at.y() }\n");
    let program = Program::of_case("self/records", "chain", &text);
    for compiler in checkers() {
        let mut check = Command::new(compiler);
        assert_eq!(
            ended(check.args(["check", "."]), &program.folder()),
            printed("")
        );
    }
}

/// A `match` may have any number of arms: 22,500 are taken, and of 2,050 the 50 that no value reaches
/// are each told of. The steps are bounded for each arm, which has two or three.
#[test]
#[ignore = "`cargo gate-self` runs it"]
fn a_match_of_any_length_is_checked_whole() {
    library_beside("self/match");
    let mut text = String::from("fn texts(s: &Str) -> i32 {\n    match s {\n");
    for nth in 0..22_500 {
        writeln!(text, "        \"k{nth}\" => {nth},").unwrap();
    }
    text.push_str("        _ => 0,\n    }\n}\n\nfn main() { }\n");
    let taken = Program::new("self/match", "taken", &text);

    let mut text = String::from("fn numbers(n: i32) -> i32 {\n    match n {\n");
    let mut told = String::new();
    for nth in 0..2_050 {
        // The last 50 are those from 1,950 to 1,999 again, and the first arm is on the third line.
        let number = if nth < 2_000 { nth } else { nth - 50 };
        writeln!(text, "        {number} => 0,").unwrap();
        if nth >= 2_000 {
            write!(
                told,
                "src/main.hype:{}:9: error: no value reaches this pattern\n        {number} => 0,\n        ^^^^\n\
                 src/main.hype:{}:9: note: every value it matches is matched here\n        {number} => 0,\n        ^^^^\n",
                nth + 3,
                number + 3,
            )
            .unwrap();
        }
    }
    text.push_str("        _ => 0,\n    }\n}\n\nfn main() { }\n");
    let unreached = Program::new("self/match", "unreached", &text);

    for compiler in checkers() {
        let mut check = Command::new(compiler);
        assert_eq!(
            ended(check.args(["check", "."]), &taken.folder()),
            printed("")
        );
        let mut check = Command::new(compiler);
        assert_eq!(
            ended(check.args(["check", "."]), &unreached.folder()),
            Run {
                end: End::Status(1),
                stdout: String::new(),
                stderr: told.clone(),
            }
        );
    }
}

/// Whether an `extern fn` of the text is named where it is not called: a value the compiler in Hype
/// alone has.
fn names_extern_value(text: &str) -> bool {
    text.split("extern fn ").skip(1).any(|declared| {
        let name = declared.split('(').next().unwrap();
        text.match_indices(name).any(|(at, _)| {
            let is_whole = !text[..at].ends_with(|c: char| c.is_alphanumeric() || c == '_');
            let rest = &text[at + name.len()..];
            is_whole && !rest.starts_with(|c: char| c == '(' || c.is_alphanumeric() || c == '_')
        })
    })
}

/// Changed copies of the cases that name no library, as a program is wrong in more ways than the
/// cases are.
#[test]
#[ignore = "`cargo gate-self` runs it"]
fn a_changed_package_is_checked_as_the_bootstrap_checks_it() {
    const MUTANTS_PER_CASE: usize = 24;
    const SEED: u64 = 0x5bd1_e995_9d2c_5681;

    let mut mutator = Mutator::new(SEED);
    let mut checks = Vec::new();
    let mut batches: BTreeMap<String, Batch> = BTreeMap::new();
    let mut folders = HashSet::new();
    for (suite, dump) in [(Suite::Check, "hir"), (Suite::Mir, "mir")] {
        let group = format!("self/mutants/{}", suite.name());
        // Of those that do not parse, and of those that do.
        let mut counts = [0; 2];
        let paths = suite.corpus().of(OF_BOTH).cases();
        let written: Vec<(&str, String)> = paths
            .iter()
            .map(|path| {
                let name = path.file_stem().unwrap().to_str().unwrap();
                (name, fs::read_to_string(path).unwrap())
            })
            .collect();
        let mut mutants = Vec::new();
        let mut files = Vec::new();
        for (name, text) in &written {
            let case = Fixture::parse(name, text);
            files.extend(
                case.files()
                    .iter()
                    .map(|&(name, text)| Text::of_case(name, text)),
            );
            for nth in 0..MUTANTS_PER_CASE {
                let (file, text) = case.files()[nth % case.files().len()];
                let mut text = String::from(text);
                match nth % 4 {
                    // Most of these do not parse.
                    0 => mutator.mutate(&mut text),
                    1 => mutator.edit_line(&mut text),
                    // Most of these parse, and few are right.
                    _ => mutator.replace_word(&mut text),
                }
                mutants.push((String::from(file), text));
            }
        }
        let texts = mutants.iter().map(|(file, text)| Text::of_case(file, text));
        let texts: Vec<Text<'_>> = texts.collect();
        let facts_of_mutants = facts(&texts);
        let facts_of_files = facts(&files);
        let all = texts.iter().zip(&facts_of_mutants);
        let all = all.chain(files.iter().zip(&facts_of_files));
        let unparsed: HashSet<&str> = all
            .filter(|(_, facts)| !facts.parses)
            .map(|(text, _)| text.text)
            .collect();
        let mutants = mutants.chunks(MUTANTS_PER_CASE);
        let facts_of_mutants = facts_of_mutants.chunks(MUTANTS_PER_CASE);
        for (((name, text), mutants), facts_of_mutants) in
            written.iter().zip(mutants).zip(facts_of_mutants)
        {
            let case = Fixture::parse(name, text);
            let own_name = format!("name = \"corpus.{name}\"\n");
            let is_batched = case.files().iter().all(|(name, text)| {
                let rest = text.strip_prefix(&*own_name);
                let is_plain = rest.is_some_and(|rest| ["", "unsafe = true\n"].contains(&rest));
                !name.contains('/') && (is_plain || !Fixture::is_manifest(name))
            });
            let manifest = case
                .files()
                .iter()
                .position(|(name, _)| Fixture::is_manifest(name));
            for nth in 0..MUTANTS_PER_CASE {
                let changed = nth % case.files().len();
                let ((_, text), facts) = (&mutants[nth], facts_of_mutants[nth]);
                if facts.is_left_out || names_extern_value(text) {
                    continue;
                }
                let mutant = format!("{name}_{nth}");
                let case = case.with_text(changed, text).renamed(&mutant);
                let mut files = case.files().iter();
                let parses = files.all(|(_, text)| !unparsed.contains(text));
                let expects = if parses {
                    Expects::Verdict
                } else {
                    Expects::Anything
                };
                if !is_batched || manifest == Some(changed) {
                    let folder = Program::of_fixture(&group, &mutant, &case).folder();
                    assert!(
                        folders.insert(folder.clone()),
                        "one mutation overwrites another"
                    );
                    checks.push(Check {
                        folder,
                        package: String::from("."),
                        dump,
                        target: TARGETS[0].0,
                        expects,
                    });
                    continue;
                }
                // No two packages of a workspace have one name.
                let renamed = manifest.map(|nth| {
                    case.files()[nth]
                        .1
                        .replace(&own_name, &format!("name = \"corpus.{mutant}\"\n"))
                });
                let case = match (manifest, &renamed) {
                    (Some(nth), Some(text)) => case.with_text(nth, text),
                    _ => case,
                };
                // One that does not parse keeps every other package from being checked.
                let count = &mut counts[usize::from(parses)];
                let kind = if parses { "parsed" } else { "unparsed" };
                let group = format!("{group}/{kind}_{}", *count / Batch::MEMBERS_MAX);
                *count += 1;
                let Program { above, name } = Program::of_fixture(&group, &mutant, &case);
                assert!(
                    folders.insert(above.join(&name)),
                    "one mutation overwrites another"
                );
                let batch = batches.entry(group).or_insert_with(|| Batch {
                    folder: above,
                    members: Vec::new(),
                    dump,
                    expects,
                });
                batch.members.push(name);
            }
        }
    }
    let batches: Vec<Batch> = batches.into_values().collect();
    assert!(batches.len() > 40, "{}", batches.len());
    let wrong = side_by_side(&batches, |_, batch| batch.difference()).concat();
    assert!(wrong.is_empty(), "{wrong}");
    hold(&checks);
}

/// A name that every system holds, and no terminal shows as it is: U+202E turns the text after it around.
#[test]
#[ignore = "`cargo gate-self` runs it"]
fn the_name_of_a_file_is_told_by_what_it_holds() {
    let folder = SCRATCH.folder(
        "hidden_names",
        &[
            ("a\u{202e}b/package.hype", b"name = \"a.b\"\n"),
            ("a\u{202e}b/src/main.hype", b"fn main() { x }"),
        ],
    );
    let undeclared = "a\\u{202E}b/src/main.hype:1:13: error: `x` is not declared\n\
                      fn main() { x }\n            ^\n";
    let missing = "a\\u{202E}c: error: no such file or folder\n";
    for run in [hype, bootstrap] {
        assert_eq!(
            run(&folder, &["check", "a\u{202e}b"]),
            gave(1, "", undeclared)
        );
        assert_eq!(run(&folder, &["check", "a\u{202e}c"]), gave(1, "", missing));
    }
    fs::write(folder.join("a\u{202e}b/src/main.hype"), "fn  mai() { }\n").unwrap();
    let name = "a\\u{202E}b/src/main.hype";
    assert_eq!(
        hype(&folder, &["fmt", "a\u{202e}b"]),
        gave(0, &format!("{name}\n"), "")
    );
    for run in [hype, bootstrap] {
        assert_eq!(
            run(&folder, &["build", "a\u{202e}b"]),
            gave(1, "", &format!("{name}: error: no `fn main`\n"))
        );
    }
}
