//! The `hype` executable. It reads the command line and the files, and runs the compiler's
//! stages in order; each stage lives in its own `hyperion_*` crate and does no I/O.

use std::env;
use std::io::{self, Write};
use std::panic;
use std::process::ExitCode;
use std::thread;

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
        Command::Check { package } => {
            let mut session = Session::default();
            if let Err(error) = session.load(&package) {
                print(io::stderr(), &format!("{error}\n"));
                return ExitCode::FAILURE;
            }
            session.check();
            let mut report = String::new();
            let status = session.report(&mut report);
            print(io::stderr(), &report);
            status
        }
    }
}

/// Writes `text` in one write. A stream that is closed, as a pipe whose reader left, has no
/// one to tell, and the exit status says the rest.
fn print(mut stream: impl Write, text: &str) {
    let _closed = stream.write_all(text.as_bytes());
}
