use std::collections::BTreeSet;
use std::env;
use std::fmt::Write as _;
use std::fs;
use std::io::{self, Write as _};
use std::iter;
use std::path::{Path, PathBuf};
use std::thread;

use crate::mismatch::{Mismatch, MismatchKind};
use crate::repository::ROOT_MARK;
use crate::settled::{Question, Settled, SettledCases, left_out};
use crate::side_by_side::side_by_side;

/// A folder of cases: every file with the case extension, and beside each a file for each thing
/// it gives. What that is the name of a case says, so one that gives anything else is wrong, and no
/// file is written for it.
#[derive(Debug)]
pub struct Corpus {
    pub folder: PathBuf,
    /// The extension of a case, as `hype`.
    pub case_extension: &'static str,
    pub expected: Expected,
    /// What a case gives whose name starts with `err_`, where such a name says so.
    pub expected_of_errors: Option<Expected>,
}

/// The extensions of what a case gives.
#[derive(Debug, Clone, Copy)]
pub struct Expected {
    /// Of what it gives always.
    pub extension: &'static str,
    /// Of what it may give besides.
    pub besides: &'static [&'static str],
}

impl Expected {
    /// The first of `outcomes` that tells that a case gives something else.
    fn wrong_among(self, outcomes: &[Outcome]) -> Option<&Outcome> {
        let is_there = outcomes.iter().any(|it| it.extension == self.extension);
        outcomes
            .iter()
            .find(|it| !is_there || !self.has(it.extension))
    }

    fn has(self, extension: &str) -> bool {
        self.extensions().any(|it| it == extension)
    }

    fn extensions(self) -> impl Iterator<Item = &'static str> {
        iter::once(self.extension).chain(self.besides.iter().copied())
    }
}

/// One thing a case gives: the text its expectation file must hold, and that file's extension.
#[derive(Debug)]
pub struct Outcome {
    pub extension: &'static str,
    pub text: String,
}

/// What a check of a corpus finds.
#[derive(Debug)]
pub struct Checked {
    /// In the order of the file names, the stale expectations last.
    pub mismatches: Vec<Mismatch>,
    /// How many cases were not run.
    pub settled_count: usize,
    pub case_count: usize,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Mode {
    /// Report each expectation that is not what its case gives.
    Compare,
    /// Write what each case gives, delete the expectations none does, and tell of each. Nothing is written where a case gives
    /// what is no expectation.
    Bless,
}

impl Mode {
    /// `Bless` where `HYPE_BLESS=1` is set.
    pub fn from_env() -> Self {
        if env::var_os("HYPE_BLESS").is_some_and(|value| value == "1") {
            Self::Bless
        } else {
            Self::Compare
        }
    }
}

impl Corpus {
    /// Runs every case and panics with the list of every mismatch, or writes them: what a test calls, with
    /// [`Mode::from_env`]. It tells how many cases were settled. `run_case` takes a case's file name and its text.
    pub fn check(
        &self,
        mode: Mode,
        settled: SettledCases<'_>,
        run_case: impl Fn(&str, &str) -> Vec<Outcome> + Sync,
    ) {
        let Checked {
            mismatches,
            settled_count,
            case_count,
        } = self.checked(settled, run_case);
        let folder = self.folder.file_name().unwrap().to_str().unwrap();
        let what = format!("{}, the cases of {folder}", test_name());
        if let Some(told) = left_out(&what, settled_count, case_count) {
            tell(&told);
        }
        if mode == Mode::Compare {
            assert!(
                mismatches.is_empty(),
                "{} of the corpus differ; HYPE_BLESS=1 writes what a case may give, by the bootstrap where both compilers are held to it:\n{}",
                mismatches.len(),
                list(&mismatches, Mismatch::to_string)
            );
            return;
        }
        if let Some(told) = self.bless(&mismatches) {
            tell(&told);
        }
    }

    /// Writes what the cases give, and tells of each file that is changed: `None` where none is. It panics, and has written
    /// nothing, where one gives what is no expectation.
    pub fn bless(&self, mismatches: &[Mismatch]) -> Option<String> {
        let refused = mismatches.iter().filter(|it| !it.can_be_written());
        let refused: Vec<&Mismatch> = refused.collect();
        assert!(
            refused.is_empty(),
            "nothing is written, as {} of the corpus give what is no expectation:\n{}",
            refused.len(),
            list(refused.iter().copied(), Mismatch::to_string)
        );
        for mismatch in mismatches {
            mismatch.write();
        }
        (!mismatches.is_empty()).then(|| {
            format!(
                "\nHYPE_BLESS=1 changed {} in {}:\n{}",
                mismatches.len(),
                self.folder.display(),
                list(mismatches, Mismatch::written)
            )
        })
    }

