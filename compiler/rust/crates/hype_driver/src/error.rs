use std::ffi::OsString;
use std::fmt;
use std::io;
use std::path::PathBuf;
use std::process::ExitStatus;

use hype_codegen::CodegenError;
use hype_link::LinkError;
use hype_sema::{DefId, PanicKind, Undefined};
use hype_source::{Location, SourceError};

use crate::package_files;

/// A command line that is no command.
#[derive(Debug, PartialEq, Eq)]
pub(crate) enum UsageError {
    NoCommand,
    UnknownCommand(OsString),
    UnexpectedArgument(OsString),
    /// An argument that starts with `-` and is no option of the command.
    UnknownOption(OsString),
    /// An option at the end of the line, with nothing after it.
    NoValue {
        option: &'static str,
    },
    RepeatedOption {
        option: &'static str,
    },
    /// What follows `--target` and is no `<arch>-<os>` the compiler names.
    UnknownTarget(OsString),
    /// What follows `--dump` and is no form of a program.
    UnknownDump(OsString),
    /// What follows `--only` and is not UTF-8, as every test's name is.
    NoSuchTest(OsString),
    /// What follows `--jobs` and is no number from 1 on.
    NoCount(OsString),
}

impl fmt::Display for UsageError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::NoCommand => write!(f, "no command"),
            Self::UnknownCommand(name) => write!(f, "no command `{}`", name.display()),
            Self::UnexpectedArgument(argument) => {
                write!(f, "one argument too many: `{}`", argument.display())
            }
            Self::UnknownOption(option) => write!(f, "no option `{}`", option.display()),
            Self::NoValue { option } => write!(f, "`{option}` names nothing"),
            Self::RepeatedOption { option } => write!(f, "`{option}` is given twice"),
            Self::UnknownTarget(target) => write!(f, "no target `{}`", target.display()),
            Self::UnknownDump(form) => write!(f, "no form `{}`", form.display()),
            Self::NoSuchTest(text) => write!(f, "no test's name holds `{}`", text.display()),
            Self::NoCount(count) => {
                write!(
                    f,
                    "`--jobs` takes a number from 1 on, not `{}`",
                    count.display()
                )
            }
        }
    }
}

/// A package that cannot be read.
#[derive(Debug)]
pub(crate) enum LoadError {
    Io {
        path: PathBuf,
        source: io::Error,
    },
    /// A file whose text is not UTF-8.
    NotUtf8 {
        path: PathBuf,
    },
    /// A file or a folder under `src` whose name is not UTF-8, so no module path can hold it.
    NameNotUtf8 {
        path: PathBuf,
    },
    Source {
        path: PathBuf,
        source: SourceError,
    },
    /// Folders under `src` nested past the bound, as a link to a folder above itself makes them.
    TooDeep {
        path: PathBuf,
    },
    /// Packages that depend on each other: each folder depends on the next, and the last is
    /// the first again.
    Cycle {
        folders: Vec<PathBuf>,
    },
    /// A workspace whose file has errors: `report` is them, as they print.
    Workspace {
        report: String,
    },
    /// A member that a link leads to, or that lies in a workspace nearer to it.
    StrayMember {
        workspace: PathBuf,
        member: String,
    },
    /// A workspace with no program to build or run.
    NoProgram {
        workspace: PathBuf,
    },
    /// A workspace with more than one, where one is asked for.
    SeveralPrograms {
        workspace: PathBuf,
        programs: Vec<PathBuf>,
    },
}

impl fmt::Display for LoadError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let (path, reason): (_, &dyn fmt::Display) = match self {
            Self::Cycle { folders } => {
                // The current folder is the empty path.
                let shown = |folder: &PathBuf| {
                    if folder.as_os_str().is_empty() {
                        PathBuf::from(".")
                    } else {
                        folder.clone()
                    }
                };
                let (first, rest) = folders.split_first().expect("a cycle holds a package");
                let manifest = package_files::manifest(first);
                write!(
                    f,
                    "{}: error: the package depends on itself: ",
                    manifest.display()
                )?;
                write!(f, "{}", shown(first).display())?;
                for folder in rest {
                    write!(f, " -> {}", shown(folder).display())?;
                }
                return Ok(());
            }
            Self::Workspace { report } => return f.write_str(report.trim_end()),
            Self::StrayMember { workspace, member } => {
                return write!(
                    f,
                    "{}: error: the member `{member}` is behind a link, or in a workspace of its own",
                    workspace.display()
                );
            }
            Self::NoProgram { workspace } => (workspace, &"no member has a `src/main.hype`"),
            Self::SeveralPrograms {
                workspace,
                programs,
            } => {
                let workspace = workspace.display();
                write!(f, "{workspace}: error: several members have a program:")?;
                for (nth, program) in programs.iter().enumerate() {
                    let comma = if nth == 0 { "" } else { "," };
                    write!(f, "{comma} `{}`", program.display())?;
                }
                return f.write_str(": the command takes the folder of one");
            }
            Self::Io { path, source } => (path, source),
            Self::NotUtf8 { path } => (path, &"the text is not UTF-8"),
            Self::NameNotUtf8 { path } => (path, &"the name is not UTF-8"),
            Self::Source {
                path,
                source: SourceError::TooLarge { .. },
            } => (path, &"the file is 4 GiB or larger"),
            Self::TooDeep { path } => (path, &"folders are nested too deep"),
        };
        write!(f, "{}: error: {reason}", path.display())
    }
}

/// A run of a program in the interpreter that did not reach the end of its `main`.
#[derive(Debug)]
pub(crate) enum InterpretError {
    Panicked {
        kind: PanicKind,
        at: Location,
    },
    Undefined {
        what: Undefined,
        at: Location,
    },
    /// More bytes in the calls inside one another than the interpreter holds. `at` is the
    /// call.
    TooDeep {
        at: Location,
    },
    /// A call of an external function the interpreter has none of, by its name or its types.
    NoExtern {
        callee: DefId,
    },
    /// A system call the interpreter answers none of, by its number.
    NoSyscall {
        number: u64,
    },
}

/// No target is named, and this machine is none.
#[derive(Debug)]
pub(crate) struct NoTarget;

impl fmt::Display for NoTarget {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("error: this machine is no target: `--target` names one")
    }
}

/// A program with nothing wrong that is no executable.
#[derive(Debug)]
pub(crate) enum BuildError {
    Codegen(CodegenError),
    Link(LinkError),
    /// The executable, or the folder it goes to, could not be written.
    Output {
        path: PathBuf,
        source: io::Error,
    },
}

impl From<CodegenError> for BuildError {
    fn from(error: CodegenError) -> Self {
        Self::Codegen(error)
    }
}

impl From<LinkError> for BuildError {
    fn from(error: LinkError) -> Self {
        Self::Link(error)
    }
}

/// An executable that was built and did not run to an exit status.
#[derive(Debug)]
pub(crate) enum RunError {
    /// The system did not start it.
    NotStarted { path: PathBuf, source: io::Error },
    /// It ended with no status of its own, as one a signal ends.
    Ended(ExitStatus),
}

impl fmt::Display for RunError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::NotStarted { path, source } => {
                write!(f, "{}: error: {source}", path.display())
            }
            Self::Ended(status) => write!(f, "error: the program was ended: {status}"),
        }
    }
}
