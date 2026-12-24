use std::ffi::OsString;
use std::fmt;
use std::path::PathBuf;

use target::Target;

use crate::error::UsageError;

/// The command line, parsed once.
#[derive(Debug, PartialEq, Eq)]
pub(crate) enum Command {
    /// Report every error in a package.
    Check {
        package: PathBuf,
        /// What the program is checked for: this machine where none is named.
        target: Option<Target>,
        /// The form of the program to print where nothing is wrong with it.
        dump: Option<Dump>,
    },
    /// Run a package's program in the compiler's interpreter.
    Interpret {
        package: PathBuf,
        /// What the program is compiled for, as `target.os` and `target.arch` give it: this machine where none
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
    Help,
}

/// A form of the checked program, as text: what a compiler of the language is compared with
/// another by. `--dump`, which [`Command::USAGE`] leaves out, as it is of no use to a program's
/// author and its text changes with the compiler.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Dump {
    /// Each body with the type of every expression.
    Hir,
    /// The blocks each function runs in.
    Mir,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum CommandName {
    Check,
    Interpret,
    Build,
    Help,
}

impl CommandName {
    fn find(name: &str) -> Option<Self> {
        Some(match name {
            "check" => Self::Check,
            "interpret" => Self::Interpret,
            "build" => Self::Build,
            "help" | "--help" | "-h" => Self::Help,
            _ => return None,
        })
    }
}

/// An option of a command, each of which takes a value.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum OptionName {
    Target,
    Dump,
    Output,
}

impl OptionName {
    fn find(name: &str) -> Option<Self> {
        let all = [Self::Target, Self::Dump, Self::Output];
        all.into_iter().find(|option| option.name() == name)
    }

    const fn name(self) -> &'static str {
        match self {
            Self::Target => "--target",
            Self::Dump => "--dump",
            Self::Output => "--output",
        }
    }

    /// Whether `command` takes it.
    fn is_of(self, command: CommandName) -> bool {
        match self {
            Self::Target => command != CommandName::Help,
            Self::Dump => command == CommandName::Check,
            Self::Output => command == CommandName::Build,
        }
    }
}

impl fmt::Display for OptionName {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.name())
    }
}

/// What the arguments after a command's name hold.
#[derive(Debug, Default)]
struct Arguments {
    package: Option<PathBuf>,
    target: Option<Target>,
    dump: Option<Dump>,
    output: Option<PathBuf>,
    /// What follows `--`.
    args: Vec<OsString>,
}

impl Command {
    pub(crate) const USAGE: &str = "\
Usage: bootstrap <command> [package] [options] [-- arguments]

Commands:
  check        Report every error in a package
  interpret    Run a package's program in the compiler
  build        Compile a package's program to an executable
  help         Print this text

Options of check, interpret and build:
  --target <arch>-<os>    What the program is compiled for, as aarch64-linux: this machine
                          where none is named

Options of build:
  --output <path>         Where the executable is written: build/<target>/<name> in the
                          package's folder, or its workspace's, where none is named

What follows `--` goes to the program that interpret runs.

A package is a folder with a `package.hype` and a `src`: the current folder where none is named.
In the folder of a `workspace.hype`, a command takes each package it lists; interpret takes the one
that has a program.
";

