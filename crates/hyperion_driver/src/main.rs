//! The `hype` executable. It reads the command line and the files, and runs the compiler's
//! stages in order; each stage lives in its own `hyperion_*` crate and does no I/O.

use std::env;
use std::io::{self, Write};
use std::panic;
use std::path::Path;
use std::process::ExitCode;
use std::thread;

use hyperion_sema::PackageId;

use crate::command::Command;
use crate::session::Session;

mod command;
mod error;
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
    match command {
        Command::Help => {
            print(io::stdout(), Command::USAGE);
            ExitCode::SUCCESS
        }
        Command::Check { package } => match checked(&package) {
            Ok(_) => ExitCode::SUCCESS,
            Err(status) => status,
        },
        Command::Interpret { package } => {
            let (session, id) = match checked(&package) {
                Ok(checked) => checked,
                Err(status) => return status,
            };
            let Some(entry) = session.entry(id) else {
                let main = package.join("src").join("main.hype");
                let main = main.strip_prefix(".").unwrap_or(&main).display();
                print(io::stderr(), &format!("{main}: error: no `fn main`\n"));
                return ExitCode::FAILURE;
            };
            let mut report = String::new();
            let status = session.interpret(entry, &mut io::stdout().lock(), &mut report);
            print(io::stderr(), &report);
            status
        }
    }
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

/// Writes `text` in one write. A stream that is closed, as a pipe whose reader left, has no
/// one to tell, and the exit status says the rest.
fn print(mut stream: impl Write, text: &str) {
    let _closed = stream.write_all(text.as_bytes());
}
