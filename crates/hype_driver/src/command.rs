use std::ffi::OsString;
use std::path::PathBuf;

use hype_target::Target;

use crate::error::UsageError;

/// The command line, parsed once.
#[derive(Debug, PartialEq, Eq)]
pub(crate) enum Command {
    /// Report every error in a package.
    Check {
        package: PathBuf,
        /// What the program is checked for: this machine where none is named.
        target: Option<Target>,
    },
    /// Run a package's program in the compiler's interpreter.
    Interpret {
        package: PathBuf,
        /// What the program is compiled for, as `target()` gives it: this machine where none
        /// is named.
        target: Option<Target>,
        /// The program's own arguments, after its name.
        args: Vec<OsString>,
    },
    /// Compile a package's program to an executable.
    Build {
        package: PathBuf,
        /// What the executable runs on: this machine where none is named.
        target: Option<Target>,
        /// Where the executable is written: in the package's `build` where none is named.
        output: Option<PathBuf>,
    },
    /// Build a package's program for this machine and run it.
    Run {
        package: PathBuf,
        /// The program's own arguments, after its name.
        args: Vec<OsString>,
    },
    Help,
}

/// What the arguments after a command's name hold.
#[derive(Debug, Default)]
struct Arguments {
    package: Option<PathBuf>,
    target: Option<Target>,
    output: Option<PathBuf>,
    /// What follows `--`.
    args: Vec<OsString>,
}

impl Command {
    pub(crate) const USAGE: &str = "\
Usage: hype <command> [package] [options] [-- arguments]

Commands:
  check        Report every error in a package
  interpret    Run a package's program in the compiler
  build        Compile a package's program to an executable
  run          Build a package's program for this machine and run it
  help         Print this text

Options of check, interpret and build:
  --target <arch>-<os>    What the program is compiled for, as aarch64-linux: this machine
                          where none is named

Options of build:
  --output <path>         Where the executable is written: build/<target>/<package> in the
                          package where none is named

What follows `--` goes to the program that interpret or run starts.

A package is a folder with a `package.hype` and a `src`: the current folder where none is named.
";

