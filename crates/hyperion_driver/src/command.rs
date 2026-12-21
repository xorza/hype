use std::ffi::OsString;
use std::path::PathBuf;

use crate::error::UsageError;

/// The command line, parsed once.
#[derive(Debug, PartialEq, Eq)]
pub(crate) enum Command {
    /// Report every error in a package.
    Check {
        package: PathBuf,
    },
    /// Run a package's program in the compiler's interpreter.
    Interpret {
        package: PathBuf,
    },
    Help,
}

impl Command {
    pub(crate) const USAGE: &str = "\
Usage: hype <command> [package]

Commands:
  check        Report every error in a package
  interpret    Run a package's program in the compiler
  help         Print this text

A package is a folder with a `package.hype` and a `src`: the current folder where none is named.
";

    /// `args` is the command line after the program's name.
    pub(crate) fn parse(args: impl IntoIterator<Item = OsString>) -> Result<Self, UsageError> {
        let mut args = args.into_iter();
        let name = args.next().ok_or(UsageError::NoCommand)?;
        let mut package = || {
            let named = args.next();
            named.map_or_else(|| PathBuf::from("."), PathBuf::from)
        };
        let command = match name.to_str() {
            Some("check") => Self::Check { package: package() },
            Some("interpret") => Self::Interpret { package: package() },
            Some("help" | "--help" | "-h") => Self::Help,
            _ => return Err(UsageError::UnknownCommand(name)),
        };
        match args.next() {
            Some(extra) => Err(UsageError::UnexpectedArgument(extra)),
            None => Ok(command),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn parse(args: &[&str]) -> Result<Command, UsageError> {
        Command::parse(args.iter().map(OsString::from))
    }

    #[test]
    fn a_command_line_is_one_command() {
        assert_eq!(
            parse(&["check", "games/pong"]),
            Ok(Command::Check {
                package: PathBuf::from("games/pong")
            })
        );
        // The current folder where no package is named.
        assert_eq!(
            parse(&["check"]),
            Ok(Command::Check {
                package: PathBuf::from(".")
            })
        );
        assert_eq!(
            parse(&["interpret", "games/pong"]),
            Ok(Command::Interpret {
                package: PathBuf::from("games/pong")
            })
        );
        assert_eq!(
            parse(&["interpret"]),
            Ok(Command::Interpret {
                package: PathBuf::from(".")
            })
        );
        for help in ["help", "--help", "-h"] {
            assert_eq!(parse(&[help]), Ok(Command::Help));
        }
    }

    #[test]
    fn what_is_no_command_says_why() {
        assert_eq!(parse(&[]), Err(UsageError::NoCommand));
        assert_eq!(
            parse(&["chek", "a"]),
            Err(UsageError::UnknownCommand(OsString::from("chek")))
        );
        // A command's name is exact: no prefix and no other case.
        assert_eq!(
            parse(&["Check"]),
            Err(UsageError::UnknownCommand(OsString::from("Check")))
        );
        assert_eq!(
            parse(&["check", "a", "b"]),
            Err(UsageError::UnexpectedArgument(OsString::from("b")))
        );
        assert_eq!(
            parse(&["interpret", "a", "b"]),
            Err(UsageError::UnexpectedArgument(OsString::from("b")))
        );
        assert_eq!(
            parse(&["help", "check"]),
            Err(UsageError::UnexpectedArgument(OsString::from("check")))
        );
    }
}
