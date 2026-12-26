//! The two compilers as one test asks both.

use std::path::Path;
use std::process::Command;

use crate::bootstrap::BOOTSTRAP;
use crate::compiler::COMPILER;
use crate::host::{mark, mark_of_hype};
use crate::run::{Run, ended};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Compiler {
    InC,
    InHype,
}

impl Compiler {
    pub(crate) const BOTH: [Self; 2] = [Self::InC, Self::InHype];

    pub(crate) fn path(self) -> &'static Path {
        match self {
            Self::InC => &BOOTSTRAP,
            Self::InHype => &COMPILER,
        }
    }

    pub(crate) fn command(self) -> Command {
        Command::new(self.path())
    }

    /// What it gives for `args`, run from `folder`.
    pub(crate) fn run(self, folder: &Path, args: &[&str]) -> Run {
        ended(self.command().args(args), folder)
    }

    /// The command that runs a package's program.
    pub(crate) const fn runs(self) -> &'static str {
        match self {
            Self::InC => "interpret",
            Self::InHype => "run",
        }
    }

    /// The folder `name` of a test that asks this one, as another may ask the other at once.
    pub(crate) fn place(self, name: &str) -> String {
        match self {
            Self::InC => String::from(name),
            Self::InHype => format!("self/{name}"),
        }
    }

    /// What the file of an executable for `target` starts with.
    pub(crate) fn mark(self, target: &str) -> Vec<u8> {
        match self {
            Self::InC => Vec::from(mark(target)),
            Self::InHype => mark_of_hype(target),
        }
    }
}

/// Has each fn named, which takes a [`Compiler`], be two tests: `gate-test` asks the bootstrap, and `gate-self` the
/// one in Hype.
macro_rules! of_both {
    ($($(#[$cfg:meta])? $name:ident),+ $(,)?) => {
        mod of_the_bootstrap {
            $($(#[$cfg])?
            #[test]
            fn $name() {
                super::$name($crate::asked::Compiler::InC);
            })+
        }

        mod of_hype {
            $($(#[$cfg])?
            #[test]
            #[ignore = "`cargo gate-self` runs it"]
            fn $name() {
                super::$name($crate::asked::Compiler::InHype);
            })+
        }
    };
}
pub(crate) use of_both;