    /// `args` is the command line after the program's name.
    pub(crate) fn parse(args: impl IntoIterator<Item = OsString>) -> Result<Self, UsageError> {
        let mut args = args.into_iter();
        let name = args.next().ok_or(UsageError::NoCommand)?;
        let takes_target = ["check", "interpret", "build"]
            .iter()
            .any(|command| name == *command);
        let takes_output = name == "build";
        let takes_args = name == "interpret" || name == "run";
        let is_command = ["check", "interpret", "build", "run", "help", "--help", "-h"]
            .iter()
            .any(|command| name == *command);
        if !is_command {
            return Err(UsageError::UnknownCommand(name));
        }

        let mut arguments = Arguments::default();
        while let Some(argument) = args.next() {
            if takes_args && argument == "--" {
                arguments.args = args.collect();
                break;
            }
            let is_option = argument.as_encoded_bytes().starts_with(b"-");
            if !is_option {
                if name == "help" || arguments.package.is_some() {
                    return Err(UsageError::UnexpectedArgument(argument));
                }
                arguments.package = Some(PathBuf::from(argument));
                continue;
            }
            let option = match argument.to_str() {
                Some("--target") if takes_target => "--target",
                Some("--output") if takes_output => "--output",
                _ => return Err(UsageError::UnknownOption(argument)),
            };
            let value = args.next().ok_or(UsageError::NoValue { option })?;
            let is_repeated = if option == "--target" {
                let target = value.to_str().and_then(Target::from_name);
                let target = target.ok_or(UsageError::UnknownTarget(value))?;
                arguments.target.replace(target).is_some()
            } else {
                arguments.output.replace(PathBuf::from(value)).is_some()
            };
            if is_repeated {
                return Err(UsageError::RepeatedOption { option });
            }
        }

        let Arguments {
            package,
            target,
            output,
            args,
        } = arguments;
        let package = package.unwrap_or_else(|| PathBuf::from("."));
        Ok(match name.to_str() {
            Some("check") => Self::Check { package, target },
            Some("interpret") => Self::Interpret {
                package,
                target,
                args,
            },
            Some("build") => Self::Build {
                package,
                target,
                output,
            },
            Some("run") => Self::Run { package, args },
            _ => Self::Help,
        })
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
                package: PathBuf::from("games/pong"),
                target: None,
            })
        );
        // The current folder where no package is named.
        assert_eq!(
            parse(&["check"]),
            Ok(Command::Check {
                package: PathBuf::from("."),
                target: None,
            })
        );
        assert_eq!(
            parse(&["interpret", "games/pong"]),
            Ok(Command::Interpret {
                package: PathBuf::from("games/pong"),
                target: None,
                args: Vec::new(),
            })
        );
        assert_eq!(
            parse(&["interpret"]),
            Ok(Command::Interpret {
                package: PathBuf::from("."),
                target: None,
                args: Vec::new(),
            })
        );
        // A check and a run in the compiler are for a target too.
        let macos = Target::from_name("aarch64-macos");
        assert_eq!(
            parse(&["check", "--target", "aarch64-macos", "pong"]),
            Ok(Command::Check {
                package: PathBuf::from("pong"),
                target: macos,
            })
        );
        assert_eq!(
            parse(&["interpret", "pong", "--target", "aarch64-macos"]),
            Ok(Command::Interpret {
                package: PathBuf::from("pong"),
                target: macos,
                args: Vec::new(),
            })
        );
        assert_eq!(
            parse(&["run", "games/pong"]),
            Ok(Command::Run {
                package: PathBuf::from("games/pong"),
                args: Vec::new(),
            })
        );
        assert_eq!(
            parse(&["run"]),
            Ok(Command::Run {
                package: PathBuf::from("."),
                args: Vec::new(),
            })
        );
        // Whatever follows `--` is the program's, another `--` and an option among it.
        let args = ["a", "--", "--target"].map(OsString::from).to_vec();
        assert_eq!(
            parse(&["run", "pong", "--", "a", "--", "--target"]),
            Ok(Command::Run {
                package: PathBuf::from("pong"),
                args: args.clone(),
            })
        );
        assert_eq!(
            parse(&["interpret", "--", "a", "--", "--target"]),
            Ok(Command::Interpret {
                package: PathBuf::from("."),
                target: None,
                args,
            })
        );
        for command in ["check", "build", "help"] {
            assert_eq!(
                parse(&[command, "--", "a"]),
                Err(UsageError::UnknownOption(OsString::from("--")))
            );
        }
        for help in ["help", "--help", "-h"] {
            assert_eq!(parse(&[help]), Ok(Command::Help));
        }
    }

    #[test]
    fn a_build_names_its_target_and_its_output() {
        let build = |package: &str, target: Option<&str>, output: Option<&str>| {
            Ok(Command::Build {
                package: PathBuf::from(package),
                target: target.map(|name| Target::from_name(name).unwrap()),
                output: output.map(PathBuf::from),
            })
        };
        assert_eq!(parse(&["build"]), build(".", None, None));
        assert_eq!(
            parse(&["build", "games/pong"]),
            build("games/pong", None, None)
        );
        assert_eq!(
            parse(&["build", "--target", "aarch64-linux"]),
            build(".", Some("aarch64-linux"), None)
        );
        // A target is one whether or not an executable is written for it yet.
        assert_eq!(
            parse(&["build", "pong", "--target", "x86_64-windows"]),
            build("pong", Some("x86_64-windows"), None)
        );
        assert_eq!(
            parse(&["build", "pong", "--output", "out/pong"]),
            build("pong", None, Some("out/pong"))
        );
        // The options in either order, before the package or after it.
        let both = build("pong", Some("aarch64-linux"), Some("-o"));
        for args in [
            [
                "build",
                "pong",
                "--target",
                "aarch64-linux",
                "--output",
                "-o",
            ],
            [
                "build",
                "--output",
                "-o",
                "pong",
                "--target",
                "aarch64-linux",
            ],
            [
                "build",
                "--output",
                "-o",
                "--target",
                "aarch64-linux",
                "pong",
            ],
        ] {
            assert_eq!(parse(&args), both, "{args:?}");
        }
    }

    #[test]
    fn an_option_that_is_none_says_why() {
        let option = |text: &str| Err(UsageError::UnknownOption(OsString::from(text)));
        assert_eq!(parse(&["build", "--release"]), option("--release"));
        assert_eq!(parse(&["build", "-t", "aarch64-linux"]), option("-t"));
        assert_eq!(
            parse(&["build", "--target=aarch64-linux"]),
            option("--target=aarch64-linux")
        );
        // `run` is for this machine, and `build` alone writes a file.
        for command in ["run", "help"] {
            assert_eq!(
                parse(&[command, "--target", "aarch64-linux"]),
                option("--target")
            );
        }
        for command in ["check", "interpret", "run"] {
            assert_eq!(parse(&[command, "a", "--output", "b"]), option("--output"));
        }
        for name in ["--target", "--output"] {
            assert_eq!(
                parse(&["build", "pong", name]),
                Err(UsageError::NoValue { option: name })
            );
        }
        for target in ["linux", "aarch64-linux-gnu", "arm64-linux", ""] {
            assert_eq!(
                parse(&["build", "--target", target]),
                Err(UsageError::UnknownTarget(OsString::from(target)))
            );
        }
        assert_eq!(
            parse(&[
                "build",
                "--target",
                "aarch64-linux",
                "--target",
                "aarch64-linux"
            ]),
            Err(UsageError::RepeatedOption { option: "--target" })
        );
        assert_eq!(
            parse(&["build", "--output", "a", "pong", "--output", "b"]),
            Err(UsageError::RepeatedOption { option: "--output" })
        );
        assert_eq!(
            parse(&["build", "a", "b"]),
            Err(UsageError::UnexpectedArgument(OsString::from("b")))
        );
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
