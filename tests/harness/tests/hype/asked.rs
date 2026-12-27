//! The two compilers as one test asks both.

use std::path::Path;
use std::process::Command;

use crate::bootstrap::{BOOTSTRAP, test_tool};
use crate::compiler::COMPILER;
use crate::host::HOST;
use crate::run::{Run, ended};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Compiler {
    InC,
    InHype,
}

impl Compiler {
    pub(crate) const BOTH: [Self; 2] = [Self::InC, Self::InHype];

    pub(crate) const fn name(self) -> &'static str {
        match self {
            Self::InC => "bootstrap-c",
            Self::InHype => "hype",
        }
    }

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

    pub(crate) fn runner(self, target: &str) -> Command {
        match self {
            Self::InC => {
                let mut command = Command::new(test_tool("interpret"));
                command.args(["--target", target]);
                command
            }
            Self::InHype => {
                assert_eq!(target, *HOST);
                let mut command = self.command();
                command.arg("run");
                command
            }
        }
    }

    pub(crate) fn run_program(self, folder: &Path, args: &[&str]) -> Run {
        ended(self.runner(*HOST).args(args), folder)
    }

    /// The folder `name` of a test that asks this one, as another may ask the other at once.
    pub(crate) fn place(self, name: &str) -> String {
        match self {
            Self::InC => String::from(name),
            Self::InHype => format!("self/{name}"),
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
