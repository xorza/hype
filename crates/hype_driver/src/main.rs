//! The `hype` executable. It reads the command line and the files, and runs the compiler's
//! stages in order; each stage lives in its own `hype_*` crate and does no I/O.

use std::env;
use std::ffi::OsStr;
use std::fs;
use std::io::{self, Write};
use std::panic;
use std::path::{Path, PathBuf};
use std::process::{self, ExitCode};
use std::thread;

use hype_sema::{DefId, Module, PackageId};
use hype_target::Target;

use crate::command::Command;
use crate::error::{BuildError, RunError};
use crate::session::Session;

mod command;
mod error;
mod host;
mod session;

/// The stack the compiler runs on, on a thread of its own, so it is the same on every system:
/// what a main thread gets on Linux and macOS, where Windows gives 1 MiB. Each stage that
/// recurses bounds its depth and holds its use of this in a test. As rustc runs on a thread it
/// spawns "to provide control over the stack size"
/// ([`rustc_interface`](https://github.com/rust-lang/rust/blob/master/compiler/rustc_interface/src/util.rs)).
const STACK_BYTES: usize = 8 * 1024 * 1024;

/// The status of a command line that is no command.
const EXIT_USAGE: u8 = 2;

fn main() -> ExitCode {
    let command = match Command::parse(env::args_os().skip(1)) {
        Ok(command) => command,
        Err(error) => {
            print(
                io::stderr(),
                &format!("error: {error}\n\n{}", Command::USAGE),
            );
            return ExitCode::from(EXIT_USAGE);
        }
    };
    let compiler = thread::Builder::new()
        .name(String::from("hype"))
        .stack_size(STACK_BYTES)
        .spawn(move || run(command));
    match compiler {
        Ok(compiler) => compiler
            .join()
            .unwrap_or_else(|panic| panic::resume_unwind(panic)),
        Err(error) => {
            print(
                io::stderr(),
                &format!("error: no thread to run on: {error}\n"),
            );
            ExitCode::FAILURE
        }
    }
}

fn run(command: Command) -> ExitCode {
    let done = match command {
        Command::Help => {
            print(io::stdout(), Command::USAGE);
            Ok(ExitCode::SUCCESS)
        }
        Command::Check { package } => checked(&package).map(|_| ExitCode::SUCCESS),
        Command::Interpret { package } => program(&package).map(|(session, entry)| {
            let mut report = String::new();
            let status = session.interpret(entry, &mut io::stdout().lock(), &mut report);
            print(io::stderr(), &report);
            status
        }),
        Command::Build {
            package,
            target,
            output,
        } => build(&package, target, output).map(|_| ExitCode::SUCCESS),
        Command::Run { package } => build(&package, None, None).and_then(|executable| {
            execute(&executable).map_err(|error| {
                print(io::stderr(), &format!("{error}\n"));
                ExitCode::FAILURE
            })
        }),
    };
    done.unwrap_or_else(|status| status)
}

/// Reads a package and checks it. With anything wrong, that is printed and the status is a
/// failure.
fn checked(package: &Path) -> Result<(Session, PackageId), ExitCode> {
    let mut session = Session::default();
    let id = match session.load(package) {
        Ok(id) => id,
        Err(error) => {
            print(io::stderr(), &format!("{error}\n"));
            return Err(ExitCode::FAILURE);
        }
    };
    session.check();
    let mut report = String::new();
    if session.report(&mut report) > 0 {
        print(io::stderr(), &report);
        return Err(ExitCode::FAILURE);
    }
    Ok((session, id))
}

/// Reads and checks a package whose program is to run, and finds where it starts. With
/// anything wrong, no `fn main`, or what the compiler does not run yet, that is printed and
/// the status is a failure.
fn program(package: &Path) -> Result<(Session, DefId), ExitCode> {
    let (session, id) = checked(package)?;
    let Some(entry) = session.entry(id) else {
        let main = package.join(Module::FOLDER).join("main");
        let main = main.with_extension(Module::EXTENSION);
        let main = main.strip_prefix(".").unwrap_or(&main).display();
        print(io::stderr(), &format!("{main}: error: no `fn main`\n"));
        return Err(ExitCode::FAILURE);
    };
    if let Some(refusal) = session.not_run_yet() {
        print(io::stderr(), &refusal);
        return Err(ExitCode::FAILURE);
    }
    Ok((session, entry))
}

