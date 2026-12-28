use std::path::PathBuf;

use crate::corpus::Corpus;
use crate::repository::repository;

/// A folder of the repository's `tests` that holds cases, each named after the folder. They
/// stand apart from every compiler, as each one of the language is held to them.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Suite {
    Syntax,
    Hon,
    Fmt,
    Check,
    Mir,
    Ir,
    Run,
    Target,
    Build,
    Interpret,
}

impl Suite {
    pub const ALL: [Self; 10] = [
        Self::Syntax,
        Self::Hon,
        Self::Fmt,
        Self::Check,
        Self::Mir,
        Self::Ir,
        Self::Run,
        Self::Target,
        Self::Build,
        Self::Interpret,
    ];

    pub const fn name(self) -> &'static str {
        match self {
            Self::Syntax => "syntax",
            Self::Hon => "hon",
            Self::Fmt => "fmt",
            Self::Check => "check",
            Self::Mir => "mir",
            Self::Ir => "ir",
            Self::Run => "run",
            Self::Target => "target",
            Self::Build => "build",
            Self::Interpret => "interpret",
        }
    }

    pub fn corpus(self) -> Corpus {
        Corpus {
            folder: cases_folder().join(self.name()),
            case_extension: match self {
                Self::Hon => "hon",
                _ => "hype",
            },
            expectation_extensions: match self {
                Self::Syntax | Self::Hon => &["ast", "err"],
                Self::Fmt => &["fmt"],
                Self::Check => &["hir", "err"],
                Self::Mir => &["mir"],
                Self::Ir => &["ir", "x86_64-linux.ir", "x86_64-windows.ir"],
                Self::Run | Self::Target | Self::Build | Self::Interpret => &["out"],
            },
        }
    }
}

/// The repository's `tests/cases`: the folder of each [`Suite`], and `packages`, whole packages as
/// they lie on a disk.
pub fn cases_folder() -> PathBuf {
    repository().join("tests/cases")
}
