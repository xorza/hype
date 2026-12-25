//! The debuggers of the system a test runs on, over an executable the compiler in Hype writes: each
//! stops at a function and at a line, steps by line, and names the stack. Linux has gdb and LLDB. Windows has none of its
//! own, so there it is the library its debuggers read a PDB by. No gate runs these but
//! CI's, as a machine needs no debugger to build the compiler: `cargo gate-debug`.

use std::env::consts::OS;
use std::fs;
use std::path::Path;
use std::process::Command;

use crate::SCRATCH;
use crate::compiler::hype;
use crate::run::printed;

const MAIN: &str = "\
@cold fn add(a: i64, b: i64) -> i64 {
    a + b
}

@cold fn total(count: i64) -> i64 {
    mut sum = 0_i64
    mut at = 0_i64
    while at < count {
        sum = add(sum, at)
        at += 1
    }
    sum
}

fn scaled(of: i64) -> i64 {
    of * 3
}

fn main() {
    scaled(total(3)).drop()
}
";

/// The function and the line of each stop, then of each caller at the last one.
const STOPS: [(&str, u32); 10] = [
    // At the function, past what makes its frame and once, before the loop that no other step is
    // ahead of. Then by line.
    ("main.total", 8),
    ("main.total", 9),
    // Into the call, and out of it, to the step after it, as the sum is where the call gave it.
    ("main.add", 2),
    ("main.total", 10),
    ("main.total", 8),
    // On to a stop at a line, whose callers are two.
    ("main.add", 2),
    ("main.total", 9),
    ("main.main", 20),
    // One whose code stands in the place of its call, and its caller, which are one frame.
    ("main.scaled", 16),
    ("main.main", 20),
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
delete
break main.scaled
continue
frame
up
";

const LLDB: &str = "\
breakpoint set --name main.total
run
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
breakpoint delete --force
breakpoint set --name main.scaled
continue
frame info
up
";

/// What `debugger/lines.ps1` answers: the lines each function's code goes through, in the
/// order it stands in memory.
const LINES: &str = "\
main.add main.hype:1 main.hype:2 main.hype:3 main.hype:2
main.total main.hype:5 main.hype:8 main.hype:13 main.hype:9 main.hype:10
main.main main.hype:19 main.hype:20 main.scaled>main.hype:16,main.hype:20 main.hype:21 \
main.scaled>main.hype:16,main.hype:20
";

/// A debugger that is driven by a script.
#[derive(Clone, Copy)]
struct Debugger {
    program: &'static str,
    script: &'static str,
    /// Before the script's path.
    args: &'static [&'static str],
}

const DEBUGGERS: [Debugger; 2] = [
    Debugger {
        program: "gdb",
        script: GDB,
        args: &["-nx", "-batch", "-x"],
    },
    Debugger {
        program: "lldb",
        script: LLDB,
        args: &["--no-lldbinit", "--batch", "--source"],
    },
];

#[test]
#[ignore = "runs the system's debugger, which CI has"]
fn a_debugger_steps_by_line() {
    let package = SCRATCH.folder(
        "debugger/pong",
        &[
            ("package.hype", b"name = \"mona.pong\"\n"),
            ("src/main.hype", MAIN.as_bytes()),
        ],
    );
    let args = ["build", "--output", "pong.exe"];
    assert_eq!(hype(&package, &args), printed(""));

    // The one place these ask what machine they are on: each system has debuggers of its own.
    match OS {
        "linux" => {
            for debugger in DEBUGGERS {
                check_stops(&package, debugger);
            }
        }
        "macos" => check_stops(&package, DEBUGGERS[1]),
        "windows" => check_lines(&package),
        _ => panic!("no debugger is known for {OS}"),
    }
}

/// Holds a debugger to the stops of the program in `package`.
fn check_stops(package: &Path, debugger: Debugger) {
    let Debugger {
        program,
        script,
        args,
    } = debugger;
    fs::write(package.join("script"), script).unwrap();
    let run = Command::new(program)
        .args(args)
        .args(["script", "./pong.exe"])
        .current_dir(package)
        .output()
        .unwrap_or_else(|error| panic!("{program}: {error}"));
    let text = String::from_utf8_lossy(&run.stdout);
    let stops: Vec<(&str, u32)> = text.lines().filter_map(stop).collect();
    let errors = String::from_utf8_lossy(&run.stderr);
    assert_eq!(stops, STOPS, "{program}: {text}\n{errors}");
}

/// Asks Windows for the lines of the program in `package`.
fn check_lines(package: &Path) {
    let script = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/hype/debugger/lines.ps1");
    let run = Command::new("powershell")
        .args(["-NoProfile", "-ExecutionPolicy", "Bypass", "-File", script])
        .args(["pong.exe", "main.add", "main.total", "main.main"])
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
/// tells of a stop, and is no answer. LLDB has `main.main [inlined] main.scaled` for a function in the
/// place of a call.
fn stop(line: &str) -> Option<(&str, u32)> {
    if !(line.starts_with('#') || line.starts_with("frame #")) {
        return None;
    }
    let (function, place) = line.split_once(" at ")?;
    let function = match function.split_once('`') {
        Some((_, function)) => match function.split_once(" [inlined] ") {
            Some((_, inlined)) => inlined.split(' ').next(),
            None => function.split(' ').next(),
        },
        None => function.strip_suffix(" ()")?.split(' ').next_back(),
    };
    let (_, line) = place.split_once("main.hype:")?;
    let line = line.split(':').next()?;
    Some((function?, line.parse().ok()?))
}
