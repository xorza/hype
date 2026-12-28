//! What both compilers are asked alike: a case as a package, a check of one or of many as a workspace, a build,
//! and the first difference between two runs.

use std::collections::HashSet;
use std::fs;
use std::path::PathBuf;
use std::process::Command;

use harness::{Corpus, Fixture, side_by_side};

use crate::SCRATCH;
use crate::asked::{Compiler, NOWHERE};
use crate::compiler::hype;
use crate::host::TARGETS;
use crate::program::Program;
use crate::run::{End, Run, ended, fed, transcript, whole_transcript};

/// Where a check has the files that it is run on.
#[derive(Debug)]
pub(crate) enum Files {
    /// In a folder.
    On(PathBuf),
    /// On the standard input, as `--stdin` takes them.
    Given(Given),
}

/// The files of a package or a workspace, as one text.
#[derive(Debug)]
pub(crate) struct Given {
    pub(crate) name: String,
    pub(crate) text: String,
}

impl Files {
    /// Where one who looks at a difference finds them.
    fn place(&self, package: &str) -> PathBuf {
        match self {
            Self::On(folder) => folder.join(package),
            Self::Given(given) => given.place(),
        }
    }
}

impl Given {
    /// Writes the text for one who looks at what is wrong with it, and gives where.
    pub(crate) fn place(&self) -> PathBuf {
        let files = [("given", self.text.as_bytes())];
        let folder = SCRATCH.folder(&format!("differs/{}", self.name), &files);
        folder.join("given")
    }
}

/// A run of `check` shared by the compilers.
#[derive(Debug)]
pub(crate) struct Check {
    pub(crate) files: Files,
    pub(crate) package: String,
    pub(crate) dump: &'static str,
    pub(crate) target: &'static str,
    pub(crate) expects: Expects,
}

/// What is known of a check before it runs.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Expects {
    /// Nothing is wrong. An error leaves the dump out, and two runs without one are the same.
    Dump,
    /// Each file is read, and what is wrong is told of the code: a file that is not there leaves both
    /// compilers with nothing to differ in.
    Read,
    /// A path of it may lead nowhere, and a manifest may be none.
    Anything,
}

/// What a check gives by the compiler in Hype, and by the bootstrap.
#[derive(Debug)]
struct Runs {
    given: Run,
    expected: Run,
}

impl Check {
    /// The first difference from the bootstrap, or nothing.
    pub(crate) fn difference(&self) -> String {
        let runs = self.runs();
        let is_expected = match self.expects {
            Expects::Dump => runs.expected.end == End::Status(0),
            Expects::Read => !runs.expected.is_unread(),
            Expects::Anything => true,
        };
        if !is_expected {
            let place = self.files.place(&self.package);
            return format!("{}: {}", place.display(), runs.expected.stderr);
        }
        self.difference_of(runs)
    }

    fn runs(&self) -> Runs {
        let Self {
            files,
            package,
            dump,
            target,
            expects: _,
        } = self;
        let mut args = vec!["check", "--dump", dump, "--target", target, package];
        let (folder, input) = match files {
            Files::On(folder) => (folder, &[][..]),
            Files::Given(given) => {
                args.push("--stdin");
                (&*NOWHERE, given.text.as_bytes())
            }
        };
        let run = |asked: Compiler| fed(asked.command().args(&args), folder, input);
        Runs {
            given: run(Compiler::InHype),
            expected: run(Compiler::InC),
        }
    }

    fn difference_of(&self, runs: Runs) -> String {
        if runs.given == runs.expected {
            return String::new();
        }
        let first = first_difference(runs.given, runs.expected);
        let place = self.files.place(&self.package);
        format!(
            "{} for {}, {}:\n{first}",
            place.display(),
            self.target,
            self.dump
        )
    }
}

/// Changed cases, each a package given in the folder of its name, which the compilers check as one
/// workspace: `core` is read once for all of them, which is most of what one alone costs.
#[derive(Debug)]
pub(crate) struct Batch {
    pub(crate) name: String,
    pub(crate) members: Vec<Given>,
    pub(crate) dump: &'static str,
}

impl Batch {
    pub(crate) const MEMBERS_MAX: usize = 64;

