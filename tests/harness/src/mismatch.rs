use std::fmt;
use std::fs;
use std::path::PathBuf;

/// What stands last where the program of a case did not end by itself. No case is to do so: neither is written as an expectation.
pub const ENDED_BY_A_SIGNAL: &str = "--- ended by a signal";
pub const NOT_ENDED: &str = "--- not ended after";

/// One file of a corpus that is not what its case gives.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Mismatch {
    /// The expectation file, or the case, where that gives something of another kind.
    pub path: PathBuf,
    pub kind: MismatchKind,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum MismatchKind {
    /// The case has no expectation file.
    Missing { given: String },
    /// The file holds another text.
    Differs { expected: String, given: String },
    /// An expectation no case gives: its case is gone, or gives it no more.
    Stale,
    /// The case gives what its name does not say: a file with the extension `given`, whose first line is `line`, and
    /// not `expected`.
    OfAnotherKind {
        expected: &'static str,
        given: &'static str,
        line: String,
    },
}

impl Mismatch {
    /// Whether what the case gives may be what is expected of it from now on.
    pub(crate) fn can_be_written(&self) -> bool {
        match &self.kind {
            MismatchKind::Missing { given } | MismatchKind::Differs { given, .. } => {
                ends_by_itself(given)
            }
            MismatchKind::Stale => true,
            MismatchKind::OfAnotherKind { .. } => false,
        }
    }

    /// Makes the expectation what the case gives.
    pub(crate) fn write(&self) {
        assert!(self.can_be_written(), "{self}");
        let done = match &self.kind {
            MismatchKind::Missing { given } | MismatchKind::Differs { given, .. } => {
                fs::write(&self.path, given)
            }
            MismatchKind::Stale | MismatchKind::OfAnotherKind { .. } => fs::remove_file(&self.path),
        };
        done.unwrap_or_else(|error| panic!("{}: {error}", self.path.display()));
    }

    /// What [`Self::write`] did: how long the text was and is, as one that lost most of its lines is rarely right.
    pub(crate) fn written(&self) -> String {
        let name = self.path.file_name().unwrap().display();
        let count = |text: &str| text.lines().count();
        match &self.kind {
            MismatchKind::Missing { given } => format!("{name}: new, lines {}", count(given)),
            MismatchKind::Differs { expected, given } => {
                format!("{name}: lines {} -> {}", count(expected), count(given))
            }
            MismatchKind::Stale | MismatchKind::OfAnotherKind { .. } => format!("{name}: deleted"),
        }
    }
}

fn ends_by_itself(text: &str) -> bool {
    let last = text.lines().next_back().unwrap_or_default();
    last != ENDED_BY_A_SIGNAL && !last.starts_with(NOT_ENDED)
}

/// The first line at which two texts differ, from 1, and what each has there: a text that ends early has none.
fn first_difference<'t>(
    expected: &'t str,
    given: &'t str,
) -> (usize, Option<&'t str>, Option<&'t str>) {
    let mut expected_lines = expected.lines();
    let mut given_lines = given.lines();
    let mut line = 1;
    loop {
        match (expected_lines.next(), given_lines.next()) {
            (Some(expected), Some(given)) if expected == given => line += 1,
            // Of two that are equal line for line the last lines end otherwise.
            (expected, given) => return (line, expected, given),
        }
    }
}

impl fmt::Display for Mismatch {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let path = self.path.display();
        match &self.kind {
            MismatchKind::Missing { .. } => write!(f, "{path}: the case has no expectation"),
            MismatchKind::Stale => write!(f, "{path}: no case gives this expectation"),
            MismatchKind::Differs { expected, given } => {
                let show = |text: Option<&str>| match text {
                    Some(text) => format!("{text:?}"),
                    None => "nothing: the text ends before it".to_owned(),
                };
                let (line, expected, given) = first_difference(expected, given);
                write!(
                    f,
                    "{path}:{line}: expected {}, the case gives {}",
                    show(expected),
                    show(given)
                )
            }
            MismatchKind::OfAnotherKind {
                expected,
                given,
                line,
            } => write!(
                f,
                "{path}: its suite and its name ask for `.{expected}`, and it gives `.{given}`: {line}"
            ),
        }
    }
}
