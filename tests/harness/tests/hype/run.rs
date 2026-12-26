//! What a run of a program gives, and how a test writes what it is to give.

use std::fmt::Write as _;
use std::io::Write as _;
use std::path::{MAIN_SEPARATOR_STR, Path};
use std::process::{Command, Output, Stdio};

/// What one run of a program gave. Paths in `stderr` are written with `/` on every system.
#[derive(Debug, PartialEq, Eq)]
pub(crate) struct Run {
    pub(crate) status: Option<i32>,
    pub(crate) stdout: String,
    pub(crate) stderr: String,
}

impl Run {
    /// Whether a path was missing, or a file where a folder was needed. The bootstrap tells the system's
    /// error number, and Hype `NotFound` or `NotAFolder` of `core.io_error`.
    pub(crate) fn is_unread(&self) -> bool {
        let words = [
            " (os error ",
            ": error: no such file or folder\n",
            ": error: not a folder\n",
        ];
        words.iter().any(|words| self.stderr.contains(words))
    }
}

/// The transcript of a run that says nothing and ends well.
pub(crate) const WELL: &str = "--- status 0\n";

/// What a command run from `folder` gave, with an empty input.
pub(crate) fn ended(command: &mut Command, folder: &Path) -> Run {
    run_of(command.current_dir(folder).output().unwrap())
}

/// What a command run from `folder` gave that has `input` to read.
pub(crate) fn fed(command: &mut Command, folder: &Path, input: &[u8]) -> Run {
    let command = command.current_dir(folder).stdin(Stdio::piped());
    let command = command.stdout(Stdio::piped()).stderr(Stdio::piped());
    let mut child = command.spawn().unwrap();
    // Less than a pipe holds, so it is taken whether or not anything is read.
    child.stdin.take().unwrap().write_all(input).unwrap();
    run_of(child.wait_with_output().unwrap())
}

pub(crate) fn run_of(output: Output) -> Run {
    Run {
        status: output.status.code(),
        stdout: String::from_utf8(output.stdout).unwrap(),
        stderr: diagnostic_paths(
            String::from_utf8(output.stderr).unwrap(),
            MAIN_SEPARATOR_STR,
        ),
    }
}

// Source excerpts and messages can contain backslashes, including escape sequences.
fn diagnostic_paths(text: String, separator: &str) -> String {
    if separator == "/" || !text.contains(separator) {
        return text;
    }
    let mut out = String::with_capacity(text.len());
    for line in text.split_inclusive('\n') {
        if let Some((location, message)) = line.split_once(": ")
            && ["error: ", "warning: ", "note: ", "panic: "]
                .iter()
                .any(|kind| message.starts_with(kind))
        {
            out.push_str(&location.replace(separator, "/"));
            out.push_str(": ");
            // A location can point at another file in the message. The compiler
            // quotes filenames and prints dependency cycles as a chain of paths.
            for (i, part) in message.split_inclusive('`').enumerate() {
                let quoted_path = i % 2 == 1
                    && part
                        .split_once(separator)
                        .is_some_and(|(first, _)| !first.is_empty() && !first.contains('/'));
                if quoted_path || part.contains(" -> ") {
                    out.push_str(&part.replace(separator, "/"));
                } else {
                    out.push_str(part);
                }
            }
        } else {
            out.push_str(line);
        }
    }
    out
}

#[test]
fn only_paths_in_diagnostics_take_the_common_separator() {
    let text = "src\\main.hype:2:5: error: invalid escape `\\z`\n    panic(\"\\n\")\n";
    assert_eq!(
        diagnostic_paths(text.to_owned(), "\\"),
        "src/main.hype:2:5: error: invalid escape `\\z`\n    panic(\"\\n\")\n"
    );
    assert_eq!(diagnostic_paths(text.to_owned(), "/"), text);
    let messages = concat!(
        "src\\world.hype:1:4: error: `map` is also the module in `src\\world\\map.hype`\n",
        "package.hype: error: the package depends on itself: . -> ..\\b -> .\n",
        "C:\\a\\f: error: see `C:\\a\\some folder/files` and `src/\\u{0007}.hype`\n",
    );
    assert_eq!(
        diagnostic_paths(messages.to_owned(), "\\"),
        concat!(
            "src/world.hype:1:4: error: `map` is also the module in `src/world/map.hype`\n",
            "package.hype: error: the package depends on itself: . -> ../b -> .\n",
            "C:/a/f: error: see `C:/a/some folder/files` and `src/\\u{0007}.hype`\n",
        )
    );
}

/// What a run that ended by itself gives.
pub(crate) fn gave(status: i32, stdout: &str, stderr: &str) -> Run {
    Run {
        status: Some(status),
        stdout: String::from(stdout),
        stderr: String::from(stderr),
    }
}

/// What a run that prints `stdout` and ends well gives.
pub(crate) fn printed(stdout: &str) -> Run {
    gave(0, stdout, "")
}

/// What a run gave, as an expectation holds it: what it printed, what the compiler or the
/// program said of how it ended, and the status.
pub(crate) fn transcript(run: Run) -> String {
    let mut text = run.stdout;
    if !run.stderr.is_empty() {
        text.push_str("--- stderr\n");
        text.push_str(&run.stderr);
    }
    let Some(status) = run.status else {
        panic!("a signal ends the program, which printed:\n{text}");
    };
    writeln!(text, "--- status {status}").unwrap();
    text
}
