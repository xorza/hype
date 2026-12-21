use std::path::{Path, PathBuf};

use crate::corpus::Corpus;

/// A folder of the repository's `tests` that holds cases, each named after the folder. They
/// stand apart from every crate, as each compiler of the language is held to them.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Suite {
    Syntax,
    Manifest,
    Check,
    Mir,
    Run,
    Target,
    Build,
    Interpret,
}

impl Suite {
    pub const ALL: [Self; 8] = [
        Self::Syntax,
        Self::Manifest,
        Self::Check,
        Self::Mir,
        Self::Run,
        Self::Target,
        Self::Build,
        Self::Interpret,
    ];

    pub const fn name(self) -> &'static str {
        match self {
            Self::Syntax => "syntax",
            Self::Manifest => "manifest",
            Self::Check => "check",
            Self::Mir => "mir",
            Self::Run => "run",
            Self::Target => "target",
            Self::Build => "build",
            Self::Interpret => "interpret",
        }
    }

    pub fn corpus(self) -> Corpus {
        Corpus {
            folder: tests_folder().join(self.name()),
            case_extension: "hype",
            expectation_extensions: match self {
                Self::Syntax | Self::Manifest => &["ast", "err"],
                Self::Check => &["hir", "err"],
                Self::Mir => &["mir"],
                Self::Run | Self::Target | Self::Build | Self::Interpret => &["out"],
            },
        }
    }
}

/// The repository's `tests`: the folder of each [`Suite`], and `packages`, whole packages as
/// they lie on a disk.
pub fn tests_folder() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../tests")
}