/// Builds a package's program and writes its executable, whose path is returned. With
/// anything in the way, that is printed and the status is a failure.
fn build(
    package: &Path,
    target: Option<Target>,
    output: Option<PathBuf>,
) -> Result<PathBuf, ExitCode> {
    let (session, entry) = program(package)?;
    let written = target_of(target, host::target()).and_then(|target| {
        let bytes = session.build(entry, target)?;
        let path = match output {
            Some(path) => path,
            None => default_output(package, target)?,
        };
        let failed = |source| BuildError::Output {
            path: path.clone(),
            source,
        };
        if let Some(folder) = path.parent() {
            fs::create_dir_all(folder).map_err(failed)?;
        }
        host::write_executable(&path, &bytes).map_err(failed)?;
        Ok(path)
    });
    written.map_err(|error| {
        print(io::stderr(), &format!("{}\n", session.describe(&error)));
        ExitCode::FAILURE
    })
}

/// What an executable is built for: the target named, and this machine where none is.
fn target_of(named: Option<Target>, host: Option<Target>) -> Result<Target, BuildError> {
    named.or(host).ok_or(BuildError::NoTarget)
}

/// Where an executable goes when no path is named: `build/<target>/<package>` in the
/// package's folder, the package being that folder's name.
fn default_output(package: &Path, target: Target) -> Result<PathBuf, BuildError> {
    let no_name = || BuildError::NoPackageName {
        package: PathBuf::from(package),
    };
    let name = if let Some(name) = package.file_name() {
        name.to_owned()
    } else {
        // `.` and `..` are no name: the folder has one where it is.
        let folder = fs::canonicalize(package).map_err(|source| BuildError::Output {
            path: PathBuf::from(package),
            source,
        })?;
        let name = folder.file_name().map(OsStr::to_owned);
        name.ok_or_else(no_name)?
    };
    let package = package.strip_prefix(".").unwrap_or(package);
    Ok(package.join("build").join(target.to_string()).join(name))
}

/// Runs an executable to its end, with this process's input and outputs, and gives its
/// status.
fn execute(executable: &Path) -> Result<ExitCode, RunError> {
    // A path with no folder would be looked for among the system's programs.
    let path = Path::new(".").join(executable);
    let status = process::Command::new(&path).status();
    let status = status.map_err(|source| RunError::NotStarted {
        path: PathBuf::from(executable),
        source,
    })?;
    let code = status.code().and_then(|code| u8::try_from(code).ok());
    code.map(ExitCode::from).ok_or(RunError::Ended(status))
}

/// Writes `text` in one write. A stream that is closed, as a pipe whose reader left, has no
/// one to tell, and the exit status says the rest.
fn print(mut stream: impl Write, text: &str) {
    let _closed = stream.write_all(text.as_bytes());
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_executable_is_built_for_the_target_named_or_this_machine() {
        let linux = Target::from_name("aarch64-linux").unwrap();
        let macos = Target::from_name("aarch64-macos").unwrap();
        assert_eq!(target_of(Some(linux), Some(macos)).ok(), Some(linux));
        assert_eq!(target_of(Some(linux), None).ok(), Some(linux));
        assert_eq!(target_of(None, Some(macos)).ok(), Some(macos));
        // `hype run`, which names none, on a machine that is none.
        assert!(matches!(target_of(None, None), Err(BuildError::NoTarget)));
    }

    #[test]
    fn an_executable_goes_to_the_build_folder_of_its_package() {
        let linux = Target::from_name("aarch64-linux").unwrap();
        let path = |package: &str| default_output(Path::new(package), linux).unwrap();
        assert_eq!(
            path("games/pong"),
            Path::new("games/pong/build/aarch64-linux/pong")
        );
        assert_eq!(path("./pong"), Path::new("pong/build/aarch64-linux/pong"));
        // The current folder's name is the system's to say: this crate's, in a test.
        assert_eq!(path("."), Path::new("build/aarch64-linux/hype_driver"));
        assert_eq!(
            path("src/.."),
            Path::new("src/../build/aarch64-linux/hype_driver")
        );
    }
}
