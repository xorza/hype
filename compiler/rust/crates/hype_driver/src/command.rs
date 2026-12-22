use std::ffi::OsString;
use std::mem;
use std::num::NonZero;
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
        /// The form of the program to print where nothing is wrong with it.
        dump: Option<Dump>,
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
        debug_info: DebugInfo,
    },
    /// Build a package's program for this machine and run it.
    Run {
        package: PathBuf,
        /// The program's own arguments, after its name.
        args: Vec<OsString>,
    },
    /// Run a package's tests on this machine.
    Test {
        package: PathBuf,
        /// What the name of each test to run holds: every test where nothing is given.
        only: Option<String>,
        /// How many run at once: as many as the machine has processors where none is given.
        jobs: Option<NonZero<usize>>,
    },
    /// Write a package's files in the one style.
    Fmt(FmtOf),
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

/// Whether an executable says where its code was written.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum DebugInfo {
    Keep,
    Strip,
}

/// What `hype fmt` formats, and where the result goes.
#[derive(Debug, PartialEq, Eq)]
pub(crate) enum FmtOf {
    /// The files of a package, each written where it changes.
    Write { package: PathBuf },
    /// The files of a package, those that would change named and none written.
    Check { package: PathBuf },
    /// The text of the input, to the output.
    Stdin,
}

/// What the arguments after a command's name hold.
#[derive(Debug, Default)]
struct Arguments {
    package: Option<PathBuf>,
    target: Option<Target>,
    dump: Option<Dump>,
    output: Option<PathBuf>,
    only: Option<String>,
    jobs: Option<NonZero<usize>>,
    is_strip: bool,
    is_check: bool,
    is_stdin: bool,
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
  test         Run a package's tests on this machine
  fmt          Write a package's files in the one style, and name those that change
  help         Print this text

Options of check, interpret and build:
  --target <arch>-<os>    What the program is compiled for, as aarch64-linux: this machine
                          where none is named

Options of build:
  --output <path>         Where the executable is written: build/<target>/<package> in the
                          package where none is named
  --strip                 Leave out the debug info, by which a debugger finds a source line

Options of test:
  --only <text>           The tests to run: those whose name, as world.map.reads_a_row, holds
                          the text
  --jobs <count>          How many run at once: as many as this machine has processors where
                          no count is given

Options of fmt:
  --check                 Write nothing, and fail where a file would change
  --stdin                 Format what is read from the input to the output, and no package

What follows `--` goes to the program that interpret or run starts.

A package is a folder with a `package.hype` and a `src`: the current folder where none is named.
In the folder of a `workspace.hype`, a command takes each package it lists; interpret and run take
the one that has a program.
";

