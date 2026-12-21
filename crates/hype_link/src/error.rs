use core::fmt;

use crate::target::Target;

/// An object that is no executable.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LinkError {
    /// No executable is written for the target yet.
    Unsupported(Target),
    /// A jump or an address past what its instruction reaches, or more of something than
    /// the executable's format holds.
    TooLarge,
}

impl fmt::Display for LinkError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Unsupported(target) => write!(f, "no executable is written for `{target}` yet"),
            Self::TooLarge => f.write_str("the program is too large for one executable"),
        }
    }
}
