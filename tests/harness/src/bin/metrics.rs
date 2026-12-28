//! Prints what the programs of a run of the tests took, from the files that `HYPE_METRICS` named for it.

use std::process::ExitCode;
use std::{env, fs};

use harness::metrics::{Row, summary};

#[expect(
    clippy::print_stdout,
    clippy::print_stderr,
    reason = "it is a program that tells"
)]
fn main() -> ExitCode {
    let paths: Vec<_> = env::args_os().skip(1).collect();
    if paths.is_empty() {
        eprintln!("usage: cargo metrics <file>...");
        return ExitCode::from(2);
    }
    let mut rows: Vec<Row> = Vec::new();
    for path in paths {
        let shown = path.display();
        let text = match fs::read_to_string(&path) {
            Ok(text) => text,
            Err(error) => {
                eprintln!("{shown}: {error}");
                return ExitCode::FAILURE;
            }
        };
        for line in text.lines() {
            match line.parse() {
                Ok(row) => rows.push(row),
                Err(error) => {
                    eprintln!("{shown}: {error}");
                    return ExitCode::FAILURE;
                }
            }
        }
    }
    print!("{}", summary(&rows));
    ExitCode::SUCCESS
}