    /// `args` is the command line after the program's name.
    pub(crate) fn parse(args: impl IntoIterator<Item = OsString>) -> Result<Self, UsageError> {
        let mut args = args.into_iter();
        let name = args.next().ok_or(UsageError::NoCommand)?;
        let takes_target = ["check", "interpret", "build"]
            .iter()
            .any(|command| name == *command);
        let is_build = name == "build";
        let is_test = name == "test";
        let is_fmt = name == "fmt";
        let takes_args = name == "interpret" || name == "run";
        let is_command = [
            "check",
            "interpret",
            "build",
            "run",
            "test",
            "fmt",
            "help",
            "--help",
            "-h",
        ]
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
            let flag = match argument.to_str() {
                Some("--strip") if is_build => Some(("--strip", &mut arguments.is_strip)),
                Some("--check") if is_fmt => Some(("--check", &mut arguments.is_check)),
                Some("--stdin") if is_fmt => Some(("--stdin", &mut arguments.is_stdin)),
                _ => None,
            };
            if let Some((option, is_given)) = flag {
                if mem::replace(is_given, true) {
                    return Err(UsageError::RepeatedOption { option });
                }
                continue;
            }
            let option = match argument.to_str() {
                Some("--target") if takes_target => "--target",
                Some("--dump") if name == "check" => "--dump",
                Some("--output") if is_build => "--output",
                Some("--only") if is_test => "--only",
                Some("--jobs") if is_test => "--jobs",
                _ => return Err(UsageError::UnknownOption(argument)),
            };
            let value = args.next().ok_or(UsageError::NoValue { option })?;
            let is_repeated = match option {
                "--target" => {
                    let target = value.to_str().and_then(Target::from_name);
                    let target = target.ok_or(UsageError::UnknownTarget(value))?;
                    arguments.target.replace(target).is_some()
                }
                "--dump" => {
                    let dump = match value.to_str() {
                        Some("hir") => Dump::Hir,
                        Some("mir") => Dump::Mir,
                        _ => return Err(UsageError::UnknownDump(value)),
                    };
                    arguments.dump.replace(dump).is_some()
                }
                "--output" => arguments.output.replace(PathBuf::from(value)).is_some(),
                "--only" => {
                    // A test's name is UTF-8, so no other text is in one.
                    let text = value.into_string().map_err(UsageError::NoSuchTest)?;
                    arguments.only.replace(text).is_some()
                }
                _ => {
                    let count = value.to_str().and_then(|count| count.parse().ok());
                    let count = count.ok_or(UsageError::NoCount(value))?;
                    arguments.jobs.replace(count).is_some()
                }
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
            only,
            jobs,
            is_strip,
            is_check,
            is_stdin,
            args,
        } = arguments;
        if is_stdin {
            // It has no file to name or to leave as it is.
            let more = package.map(PathBuf::into_os_string);
            let more = more.or_else(|| is_check.then(|| OsString::from("--check")));
            return more.map_or(Ok(Self::Fmt(FmtOf::Stdin)), |more| {
                Err(UsageError::UnexpectedArgument(more))
            });
        }
        let package = package.unwrap_or_else(|| PathBuf::from("."));
        Ok(match name.to_str() {
            Some("check") => Self::Check {
                package,
                target,
                dump,
            },
            Some("interpret") => Self::Interpret {
                package,
                target,
                args,
            },
            Some("build") => Self::Build {
                package,
                target,
                output,
                debug_info: if is_strip {
                    DebugInfo::Strip
                } else {
                    DebugInfo::Keep
                },
            },
            Some("run") => Self::Run { package, args },
            Some("test") => Self::Test {
                package,
                only,
                jobs,
            },
            Some("fmt") => Self::Fmt(if is_check {
                FmtOf::Check { package }
            } else {
                FmtOf::Write { package }
            }),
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
    fn a_format_is_of_a_package_or_of_the_input() {
        let write = |package: &str| {
            let package = PathBuf::from(package);
            Ok(Command::Fmt(FmtOf::Write { package }))
        };
        let check = |package: &str| {
            let package = PathBuf::from(package);
            Ok(Command::Fmt(FmtOf::Check { package }))
        };
        assert_eq!(parse(&["fmt"]), write("."));
        assert_eq!(parse(&["fmt", "pong"]), write("pong"));
        assert_eq!(parse(&["fmt", "--check"]), check("."));
        assert_eq!(parse(&["fmt", "--check", "pong"]), check("pong"));
        assert_eq!(parse(&["fmt", "--stdin"]), Ok(Command::Fmt(FmtOf::Stdin)));
        let too_many = |argument: &str| Err(UsageError::UnexpectedArgument(argument.into()));
        assert_eq!(parse(&["fmt", "--stdin", "pong"]), too_many("pong"));
        assert_eq!(parse(&["fmt", "--stdin", "--check"]), too_many("--check"));
        assert_eq!(
            parse(&["fmt", "--check", "--check"]),
            Err(UsageError::RepeatedOption { option: "--check" })
        );
        assert_eq!(
            parse(&["check", "--stdin"]),
            Err(UsageError::UnknownOption(OsString::from("--stdin")))
        );
    }

    #[test]
    fn a_run_of_tests_names_them_and_how_many_at_once() {
        let test = |package: &str, only: Option<&str>, jobs| {
            Ok(Command::Test {
                package: PathBuf::from(package),
                only: only.map(String::from),
                jobs: NonZero::new(jobs),
            })
        };
        assert_eq!(parse(&["test"]), test(".", None, 0));
        assert_eq!(
            parse(&["test", "--only", "map.", "pong", "--jobs", "1"]),
            test("pong", Some("map."), 1)
        );
        assert_eq!(parse(&["test", "--only", ""]), test(".", Some(""), 0));
        for count in ["0", "-1", "two", ""] {
            assert_eq!(
                parse(&["test", "--jobs", count]),
                Err(UsageError::NoCount(OsString::from(count)))
            );
        }
        for option in ["--only", "--jobs"] {
            assert_eq!(
                parse(&["run", option, "1"]),
                Err(UsageError::UnknownOption(OsString::from(option)))
            );
            assert_eq!(
                parse(&["test", option, "1", option, "2"]),
                Err(UsageError::RepeatedOption { option })
            );
        }
        for option in ["--target", "--output", "--"] {
            assert_eq!(
                parse(&["test", option, "a"]),
                Err(UsageError::UnknownOption(OsString::from(option)))
            );
        }
    }

    #[test]
    fn a_build_names_its_target_and_its_output() {
        let build = |package: &str, target: Option<&str>, output: Option<&str>| {
            Ok(Command::Build {
                package: PathBuf::from(package),
                target: target.map(|name| Target::from_name(name).unwrap()),
                output: output.map(PathBuf::from),
                debug_info: DebugInfo::Keep,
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
        assert_eq!(
            parse(&["build", "--strip", "pong"]),
            Ok(Command::Build {
                package: PathBuf::from("pong"),
                target: None,
                output: None,
                debug_info: DebugInfo::Strip,
            })
        );
        assert_eq!(
            parse(&["build", "--strip", "--strip"]),
            Err(UsageError::RepeatedOption { option: "--strip" })
        );
        assert_eq!(
            parse(&["run", "--strip"]),
            Err(UsageError::UnknownOption(OsString::from("--strip")))
        );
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
