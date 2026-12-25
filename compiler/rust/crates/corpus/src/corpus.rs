use std::collections::BTreeSet;
use std::env;
use std::fmt::Write;
use std::fs;
use std::path::{Path, PathBuf};

use crate::fixture::Fixture;
use crate::mismatch::{Mismatch, MismatchKind};
use crate::side_by_side::side_by_side;

/// A folder of cases: every file with the case extension, and beside each a file for each thing
/// it gives, with one of the expectation extensions.
#[derive(Debug)]
pub struct Corpus {
    pub folder: PathBuf,
    /// The extension of a case, as `hype`.
    pub case_extension: &'static str,
    /// Every extension an expectation may have, so one that no case gives is found.
    pub expectation_extensions: &'static [&'static str],
    /// Which of the folder's cases are of it.
    pub half: Half,
}

/// The cases of a folder that a corpus has. A file is told by its text: whether the compiler in Rust
/// leaves it out, or is a manifest with a key that it does not read.
#[derive(Debug, Clone, Copy)]
pub enum Half {
    /// Every one.
    Whole,
    /// Those with no such file, which each compiler is held to.
    OfBoth(fn(&str) -> bool),
    /// Those with one, which the compiler in Hype alone is held to.
    OfHype(fn(&str) -> bool),
}

impl Half {
    /// Whether the case of the text `text` is in it.
    fn has(self, text: &str) -> bool {
        let any = |is_left_out: fn(&str) -> bool| {
            let fixture = Fixture::parse("case", text);
            let mut files = fixture.files().iter();
            files.any(|(_, file)| is_left_out(file) || lists_effects(file))
        };
        match self {
            Self::Whole => true,
            Self::OfBoth(is_left_out) => !any(is_left_out),
            Self::OfHype(is_left_out) => any(is_left_out),
        }
    }
}

/// Whether a file is a manifest with `allow_effects`, which the compiler in Hype alone reads: nothing but a
/// manifest has a name and `=` at the start of a line.
fn lists_effects(text: &str) -> bool {
    text.lines().any(|line| line.starts_with("allow_effects ="))
}

/// One thing a case gives: the text its expectation file must hold, and that file's extension.
#[derive(Debug)]
pub struct Outcome {
    pub extension: &'static str,
    pub text: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Mode {
    /// Report each expectation that is not what its case gives.
    Compare,
    /// Write what each case gives, and delete the expectations none does.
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
    /// The cases of `half` alone.
    #[must_use]
    pub fn of(self, half: Half) -> Self {
        Self { half, ..self }
    }

    /// Runs every case and panics with the list of every mismatch: what a test calls, with
    /// [`Mode::from_env`]. `run_case` takes a case's file name and its text.
    pub fn check(&self, mode: Mode, run_case: impl Fn(&str, &str) -> Vec<Outcome> + Sync) {
        let mismatches = self.run(mode, run_case);
        if mismatches.is_empty() {
            return;
        }
        let mut list = String::new();
        for mismatch in &mismatches {
            writeln!(list, "  {mismatch}").unwrap();
        }
        panic!(
            "{} of the corpus differ; HYPE_BLESS=1 rewrites them, to be read in the diff:\n{list}",
            mismatches.len()
        );
    }

    /// Runs every case and returns the mismatches in the order of the file names, the stale expectations last. A corpus with no case is a wrong path, and panics,
    /// as does a file that cannot be read or written.
    pub fn run(
        &self,
        mode: Mode,
        run_case: impl Fn(&str, &str) -> Vec<Outcome> + Sync,
    ) -> Vec<Mismatch> {
        let outcomes = side_by_side(&self.cases(), |_, case| {
            let name = case.file_name().unwrap().to_str().unwrap();
            let outcomes = run_case(name, &read(case));
            assert!(!outcomes.is_empty(), "{name}: gives nothing");
            let expectations = outcomes.into_iter().map(|Outcome { extension, text }| {
                assert!(
                    self.expectation_extensions.contains(&extension),
                    "{name}: .{extension} is not an expectation of this corpus"
                );
                (case.with_extension(extension), text)
            });
            expectations.collect::<Vec<_>>()
        });
        let mut stale = self.files(|extension| self.expectation_extensions.contains(&extension));
        // What stands beside a case of the other half is not this one's to judge.
        stale.retain(|path| {
            let case = path.with_extension(self.case_extension);
            !case.exists() || self.half.has(&read(&case))
        });

        let mut mismatches = Vec::new();
        for (path, text) in outcomes.into_iter().flatten() {
            let expected = stale.remove(&path).then(|| read(&path));
            if expected.as_deref() == Some(&text) {
                continue;
            }
            match mode {
                Mode::Bless => write(&path, &text),
                Mode::Compare => mismatches.push(match expected {
                    Some(expected) => Mismatch::differs(path, &expected, &text),
                    None => Mismatch {
                        path,
                        kind: MismatchKind::Missing,
                    },
                }),
            }
        }
        for path in stale {
            match mode {
                Mode::Bless => fs::remove_file(&path)
                    .unwrap_or_else(|error| panic!("{}: {error}", path.display())),
                Mode::Compare => mismatches.push(Mismatch {
                    path,
                    kind: MismatchKind::Stale,
                }),
            }
        }
        mismatches
    }

    /// The path of every case, in the order of the file names. A corpus with no case is a wrong path, or
    /// a half that holds nothing to anything, and panics.
    pub fn cases(&self) -> Vec<PathBuf> {
        let cases = self.files(|extension| extension == self.case_extension);
        let cases: Vec<PathBuf> = cases
            .into_iter()
            .filter(|case| self.half.has(&read(case)))
            .collect();
        assert!(
            !cases.is_empty(),
            "{}: no .{} case of {:?}",
            self.folder.display(),
            self.case_extension,
            self.half
        );
        cases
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

fn read(path: &Path) -> String {
    fs::read_to_string(path).unwrap_or_else(|error| panic!("{}: {error}", path.display()))
}

fn write(path: &PathBuf, text: &str) {
    fs::write(path, text).unwrap_or_else(|error| panic!("{}: {error}", path.display()));
}
