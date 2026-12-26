//! What both compilers are asked alike: a case as a package, a check of one or of many as a workspace, a build,
//! and the first difference between two runs.

use std::collections::HashSet;
use std::fs;
use std::path::PathBuf;
use std::process::Command;

use harness::{Corpus, Suite, side_by_side};

use crate::beside::{leave_out, library_beside};
use crate::bootstrap::bootstrap;
use crate::compiler::hype;
use crate::host::TARGETS;
use crate::program::Program;
use crate::run::{End, Run, ended, transcript, whole_transcript};
use crate::texts::OF_BOTH;

/// A run of `check` shared by the compilers.
#[derive(Debug)]
pub(crate) struct Check {
    pub(crate) folder: PathBuf,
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
    pub(crate) fn difference(&self) -> String {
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
pub(crate) struct Batch {
    pub(crate) folder: PathBuf,
    pub(crate) members: Vec<String>,
    pub(crate) dump: &'static str,
    pub(crate) expects: Expects,
}

impl Batch {
    pub(crate) const MEMBERS_MAX: usize = 64;

    /// What differs from the bootstrap. An error in one member leaves out the dump of
    /// all, so those with none are checked again without the others. One that has an error then had it hidden,
    /// as what is told once a program is, and each is checked alone.
    pub(crate) fn difference(&self) -> String {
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
pub(crate) fn cases_of_both(suite: Suite) -> Vec<Case> {
    let cases = cases("self", &suite.corpus().of(OF_BOTH));
    leave_out(&cases[0].above().join("library"));
    cases
}
