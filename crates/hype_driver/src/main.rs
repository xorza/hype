//! The `hype` executable. It reads the command line and the files, and runs the compiler's
//! stages in order; each stage lives in its own `hype_*` crate and does no I/O.

use std::env;
use std::ffi::OsString;
use std::fs;
use std::io::{self, Write};
use std::iter;
use std::panic;
use std::path::{Path, PathBuf};
use std::process::{self, ExitCode};
use std::thread;

use hype_sema::{InstanceId, Module, PackageId};
use hype_target::{Os, Target};

use crate::command::Command;
use crate::error::{BuildError, NoTarget, RunError};
use crate::session::Session;

mod command;
mod error;
mod host;
mod session;
mod system;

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
        .spawn(move || run(command).unwrap_or_else(|status| status));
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

/// Runs a command, to the status `hype` ends with: an error is printed where it is met.
fn run(command: Command) -> Result<ExitCode, ExitCode> {
    match command {
        Command::Help => {
            print(io::stdout(), Command::USAGE);
            Ok(ExitCode::SUCCESS)
        }
        Command::Check { package, target } => {
            checked(&package, target_of(target)?)?;
            Ok(ExitCode::SUCCESS)
        }
        Command::Interpret {
            package,
            target,
            args,
        } => {
            let (session, _, entry) = program(&package, target_of(target)?)?;
            let mut report = String::new();
            let args = iter::once(package.into_os_string()).chain(args);
            let status = session.interpret(entry, args, &mut io::stdout().lock(), &mut report);
            print(io::stderr(), &report);
            Ok(status)
        }
        Command::Build {
            package,
            target,
            output,
        } => {
            build(&package, target_of(target)?, output)?;
            Ok(ExitCode::SUCCESS)
        }
        Command::Run { package, args } => {
            let executable = build(&package, target_of(None)?, None)?;
            execute(&executable, &args).map_err(|error| {
                print(io::stderr(), &format!("{error}\n"));
                ExitCode::FAILURE
            })
        }
    }
}

/// What a program is compiled for: the target named, and this machine where none is. With
/// neither, that is printed and the status is a failure.
fn target_of(named: Option<Target>) -> Result<Target, ExitCode> {
    named.or_else(host::target).ok_or_else(|| {
        print(io::stderr(), &format!("{NoTarget}\n"));
        ExitCode::FAILURE
    })
}

/// Reads a package and checks it for `target`, and prints what there is to tell. With
/// anything wrong, the status is a failure.
fn checked(package: &Path, target: Target) -> Result<(Session, PackageId), ExitCode> {
    let mut session = Session::new(target);
    let id = match session.load(package) {
        Ok(id) => id,
        Err(error) => {
            print(io::stderr(), &format!("{error}\n"));
            return Err(ExitCode::FAILURE);
        }
    };
    session.check();
    let mut report = String::new();
    let errors = session.report(&mut report);
    print(io::stderr(), &report);
    if errors > 0 {
        return Err(ExitCode::FAILURE);
    }
    Ok((session, id))
}

/// Reads and checks a package whose program is to run, and finds where it starts. With
/// anything wrong or no `fn main`, that is printed and the status is a failure.
fn program(package: &Path, target: Target) -> Result<(Session, PackageId, InstanceId), ExitCode> {
    let (session, id) = checked(package, target)?;
    let Some(entry) = session.entry(id) else {
        let main = package.join(Module::FOLDER).join("main");
        let main = main.with_extension(Module::EXTENSION);
        let main = main.strip_prefix(".").unwrap_or(&main).display();
        print(io::stderr(), &format!("{main}: error: no `fn main`\n"));
        return Err(ExitCode::FAILURE);
    };
    Ok((session, id, entry))
}

/// Builds a package's program and writes its executable, whose path is returned. With
/// anything in the way, that is printed and the status is a failure.
fn build(package: &Path, target: Target, output: Option<PathBuf>) -> Result<PathBuf, ExitCode> {
    let (session, id, entry) = program(package, target)?;
    let written = session.build(entry).and_then(|bytes| {
        let path =
            output.unwrap_or_else(|| default_output(package, session.package_name(id), target));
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

/// Where an executable goes when no path is named: `build/<target>/<package>` in the
/// package's folder, `name` the package's part of the name its manifest declares. Windows runs
/// no file whose name does not end in `.exe`.
fn default_output(package: &Path, name: &str, target: Target) -> PathBuf {
    let package = package.strip_prefix(".").unwrap_or(package);
    let folder = package.join("build").join(target.to_string());
    match target.os {
        Os::Linux | Os::Macos => folder.join(name),
        Os::Windows => folder.join(format!("{name}.exe")),
    }
}

/// Runs an executable to its end with `args`, this process's input and outputs, and gives its
/// status.
fn execute(executable: &Path, args: &[OsString]) -> Result<ExitCode, RunError> {
    // A path with no folder would be looked for among the system's programs.
    let path = Path::new(".").join(executable);
    let status = process::Command::new(&path).args(args).status();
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
    fn an_executable_goes_to_the_build_folder_of_its_package() {
        let linux = Target::from_name("aarch64-linux").unwrap();
        let path = |package: &str| default_output(Path::new(package), "game", linux);
        // Under the package's name, whatever its folder's is.
        assert_eq!(
            path("games/pong"),
            Path::new("games/pong/build/aarch64-linux/game")
        );
        assert_eq!(path("./pong"), Path::new("pong/build/aarch64-linux/game"));
        assert_eq!(path("."), Path::new("build/aarch64-linux/game"));
        assert_eq!(path("src/.."), Path::new("src/../build/aarch64-linux/game"));
        let macos = Target::from_name("aarch64-macos").unwrap();
        assert_eq!(
            default_output(Path::new("pong"), "std", macos),
            Path::new("pong/build/aarch64-macos/std")
        );
        let windows = Target::from_name("x86_64-windows").unwrap();
        assert_eq!(
            default_output(Path::new("pong"), "game", windows),
            Path::new("pong/build/x86_64-windows/game.exe")
        );
    }
}
