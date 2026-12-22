//! The debugger of the system a test runs on, over an executable `hype build` writes: it stops
//! at a function and at a line, steps by line, and names the stack. Windows has none of its
//! own, so there it is the library its debuggers read a PDB by. No gate runs these but
//! CI's, as a machine needs no debugger to build the compiler: `cargo gate-debug`.

use std::env::consts::OS;
use std::fs;
use std::path::Path;
use std::process::Command;
use std::sync::LazyLock;

use hype_corpus::Scratch;

/// A folder of its own, as Cargo runs one file of tests after another.
static SCRATCH: LazyLock<Scratch> =
    LazyLock::new(|| Scratch::lock(&Path::new(env!("CARGO_TARGET_TMPDIR")).join("debugger")));

const MAIN: &str = "\
fn add(a: i64, b: i64) -> i64 {
    a + b
}

fn total(count: i64) -> i64 {
    mut sum = 0_i64
    mut at = 0_i64
    while at < count {
        sum = add(sum, at)
        at += 1
    }
    sum
}

fn main() {
    total(3).drop()
}
";

/// The function and the line of each stop, then of each caller at the last one.
const STOPS: [(&str, u32); 10] = [
    // At the function, past what makes its frame, then by line.
    ("main.total", 6),
    ("main.total", 7),
    ("main.total", 8),
    ("main.total", 9),
    // Into the call, and out of it.
    ("main.add", 2),
    ("main.total", 9),
    ("main.total", 10),
    // On to a stop at a line, whose callers are two.
    ("main.add", 2),
    ("main.total", 9),
    ("main.main", 16),
];

const GDB: &str = "\
set confirm off
set pagination off
set debuginfod enabled off
break main.total
run
frame
next
frame
next
frame
next
frame
step
frame
finish
frame
next
frame
break src/main.hype:2
continue
frame
up
up
";

const LLDB: &str = "\
breakpoint set --name main.total
run
frame info
next
frame info
next
frame info
next
frame info
step
frame info
finish
frame info
next
frame info
breakpoint set --file src/main.hype --line 2
continue
frame info
up
up
";

/// What `debugger/lines.ps1` answers: the lines each function's code goes through, in the
/// order it stands in memory.
const LINES: &str = "\
main.add main.hype:1 main.hype:2 main.hype:3 main.hype:2
main.total main.hype:5 main.hype:6 main.hype:7 main.hype:8 main.hype:9 main.hype:10 main.hype:12 \
main.hype:13 main.hype:10
";

#[test]
#[ignore = "runs the system's debugger, which CI has"]
fn a_debugger_steps_by_line() {
    let package = SCRATCH.folder(
        "pong",
        &[
            ("package.hype", b"name = \"mona.pong\"\n"),
            ("src/main.hype", MAIN.as_bytes()),
        ],
    );
    let built = Command::new(env!("CARGO_BIN_EXE_hype"))
        .args(["build", "--output", "pong.exe"])
        .current_dir(&package)
        .status()
        .unwrap();
    assert!(built.success());

    // The one place these ask what machine they are on: each system has a debugger of its own.
    let (program, script, args): (_, _, &[&str]) = match OS {
        "linux" => ("gdb", GDB, &["-nx", "-batch", "-x"]),
        "macos" => ("lldb", LLDB, &["--no-lldbinit", "--batch", "--source"]),
        "windows" => return check_lines(&package),
        _ => panic!("no debugger is known for {OS}"),
    };
    fs::write(package.join("script"), script).unwrap();
    let run = Command::new(program)
        .args(args)
        .args(["script", "./pong.exe"])
        .current_dir(&package)
        .output()
        .unwrap_or_else(|error| panic!("{program}: {error}"));
    let text = String::from_utf8_lossy(&run.stdout);
    let stops: Vec<(&str, u32)> = text.lines().filter_map(stop).collect();
    let errors = String::from_utf8_lossy(&run.stderr);
    assert_eq!(stops, STOPS, "{text}\n{errors}");
}

/// Asks Windows for the lines of the program in `package`.
fn check_lines(package: &Path) {
    let script = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/debugger/lines.ps1");
    let run = Command::new("powershell")
        .args(["-NoProfile", "-ExecutionPolicy", "Bypass", "-File", script])
        .args(["pong.exe", "main.add", "main.total"])
        .current_dir(package)
        .output()
        .unwrap();
    let text = String::from_utf8_lossy(&run.stdout).replace('\r', "");
    let errors = String::from_utf8_lossy(&run.stderr);
    assert_eq!(text, LINES, "{errors}");
}

/// The function and the line of a frame, as a command that shows one alone prints it: gdb's
/// `#1  0x40017d in main.main () at ./src/main.hype:16`, and LLDB's
/// `` frame #1: 0x100000618 pong`main.main + 16 at main.hype:16:5 ``. A line that starts otherwise
/// tells of a stop, and is no answer.
fn stop(line: &str) -> Option<(&str, u32)> {
    if !(line.starts_with('#') || line.starts_with("frame #")) {
        return None;
    }
    let (function, place) = line.split_once(" at ")?;
    let function = match function.split_once('`') {
        Some((_, function)) => function.split(' ').next(),
        None => function.strip_suffix(" ()")?.split(' ').next_back(),
    };
    let (_, line) = place.split_once("main.hype:")?;
    let line = line.split(':').next()?;
    Some((function?, line.parse().ok()?))
}
