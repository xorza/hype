use std::fs;
use std::path::PathBuf;

use crate::corpus::{Corpus, Expected};
use crate::repository::{ROOT_MARK, repository};
use crate::settled::{Question, Settled};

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
    Spirv,
    Run,
    Target,
    Build,
    Interpret,
}

impl Suite {
    pub const ALL: [Self; 11] = [
        Self::Syntax,
        Self::Hon,
        Self::Fmt,
        Self::Check,
        Self::Mir,
        Self::Ir,
        Self::Spirv,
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
            Self::Spirv => "spirv",
            Self::Run => "run",
            Self::Target => "target",
            Self::Build => "build",
            Self::Interpret => "interpret",
        }
    }

    /// A hash of every file of every suite. `None` where one names the repository, as what it reads there is in no suite.
    pub fn question_of_all() -> Option<Question> {
        question_of(&Self::ALL.map(|suite| suite.corpus().folder))
    }

    pub fn corpus(self) -> Corpus {
        let alone = |extension| Expected {
            extension,
            besides: &[],
        };
        Corpus {
            folder: cases_folder().join(self.name()),
            case_extension: match self {
                Self::Hon => "hon",
                _ => "hype",
            },
            expected: match self {
                Self::Syntax | Self::Hon => alone("ast"),
                Self::Fmt => alone("fmt"),
                Self::Check => Expected {
                    extension: "hir",
                    // Of warnings.
                    besides: &["err"],
                },
                Self::Mir => alone("mir"),
                Self::Ir => Expected {
                    extension: "ir",
                    besides: &["x86_64-linux.ir", "x86_64-windows.ir"],
                },
                Self::Spirv => Expected {
                    extension: "spirv",
                    besides: &["metal"],
                },
                Self::Run | Self::Target | Self::Build | Self::Interpret => alone("out"),
            },
            expected_of_errors: match self {
                Self::Syntax | Self::Hon | Self::Check | Self::Spirv => Some(alone("err")),
                _ => None,
            },
        }
    }
}

/// The repository's `tests/cases`: the folder of each [`Suite`], and `packages`, whole packages as
/// they lie on a disk.
pub fn cases_folder() -> PathBuf {
    repository().join("tests/cases")
}

fn question_of(folders: &[PathBuf]) -> Option<Question> {
    let mut parts = Vec::new();
    for folder in folders {
        let files = fs::read_dir(folder).unwrap();
        let mut files: Vec<PathBuf> = files.map(|entry| entry.unwrap().path()).collect();
        files.sort();
        for file in files {
            let bytes = fs::read(&file).unwrap();
            let mark = ROOT_MARK.as_bytes();
            if bytes.windows(mark.len()).any(|part| part == mark) {
                return None;
            }
            let name = file.strip_prefix(folder.parent().unwrap()).unwrap();
            parts.extend([name.as_os_str().as_encoded_bytes().to_vec(), bytes]);
        }
    }
    let parts: Vec<&[u8]> = parts.iter().map(Vec::as_slice).collect();
    Some(Settled::question(&parts))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::remove_folder;

    #[test]
    fn what_all_cases_are_changes_with_each_file_of_each_folder() {
        let root = std::env::temp_dir().join(format!("hype-suites-{}", std::process::id()));
        let folders = ["a", "b"].map(|name| root.join(name));
        for folder in &folders {
            fs::create_dir_all(folder).unwrap();
        }
        let write = |path: &str, text: &str| fs::write(root.join(path), text).unwrap();
        let mut seen: Vec<Option<Question>> = Vec::new();
        let mut is_new = || {
            let now = question_of(&folders);
            let is_new = !seen.contains(&now);
            seen.push(now);
            is_new
        };
        write("a/one.hype", "1");
        write("b/two.hype", "2");
        assert!(is_new());
        assert!(!is_new());
        write("b/two.hype", "3");
        assert!(is_new());
        write("b/two.out", "");
        assert!(is_new());
        fs::rename(root.join("b/two.out"), root.join("a/two.out")).unwrap();
        assert!(is_new());
        write("a/one.hype", "a: Path(\"{repo}/library\")");
        assert_eq!(question_of(&folders), None);
        remove_folder(&root);
    }
}
