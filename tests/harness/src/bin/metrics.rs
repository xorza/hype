//! Prints what the programs of a run of the tests took, from the files that `HYPE_METRICS` named for it, or how that differs from
//! what they took in another run.

use std::ffi::OsString;
use std::process::ExitCode;
use std::{env, fs};

use harness::metrics::{Row, compared, summary};

const USAGE: &str =
    "usage: cargo metrics <file>...\n       cargo metrics --against <file> <file>...";

#[expect(
    clippy::print_stdout,
    clippy::print_stderr,
    reason = "it is a program that tells"
)]
fn main() -> ExitCode {
    let mut args: Vec<_> = env::args_os().skip(1).collect();
    let before = (args.first().is_some_and(|arg| arg == "--against") && args.len() > 2)
        .then(|| args.drain(..2).next_back().unwrap());
    if args.is_empty() || args[0].as_encoded_bytes().starts_with(b"--") {
        eprintln!("{USAGE}");
        return ExitCode::from(2);
    }
    let told = || -> Result<String, String> {
        let rows = rows(&args)?;
        Ok(match before {
            Some(before) => compared(&self::rows(&[before])?, &rows),
            None => summary(&rows),
        })
    };
    match told() {
        Ok(text) => {
            print!("{text}");
            ExitCode::SUCCESS
        }
        Err(error) => {
            eprintln!("{error}");
            ExitCode::FAILURE
        }
    }
}

fn rows(paths: &[OsString]) -> Result<Vec<Row>, String> {
    let mut rows = Vec::new();
    for path in paths {
        let shown = path.display();
        let text = fs::read_to_string(path).map_err(|error| format!("{shown}: {error}"))?;
        for line in text.lines() {
            rows.push(line.parse().map_err(|error| format!("{shown}: {error}"))?);
        }
    }
    Ok(rows)
}
