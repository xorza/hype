use std::fmt;
use std::path::PathBuf;

/// One file of a corpus that is not what its case gives.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Mismatch {
    /// The expectation file.
    pub path: PathBuf,
    pub kind: MismatchKind,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum MismatchKind {
    /// The case has no expectation file.
    Missing,
    /// The file holds another text. `line` counts from 1; a text that ends early has no line
    /// there.
    Differs {
        line: usize,
        expected: Option<String>,
        actual: Option<String>,
    },
    /// An expectation no case gives: its case is gone, or gives a file of another extension.
    Stale,
}

impl Mismatch {
    /// The first line at which two texts differ.
    pub(crate) fn differs(path: PathBuf, expected: &str, actual: &str) -> Self {
        let mut expected_lines = expected.lines();
        let mut actual_lines = actual.lines();
        let mut line = 1;
        loop {
            let pair = (expected_lines.next(), actual_lines.next());
            match pair {
                (Some(expected), Some(actual)) if expected == actual => line += 1,
                // Equal line for line: they differ in how the last line ends.
                (None, None) => {
                    assert_ne!(expected, actual);
                    break;
                }
                _ => break,
            }
        }
        let nth = |text: &str| text.lines().nth(line - 1).map(str::to_owned);
        Self {
            path,
            kind: MismatchKind::Differs {
                line,
                expected: nth(expected),
                actual: nth(actual),
            },
        }
    }
}

impl fmt::Display for Mismatch {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let path = self.path.display();
        match &self.kind {
            MismatchKind::Missing => write!(f, "{path}: the case has no expectation"),
            MismatchKind::Stale => write!(f, "{path}: no case gives this expectation"),
            MismatchKind::Differs {
                line,
                expected,
                actual,
            } => {
                let show = |text: &Option<String>| match text {
                    Some(text) => format!("{text:?}"),
                    None => "nothing: the text ends before it".to_owned(),
                };
                write!(
                    f,
                    "{path}:{line}: expected {}, the case gives {}",
                    show(expected),
                    show(actual)
                )
            }
        }
    }
}
