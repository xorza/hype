//! The `hype` executable. It reads the command line and the files, and runs the compiler's
//! stages in order; each stage lives in its own `hype_*` crate and does no I/O.

use std::env;
use std::ffi::OsString;
use std::fs;
use std::io::{self, Write};
use std::iter;
use std::num::NonZero;
use std::panic;
use std::path::{Path, PathBuf};
use std::process::{self, ExitCode};
use std::thread;

use hype_link::Linked;
use hype_sema::{InstanceId, Module, PackageId};
use hype_target::{Os, Target};

use crate::command::{Command, DebugInfo, Dump, FmtOf};
use crate::error::{BuildError, LoadError, NoTarget, RunError};
use crate::fmt_run::FmtMode;
use crate::session::Session;
use crate::test_run::PackageTests;

mod asked;
mod command;
mod error;
mod fmt_run;
mod host;
mod package_files;
mod package_loader;
mod session;
mod system;
mod test_report;
mod test_run;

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
        Command::Fmt(of) => {
            let well = match of {
                FmtOf::Write { package } => fmt_run::format_packages(&package, FmtMode::Write),
                FmtOf::Check { package } => fmt_run::format_packages(&package, FmtMode::Check),
                FmtOf::Stdin => {
                    fmt_run::format_stream(&mut io::stdin(), &mut io::stdout(), &mut io::stderr())
                }
            };
            let is_well = well.map_err(|error| not_read(&error))?;
            Ok(if is_well {
                ExitCode::SUCCESS
            } else {
                ExitCode::FAILURE
            })
        }
        Command::Check {
            package,
            target,
            dump,
        } => {
            let mut hir = String::new();
            let is_hir = dump == Some(Dump::Hir);
            let target = target_of(target)?;
            let packages = asked::packages(&package).map_err(|error| not_read(&error))?;
            let (session, _) = checked(&packages, target, is_hir.then_some(&mut hir))?;
            print(io::stdout(), &hir);
            if dump == Some(Dump::Mir) {
                print(io::stdout(), &session.mir());
            }
            Ok(ExitCode::SUCCESS)
        }
        Command::Interpret {
            package,
            target,
            args,
        } => {
            let target = target_of(target)?;
            let package = asked::program(&package).map_err(|error| not_read(&error))?;
            let (session, _, entry) = program(&package, target)?;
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
            debug_info,
        } => {
            let target = target_of(target)?;
            let packages = if output.is_some() {
                asked::program(&package).map(|package| vec![package])
            } else {
                asked::programs(&package)
            };
            // Each is a program of its own, so an executable is the same bytes whether its package
            // is built alone or with the others.
            for package in packages.map_err(|error| not_read(&error))? {
                let (session, id, entry) = program(&package, target)?;
                let output = output
                    .clone()
                    .unwrap_or_else(|| default_output(&package, session.package_name(id), target));
                write_executable(&session, entry, output, debug_info)?;
            }
            Ok(ExitCode::SUCCESS)
        }
        Command::Test {
            package,
            only,
            jobs,
        } => test(&package, only.as_deref(), jobs),
        Command::Run { package, args } => {
            let target = target_of(None)?;
            let package = asked::program(&package).map_err(|error| not_read(&error))?;
            let (session, id, entry) = program(&package, target)?;
            let output = default_output(&package, session.package_name(id), target);
            let executable = write_executable(&session, entry, output, DebugInfo::Keep)?;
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

/// Reads the packages in the folders `packages` and checks them for `target` as one program, and
/// prints what there is to tell. Its bodies are appended to `hir`, where one is given. With
/// anything wrong, the status is a failure.
fn checked(
    packages: &[PathBuf],
    target: Target,
    hir: Option<&mut String>,
) -> Result<(Session, Vec<PackageId>), ExitCode> {
    let mut session = Session::new(target);
    let ids = session.load(packages).map_err(|error| not_read(&error))?;
    session.check(hir);
    let mut report = String::new();
    let errors = session.report(&mut report);
    print(io::stderr(), &report);
    if errors > 0 {
        return Err(ExitCode::FAILURE);
    }
    Ok((session, ids))
}

/// Prints why a file could not be read or written.
fn not_read(error: &LoadError) -> ExitCode {
    print(io::stderr(), &format!("{error}\n"));
    ExitCode::FAILURE
}

/// Reads and checks a package whose program is to run, and finds where it starts. With
/// anything wrong or no `fn main`, that is printed and the status is a failure.
fn program(package: &Path, target: Target) -> Result<(Session, PackageId, InstanceId), ExitCode> {
    let (session, ids) = checked(&[PathBuf::from(package)], target, None)?;
    let id = ids[0];
    let Some(entry) = session.entry(id) else {
        let main = package.join(Module::FOLDER).join("main");
        let main = main.with_extension(Module::EXTENSION);
        let main = main.strip_prefix(".").unwrap_or(&main).display();
        print(io::stderr(), &format!("{main}: error: no `fn main`\n"));
        return Err(ExitCode::FAILURE);
    };
    Ok((session, id, entry))
}

/// Compiles the program from `entry` and writes its executable to `path`, which is returned,
/// and what a debugger reads beside it.
/// With anything in the way, that is printed and the status is a failure.
fn write_executable(
    session: &Session,
    entry: InstanceId,
    path: PathBuf,
    debug_info: DebugInfo,
) -> Result<PathBuf, ExitCode> {
    // Text, as the executable states it: what is not UTF-8 is replaced, in both places.
    let name = path.file_name().unwrap_or_default().to_string_lossy();
    let pdb_name = format!("{}.pdb", name.strip_suffix(".exe").unwrap_or(&name));
    let linked = session.build(entry, debug_info, &pdb_name);
    let written = linked.and_then(|Linked { executable, pdb }| {
        let failed = |source| BuildError::Output {
            path: path.clone(),
            source,
        };
        if let Some(folder) = path.parent() {
            fs::create_dir_all(folder).map_err(failed)?;
        }
        if let Some(pdb) = pdb {
            fs::write(path.with_file_name(&pdb_name), pdb).map_err(failed)?;
        }
        host::write_executable(&path, &executable).map_err(failed)
    });
    written.map_err(|error| {
        print(io::stderr(), &format!("{}\n", session.describe(&error)));
        ExitCode::FAILURE
    })?;
    Ok(path)
}

/// Runs the tests of the packages of `folder` whose name holds `only`, `jobs` at once. The status
/// is a failure where one fails, or where none has such a name.
fn test(
    folder: &Path,
    only: Option<&str>,
    jobs: Option<NonZero<usize>>,
) -> Result<ExitCode, ExitCode> {
    let target = target_of(None)?;
    let folders = asked::packages(folder).map_err(|error| not_read(&error))?;
    let (session, ids) = checked(&folders, target, None)?;
    let mut packages = Vec::new();
    let mut left_out = 0;
    for (folder, id) in folders.into_iter().zip(ids) {
        let Some((mut names, entry)) = session.tests(id) else {
            continue;
        };
        let count = names.len();
        names.retain(|name| only.is_none_or(|only| name.contains(only)));
        left_out += count - names.len();
        if names.is_empty() {
            continue;
        }
        // No package's name holds a `.`, so no program is written over.
        let name = format!("{}.test", session.package_name(id));
        let output = default_output(&folder, &name, target);
        packages.push(PackageTests {
            names,
            executable: write_executable(&session, entry, output, DebugInfo::Keep)?,
            folder,
        });
    }
    if let Some(only) = only
        && packages.is_empty()
    {
        print(
            io::stderr(),
            &format!("error: no test's name holds `{only}`\n"),
        );
        return Err(ExitCode::FAILURE);
    }
    let jobs = jobs.or_else(|| thread::available_parallelism().ok());
    let jobs = jobs.unwrap_or(NonZero::<usize>::MIN);
    let (out, err) = (&mut io::stdout(), &mut io::stderr());
    Ok(if test_run::run(&packages, left_out, jobs, out, err) {
        ExitCode::SUCCESS
    } else {
        ExitCode::FAILURE
    })
}

/// Where an executable goes when no path is named: `build/<target>/<name>` in the package's
/// folder, `name` the package's part of the name its manifest declares, and `.test` after it
/// where it holds the tests. Windows runs no file whose name does not end in `.exe`.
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
