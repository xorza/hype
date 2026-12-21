use std::ffi::OsString;
use std::fmt;
use std::io;
use std::path::PathBuf;

use hyperion_sema::{DefId, PanicKind, Undefined};
use hyperion_source::{Location, SourceError};

/// A command line that is no command.
#[derive(Debug, PartialEq, Eq)]
pub(crate) enum UsageError {
    NoCommand,
    UnknownCommand(OsString),
    UnexpectedArgument(OsString),
}

impl fmt::Display for UsageError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::NoCommand => write!(f, "no command"),
            Self::UnknownCommand(name) => write!(f, "no command `{}`", name.display()),
            Self::UnexpectedArgument(argument) => {
                write!(f, "one argument too many: `{}`", argument.display())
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
}

impl fmt::Display for LoadError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let (path, reason): (_, &dyn fmt::Display) = match self {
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
    /// More calls inside one another, or more bytes in their locals, than the interpreter
    /// holds. `at` is the call.
    TooDeep {
        at: Location,
    },
    /// A call of an external function the interpreter has none of, by its name or its types.
    NoExtern {
        callee: DefId,
    },
    /// What the program printed could not be written.
    Output(io::Error),
}