    /// What differs from the bootstrap. An error in one member leaves out the dump of
    /// all, so those with none are checked again without the others. One that has an error then had it hidden,
    /// as what is told once a program is, and each is checked alone.
    pub(crate) fn difference(&self) -> String {
        let members: Vec<&Given> = self.members.iter().collect();
        let (all, runs) = self.together(&members);
        // The manifests are the test's own.
        for file in ["/package.hon:", "workspace.hon:"] {
            let errors = &runs.expected.stderr;
            assert!(!errors.contains(file), "{errors}");
        }
        let refused = self.refused(&runs.expected);
        if runs.given != runs.expected {
            return self.apart(&members, all.difference_of(runs));
        }
        let mut right = members;
        right.retain(|member| !refused.contains(&&*member.name));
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
        let members = self.members.iter().map(|member| &*member.name);
        members.filter(|member| wrong.contains(member)).collect()
    }

    fn together(&self, members: &[&Given]) -> (Check, Runs) {
        let names = members.iter().map(|member| &*member.name);
        let names: Vec<String> = names.map(|name| format!("{name}: \"{name}\"")).collect();
        let names = names.join(", ");
        let mark = Fixture::MARK;
        let mut text = format!("{mark}workspace.hon\nWorkspace(members: ({names}))\n");
        text.extend(members.iter().map(|member| &*member.text));
        let check = self.check(".", &self.name, text);
        let runs = check.runs();
        (check, runs)
    }

    /// What is different in each of `members` alone, or where nothing is, `together`.
    fn apart(&self, members: &[&Given], together: String) -> String {
        let alone = members.iter().map(|Given { name, text }| {
            let place = format!("{}/{name}", self.name);
            self.check(name, &place, text.clone()).difference()
        });
        let alone: String = alone.collect();
        if alone.is_empty() { together } else { alone }
    }

    fn check(&self, package: &str, name: &str, text: String) -> Check {
        let name = String::from(name);
        Check {
            files: Files::Given(Given { name, text }),
            package: String::from(package),
            dump: self.dump,
            target: TARGETS[0].0,
            expects: Expects::Anything,
        }
    }
}

/// A build of a package by the compiler in Hype, and what that and the program give.
#[derive(Debug)]
pub(crate) struct Build {
    /// Where it is run from, and the package's path from there.
    pub(crate) above: PathBuf,
    pub(crate) package: String,
    pub(crate) target: &'static str,
    /// Never where `build` puts it itself: that is the compiler these run.
    pub(crate) output: PathBuf,
    pub(crate) built: String,
    /// What the executable gives, where it runs on this machine.
    pub(crate) ran: Option<String>,
}

impl Build {
    /// What is different from what is expected, or nothing. The compiler holds each register it
    /// reads to what was put there.
    pub(crate) fn difference(&self) -> String {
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
    let (run, expected) = (whole_transcript(run), whole_transcript(expected));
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

pub(crate) fn hold(checks: &[Check]) {
    assert!(!checks.is_empty());
    let wrong = side_by_side(checks, |_, check| check.difference()).concat();
    assert!(wrong.is_empty(), "{wrong}");
}

/// A case of a suite, written as a package.
#[derive(Debug)]
pub(crate) struct Case {
    pub(crate) folder: PathBuf,
    /// Whether its manifest names the standard library.
    pub(crate) has_library: bool,
}

impl Case {
    pub(crate) fn above(&self) -> PathBuf {
        self.folder.parent().unwrap().to_path_buf()
    }

    pub(crate) fn name(&self) -> String {
        String::from(self.folder.file_name().unwrap().to_str().unwrap())
    }
}

/// The cases of a corpus, each a package in a folder of its name, in the folder of the corpus in
/// `group`.
pub(crate) fn cases(group: &str, corpus: &Corpus) -> Vec<Case> {
    let suite = corpus.folder.file_name().unwrap().to_str().unwrap();
    let group = format!("{group}/{suite}");
    let cases = corpus.cases();
    let written = cases.iter().map(|path| {
        let text = fs::read_to_string(path).unwrap();
        let file = path.file_name().unwrap().to_str().unwrap();
        let folder = Program::of_case(&group, file, &text).folder();
        let manifest = fs::read_to_string(folder.join("package.hon")).unwrap();
        Case {
            has_library: manifest.contains("library/std"),
            folder,
        }
    });
    written.collect()
}