    /// `args` is the command line after the program's name.
    pub(crate) fn parse(args: impl IntoIterator<Item = OsString>) -> Result<Self, UsageError> {
        let mut args = args.into_iter();
        let name = args.next().ok_or(UsageError::NoCommand)?;
        let Some(name) = name.to_str().and_then(CommandName::find) else {
            return Err(UsageError::UnknownCommand(name));
        };
        let mut arguments = Arguments::default();
        while let Some(argument) = args.next() {
            if name == CommandName::Interpret && argument == "--" {
                arguments.args = args.collect();
                break;
            }
            let is_option = argument.as_encoded_bytes().starts_with(b"-");
            if !is_option {
                if name == CommandName::Help || arguments.package.is_some() {
                    return Err(UsageError::UnexpectedArgument(argument));
                }
                arguments.package = Some(PathBuf::from(argument));
                continue;
            }
            let option = argument.to_str().and_then(OptionName::find);
            let Some(option) = option.filter(|option| option.is_of(name)) else {
                return Err(UsageError::UnknownOption(argument));
            };
            let value = args.next().ok_or(UsageError::NoValue { option })?;
            let is_repeated = match option {
                OptionName::Target => {
                    let target = value.to_str().and_then(Target::from_name);
                    let target = target.ok_or(UsageError::UnknownTarget(value))?;
                    arguments.target.replace(target).is_some()
                }
                OptionName::Dump => {
                    let dump = match value.to_str() {
                        Some("hir") => Dump::Hir,
                        Some("mir") => Dump::Mir,
                        _ => return Err(UsageError::UnknownDump(value)),
                    };
                    arguments.dump.replace(dump).is_some()
                }
                OptionName::Output => arguments.output.replace(PathBuf::from(value)).is_some(),
            };
            if is_repeated {
                return Err(UsageError::RepeatedOption { option });
            }
        }

        let Arguments {
            package,
            target,
            dump,
            output,
            args,
        } = arguments;
        let package = package.unwrap_or_else(|| PathBuf::from("."));
        Ok(match name {
            CommandName::Check => Self::Check {
                package,
                target,
                dump,
            },
            CommandName::Interpret => Self::Interpret {
                package,
                target,
                args,
            },
            CommandName::Build => Self::Build {
                package,
                target,
                output,
            },
            CommandName::Help => Self::Help,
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
                dump: None,
            })
        );
        // The current folder where no package is named.
        assert_eq!(
            parse(&["check"]),
            Ok(Command::Check {
                package: PathBuf::from("."),
                target: None,
                dump: None,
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
                dump: None,
            })
        );
        for (named, dump) in [("hir", Dump::Hir), ("mir", Dump::Mir)] {
            assert_eq!(
                parse(&["check", "pong", "--dump", named]),
                Ok(Command::Check {
                    package: PathBuf::from("pong"),
                    target: None,
                    dump: Some(dump),
                })
            );
        }
        assert_eq!(
            parse(&["check", "--dump", "ast"]),
            Err(UsageError::UnknownDump(OsString::from("ast")))
        );
        assert_eq!(
            parse(&["build", "--dump", "hir"]),
            Err(UsageError::UnknownOption(OsString::from("--dump")))
        );
        assert_eq!(
            parse(&["interpret", "pong", "--target", "aarch64-macos"]),
            Ok(Command::Interpret {
                package: PathBuf::from("pong"),
                target: macos,
                args: Vec::new(),
            })
        );
        // Whatever follows `--` is the program's, another `--` and an option among it.
        let args = ["a", "--", "--target"].map(OsString::from).to_vec();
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
        assert_eq!(
            parse(&["help", "--target", "aarch64-linux"]),
            option("--target")
        );
        // `build` alone writes a file.
        for command in ["check", "interpret"] {
            assert_eq!(parse(&[command, "a", "--output", "b"]), option("--output"));
        }
        for option in [OptionName::Target, OptionName::Output] {
            assert_eq!(
                parse(&["build", "pong", option.name()]),
                Err(UsageError::NoValue { option })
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
            Err(UsageError::RepeatedOption {
                option: OptionName::Target
            })
        );
        assert_eq!(
            parse(&["build", "--output", "a", "pong", "--output", "b"]),
            Err(UsageError::RepeatedOption {
                option: OptionName::Output
            })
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
        // The compiler in Hype has these.
        for command in ["run", "test", "fmt"] {
            assert_eq!(
                parse(&[command]),
                Err(UsageError::UnknownCommand(OsString::from(command)))
            );
        }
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