    /// Runs every case. It writes nothing. A corpus with no case is a wrong path, and panics, as does a file that cannot be read. A case that is `settled`
    /// is not run, and one that is right is settled from here on.
    pub fn checked(
        &self,
        settled: SettledCases<'_>,
        run_case: impl Fn(&str, &str) -> Vec<Outcome> + Sync,
    ) -> Checked {
        let SettledCases { settled, asked } = settled;
        let folder = self.folder.file_name().unwrap();
        settled.begin(Settled::question(&[&asked, folder.as_encoded_bytes()]));
        let cases = self.cases();
        let all = self.files(|_| true);
        let given = side_by_side(&cases, |_, case| {
            let name = case.file_name().unwrap().to_str().unwrap();
            let text = read(case);
            let question = self.question(&asked, case, &text, &all);
            if question.is_some_and(|question| settled.has(&question)) {
                return None;
            }
            let outcomes = run_case(name, &text);
            assert!(!outcomes.is_empty(), "{name}: gives nothing");
            Some((self.expected_of(name), outcomes, question))
        });
        let extensions = iter::once(self.expected)
            .chain(self.expected_of_errors)
            .flat_map(Expected::extensions);
        let extensions: Vec<&str> = extensions.collect();
        let mut stale = self.files(|extension| extensions.contains(&extension));

        let mut settled_count = 0;
        let mut mismatches = Vec::new();
        for (case, given) in cases.iter().zip(given) {
            let Some((expected, outcomes, question)) = given else {
                settled_count += 1;
                // What lies beside it is what it gives.
                for extension in &extensions {
                    stale.remove(&case.with_extension(extension));
                }
                continue;
            };
            let count_before = mismatches.len();
            if let Some(wrong) = expected.wrong_among(&outcomes) {
                // What lies beside it is no news.
                for extension in &extensions {
                    stale.remove(&case.with_extension(extension));
                }
                mismatches.push(Mismatch {
                    path: case.clone(),
                    kind: MismatchKind::OfAnotherKind {
                        expected: expected.extension,
                        given: wrong.extension,
                        line: wrong.text.lines().next().unwrap_or_default().to_owned(),
                    },
                });
                continue;
            }
            for Outcome { extension, text } in outcomes {
                let path = case.with_extension(extension);
                let kind = if stale.remove(&path) {
                    let expected = read(&path);
                    if expected == text {
                        continue;
                    }
                    MismatchKind::Differs {
                        expected,
                        given: text,
                    }
                } else {
                    MismatchKind::Missing { given: text }
                };
                mismatches.push(Mismatch { path, kind });
            }
            let lies_beside = |extension: &&str| stale.contains(&case.with_extension(extension));
            if let Some(question) = question
                && mismatches.len() == count_before
                && !extensions.iter().any(lies_beside)
            {
                settled.add(&question);
            }
        }
        mismatches.extend(stale.into_iter().map(|path| Mismatch {
            path,
            kind: MismatchKind::Stale,
        }));
        Checked {
            mismatches,
            settled_count,
            case_count: cases.len(),
        }
    }

    /// What a case is asked where `asked` is of each: its text and every file of its name, which are among `all`. `None` of one
    /// that reads files of the repository besides.
    fn question(
        &self,
        asked: &Question,
        case: &Path,
        text: &str,
        all: &BTreeSet<PathBuf>,
    ) -> Option<Question> {
        if text.contains(ROOT_MARK) {
            return None;
        }
        // Not by the stem, as the extension of an expectation may have a dot in it, `x86_64-linux.ir`.
        let of_case = [case.file_stem().unwrap().as_encoded_bytes(), b"."].concat();
        let beside = all
            .iter()
            .map(|path| (path.file_name().unwrap(), path))
            .filter(|(name, _)| name.as_encoded_bytes().starts_with(&of_case));
        let beside = beside.map(|(name, path)| (name, fs::read(path).unwrap()));
        let beside: Vec<_> = beside.collect();
        let folder = self.folder.file_name().unwrap();
        let mut parts = vec![&asked[..], folder.as_encoded_bytes()];
        for (name, bytes) in &beside {
            parts.extend([name.as_encoded_bytes(), bytes]);
        }
        Some(Settled::question(&parts))
    }

    /// What the case of the file name `name` gives.
    fn expected_of(&self, name: &str) -> Expected {
        match self.expected_of_errors {
            Some(expected) if name.starts_with("err_") => expected,
            _ => self.expected,
        }
    }

    /// All case paths in file name order. An empty folder usually means a wrong path.
    pub fn cases(&self) -> Vec<PathBuf> {
        let paths = self.files(|extension| extension == self.case_extension);
        assert!(
            !paths.is_empty(),
            "{}: no .{} case",
            self.folder.display(),
            self.case_extension
        );
        paths.into_iter().collect()
    }

    /// The folder's files whose extension `is_wanted` takes, sorted: the order of a folder's
    /// entries is the system's, and a test's must not be.
    fn files(&self, is_wanted: impl Fn(&str) -> bool) -> BTreeSet<PathBuf> {
        fs::read_dir(&self.folder)
            .unwrap_or_else(|error| panic!("{}: {error}", self.folder.display()))
            .map(|entry| entry.unwrap().path())
            .filter(|path| {
                let extension = path.extension().and_then(|extension| extension.to_str());
                extension.is_some_and(&is_wanted)
            })
            .collect()
    }
}

/// The name of the test that runs on this thread, as the test runner has it.
pub fn test_name() -> String {
    String::from(thread::current().name().unwrap_or("a test"))
}

/// Prints `text` past what the test runner captures, as it shows nothing of a test that passes: what a run with
/// `HYPE_BLESS=1` changed.
pub fn tell(text: &str) {
    io::stderr().write_all(text.as_bytes()).unwrap();
}

fn read(path: &Path) -> String {
    fs::read_to_string(path).unwrap_or_else(|error| panic!("{}: {error}", path.display()))
}

fn list<'a>(
    mismatches: impl IntoIterator<Item = &'a Mismatch>,
    show: impl Fn(&Mismatch) -> String,
) -> String {
    let mut list = String::new();
    for mismatch in mismatches {
        writeln!(list, "  {}", show(mismatch)).unwrap();
    }
    list
}
