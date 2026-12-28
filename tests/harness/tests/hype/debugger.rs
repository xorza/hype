//! The debuggers of the system a test runs on, over an executable the compiler in Hype writes: each
//! stops at a function and at a line, steps by line, names the stack, and shows what a caller's
//! registers held and what a variable is. Linux has gdb and LLDB. Windows has none of its
//! own, so there it is the libraries its debuggers read a PDB and run a program by. No gate runs these but
//! CI's, as a machine needs no debugger to build the compiler: `cargo gate-debug`.

use std::env::consts::{ARCH, OS};
use std::fmt::Write;
use std::fs;
use std::path::Path;
use std::process::Command;

use crate::SCRATCH;
use crate::compiler::hype;
use crate::run::{output_of, printed};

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

/// Commands to gdb over `debugger/shown.hype`, and what it answers to those that are asked for that.
const GDB_SHOWS: [(&str, &str); 48] = [
    ("set confirm off", ""),
    ("set pagination off", ""),
    ("set debuginfod enabled off", ""),
    ("break main.stop", ""),
    ("run", ""),
    ("up", ""),
    ("print flag", "$1 = true"),
    ("print small", "$2 = -5"),
    ("print half", "$3 = 1.25"),
    ("print limit", "$4 = 1000000"),
    ("print pair", "$5 = (-5, 120 'x')"),
    ("continue", ""),
    ("up", ""),
    ("print *shape", "$6 = main.Shape::Rect{w: 3, h: 4}"),
    (
        "print maybe",
        "$7 = hype.core/option.Option<u32>::Some{value: 9}",
    ),
    ("print *link.value", "$8 = main.Point {x: 8, y: 9.5}"),
    ("continue", ""),
    ("up", ""),
    ("print text", "$9 = \"abc\""),
    ("print list", "$10 = &[i32] [1, 2]"),
    ("print *array", "$11 = [5, 6, 7]"),
    ("print count", "$12 = 5"),
    ("print *vec.start@vec.len", "$13 = [10, 20, 30]"),
    // By line through a loop, whose two names are one.
    ("break main.moving", ""),
    ("continue", ""),
    ("next", ""),
    ("print sum", "$14 = 0"),
    ("next", ""),
    ("print x", "$15 = 2"),
    ("next", ""),
    ("print sum", "$16 = 2"),
    ("next", ""),
    ("print x", "$17 = 3"),
    // What a call whose code stands in its place was given, and its caller.
    ("break main.twice", ""),
    ("continue", ""),
    ("print n", "$18 = 5"),
    ("up", ""),
    ("print a", "$19 = 5"),
    // In the closure.
    ("break main.call", ""),
    ("continue", ""),
    ("step", ""),
    ("print x", "$20 = 3"),
    ("print a", "$21 = 5"),
    ("print by", "$22 = 7"),
    // Behind an address that is in memory.
    ("continue", ""),
    ("up", ""),
    ("print wide.d", "$23 = 44"),
    ("continue", ""),
];

/// The same of LLDB.
const LLDB_SHOWS: [(&str, &str); 42] = [
    ("breakpoint set --name main.stop", ""),
    ("run", ""),
    ("up", ""),
    ("frame variable flag", "(bool) flag = true"),
    ("frame variable half", "(double) half = 1.25"),
    ("frame variable limit", "(long) limit = 1000000"),
    ("continue", ""),
    ("up", ""),
    ("frame variable *shape", "value = (w = 3, h = 4)"),
    ("frame variable maybe", "value = (value = 9)"),
    ("continue", ""),
    ("up", ""),
    (
        "frame variable text.length",
        "(unsigned long) text.length = 3",
    ),
    (
        "frame variable list.data_ptr[1]",
        "(int) list.data_ptr[1] = 2",
    ),
    (
        "frame variable (*array)[1]",
        "(unsigned short) (*array)[1] = 6",
    ),
    ("frame variable count", "(unsigned long) count = 5"),
    ("frame variable vec->len", "(unsigned long) vec->len = 3"),
    ("breakpoint set --name main.moving", ""),
    ("continue", ""),
    ("next", ""),
    ("frame variable sum", "(long) sum = 0"),
    ("next", ""),
    ("frame variable x", "(long) x = 2"),
    ("next", ""),
    ("frame variable sum", "(long) sum = 2"),
    ("next", ""),
    ("frame variable x", "(long) x = 3"),
    ("breakpoint set --name main.twice", ""),
    ("continue", ""),
    ("frame variable n", "(long) n = 5"),
    ("up", ""),
    ("frame variable a", "(long) a = 5"),
    ("breakpoint set --name main.call", ""),
    ("continue", ""),
    ("step", ""),
    ("frame variable x", "(long) x = 3"),
    ("frame variable a", "(long) a = 5"),
    ("frame variable by", "(long) by = 7"),
    ("continue", ""),
    ("up", ""),
    ("frame variable wide.d", "(long) wide.d = 44"),
    ("continue", ""),
];

/// The same of `dbgeng.dll`, which shows an enum and a text by the rules that the PDB has for them.
const ENGINE_SHOWS: [(&str, &str); 57] = [
    (".lines", ""),
    ("l+t", ""),
    ("bp pong!main.stop", ""),
    ("g", ""),
    ("gu", ""),
    ("dx flag", "flag             : true [Type: bool]"),
    ("dx small", "small            : -5 [Type: char]"),
    ("dx half", "half             : 1.250000 [Type: double]"),
    ("dx limit", "limit            : 1000000 [Type: __int64]"),
    ("dx pair", "[+0x004] left             : -5 [Type: char]"),
    ("g", ""),
    ("gu", ""),
    (
        "dx shape",
        "[+0x002] h                : 0x4 [Type: unsigned short]",
    ),
    (
        "dx maybe",
        "maybe            : Some {...} [Type: hype::core::option::Option<u32>]",
    ),
    (
        "dx link.value",
        "[+0x004] y                : 9.500000 [Type: float]",
    ),
    ("g", ""),
    ("gu", ""),
    ("dx text", "text             : \"abc\" [Type: ref$<str$>]"),
    (
        "dx list",
        "list             : {length=0x2} [Type: ref$<slice$<i32> >]",
    ),
    ("dx list", "[1]              : 2 [Type: int]"),
    ("dx *array", "[2]              : 0x7 [Type: unsigned short]"),
    (
        "dx count",
        "count            : 0x5 [Type: unsigned __int64]",
    ),
    (
        "dx vec->len",
        "vec->len         : 0x3 [Type: unsigned __int64]",
    ),
    // What a function was given is there at its first instruction, where the engine stops.
    ("bc *", ""),
    ("bp pong!main.moving", ""),
    ("g", ""),
    (
        "dx of.length",
        "of.length        : 0x2 [Type: unsigned __int64]",
    ),
    ("p", ""),
    ("p", ""),
    ("dx sum", "sum              : 0 [Type: __int64]"),
    ("p", ""),
    ("dx x", "x                : 2 [Type: __int64]"),
    ("p", ""),
    ("p", ""),
    ("dx sum", "sum              : 2 [Type: __int64]"),
    ("p", ""),
    ("dx x", "x                : 3 [Type: __int64]"),
    ("bc *", ""),
    ("bm pong!main.twice", ""),
    ("g", ""),
    ("dx n", "n                : 5 [Type: __int64]"),
    (".frame 1", ""),
    ("dx a", "a                : 5 [Type: __int64]"),
    ("bc *", ""),
    ("bp pong!main.call", ""),
    ("g", ""),
    // Past what makes the frame, and into the closure.
    ("t", ""),
    ("t", ""),
    ("dx x", "x                : 3 [Type: __int64]"),
    ("dx a", "a                : 5 [Type: __int64]"),
    ("dx by", "by               : 7 [Type: __int64]"),
    ("bc *", ""),
    // Behind an address that is in memory.
    ("bp pong!main.stop", ""),
    ("g", ""),
    ("gu", ""),
    ("dx wide.d", "wide.d           : 44 [Type: __int64]"),
    ("g", ""),
];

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
            ("package.hon", b"Package(name: \"mona.pong\")\n"),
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
    let text = run_script(package, debugger, debugger.script);
    let stops: Vec<(&str, u32)> = text.lines().filter_map(stop).collect();
    assert_eq!(stops, STOPS, "{}: {text}", debugger.program);
}

/// What a debugger prints as it runs a script over the program in `package`.
fn run_script(package: &Path, debugger: Debugger, script: &str) -> String {
    let Debugger { program, args, .. } = debugger;
    fs::write(package.join("script"), script).unwrap();
    let mut command = Command::new(program);
    let command = command.args(args).args(["script", "./pong.exe"]);
    let run = output_of(command.current_dir(package), b"");
    let [text, errors] = [&run.stdout, &run.stderr].map(|bytes| String::from_utf8_lossy(bytes));
    format!("{text}\n{errors}")
}

/// The engine of Windows' own debuggers, which each Windows has.
const ENGINE: Debugger = Debugger {
    program: "powershell",
    script: "",
    args: &[
        "-NoProfile",
        "-ExecutionPolicy",
        "Bypass",
        "-File",
        concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/tests/hype/debugger/engine.ps1"
        ),
    ],
};

/// The registers that a call gives back, which `debugger/holds.hype` fills with the numbers from 1001 on.
fn kept_registers() -> Vec<String> {
    match ARCH {
        "x86_64" => ["rbx", "r12", "r13", "r14", "r15"].map(String::from).into(),
        "aarch64" => (19..29).map(|number| format!("x{number}")).collect(),
        _ => panic!("no registers are known for {ARCH}"),
    }
}

#[test]
#[ignore = "runs the system's debugger, which CI has"]
fn a_debugger_shows_what_a_callers_registers_held() {
    let std = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../library/std");
    let manifest = format!(
        "Package(name: \"mona.pong\", has_unsafe: true, allow_unsafe: [\"hype.std\"], \
         dependencies: (std: Path({std:?})))\n"
    );
    let package = SCRATCH.folder(
        "debugger/holds",
        &[
            ("package.hon", manifest.as_bytes()),
            ("src/main.hype", include_bytes!("debugger/holds.hype")),
        ],
    );
    let args = ["build", "--output", "pong.exe"];
    assert_eq!(hype(&package, &args), printed(""));
    match OS {
        "linux" => {
            let [gdb, lldb] = DEBUGGERS;
            check_each_instruction(&package, gdb);
            check_registers(&package, lldb);
        }
        "macos" => check_registers(&package, DEBUGGERS[1]),
        "windows" => {
            let run = output_of(&mut Command::new(package.join("pong.exe")), b"");
            let text = String::from_utf8_lossy(&run.stdout).replace('\r', "");
            assert_eq!(text, "1001\n1002\n1003\n1004\n1005\n");
        }
        _ => panic!("no debugger is known for {OS}"),
    }
}

#[test]
#[ignore = "runs the system's debugger, which CI has"]
fn a_debugger_shows_variables() {
    let std = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../library/std");
    let manifest = format!(
        "Package(name: \"mona.pong\", allow_unsafe: [\"hype.std\"], \
         dependencies: (std: Path({std:?})))\n"
    );
    let package = SCRATCH.folder(
        "debugger/shown",
        &[
            ("package.hon", manifest.as_bytes()),
            ("src/main.hype", include_bytes!("debugger/shown.hype")),
        ],
    );
    let args = ["build", "--output", "pong.exe"];
    assert_eq!(hype(&package, &args), printed(""));
    let [gdb, lldb] = DEBUGGERS;
    match OS {
        "linux" => {
            check_shown(&package, gdb, &GDB_SHOWS);
            check_shown(&package, lldb, &LLDB_SHOWS);
        }
        "macos" => check_shown(&package, lldb, &LLDB_SHOWS),
        "windows" => check_shown(&package, ENGINE, &ENGINE_SHOWS),
        _ => panic!("no debugger is known for {OS}"),
    }
}

/// Holds a debugger to what each command answers: a line of the output that is after that of the
/// command before.
fn check_shown(package: &Path, debugger: Debugger, shows: &[(&str, &str)]) {
    let mut script = String::new();
    for (command, _) in shows {
        writeln!(script, "{command}").unwrap();
    }
    let text = run_script(package, debugger, &script);
    let mut lines = text.lines();
    for (command, answer) in shows {
        assert!(
            answer.is_empty() || lines.any(|line| line.trim() == *answer),
            "{}: `{command}` has no `{answer}`: {text}",
            debugger.program
        );
    }
}

/// Holds gdb to what the registers of `holds` held at each instruction of `inner`, from its first to its return.
fn check_each_instruction(package: &Path, gdb: Debugger) {
    let registers = kept_registers();
    let back = match ARCH {
        "x86_64" => "*(long *)$sp",
        _ => "$lr",
    };
    let mut script = format!(
        "set confirm off\nset pagination off\nset debuginfod enabled off\n\
         set language c\nbreak *'main.inner'\nrun\nset $back = (long){back}\nset $steps = 0\nset $wrong = 0\n"
    );
    let mut is_wrong = String::from("(long)$pc != $back");
    for (register, held) in registers.iter().zip(1001..) {
        write!(is_wrong, " || (long)${register} != {held}").unwrap();
    }
    write!(
        script,
        "while (long)$pc != $back\nup-silently\nif {is_wrong}\nset $wrong = $wrong + 1\nend\n\
         down-silently\nnexti\nset $steps = $steps + 1\nend\n\
         printf \"wrong at %d of many: %d\\n\", $wrong, $steps > 40\n"
    )
    .unwrap();
    let text = run_script(package, gdb, &script);
    assert!(text.contains("wrong at 0 of many: 1\n"), "{text}");
}

/// Holds LLDB to what the registers of `holds` held, from the function that `inner` calls.
fn check_registers(package: &Path, lldb: Debugger) {
    let script = "breakpoint set --name main.leaf\nrun\nup\nup\nregister read\n";
    let text = run_script(package, lldb, script);
    let held: Vec<(String, i64)> = text
        .lines()
        .filter_map(|line| {
            let (name, value) = line.trim().split_once(" = 0x")?;
            let value = value.split(' ').next()?;
            Some((String::from(name), i64::from_str_radix(value, 16).ok()?))
        })
        .filter(|(_, value)| (1001..=1010).contains(value))
        .collect();
    let expected: Vec<(String, i64)> = kept_registers().into_iter().zip(1001..).collect();
    assert_eq!(held, expected, "{text}");
}

/// Asks Windows for the lines of the program in `package`.
fn check_lines(package: &Path) {
    let script = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/hype/debugger/lines.ps1");
    let mut command = Command::new("powershell");
    command.args(["-NoProfile", "-ExecutionPolicy", "Bypass", "-File", script]);
    command.args(["pong.exe", "main.add", "main.total", "main.main"]);
    let run = output_of(command.current_dir(package), b"");
    let text = String::from_utf8_lossy(&run.stdout).replace('\r', "");
    let errors = String::from_utf8_lossy(&run.stderr);
    assert_eq!(text, LINES, "{errors}");
}

/// The function and the line of a frame, as a command that shows one alone prints it: gdb's
/// `#1  0x40017d in main.add (a=1, b=2) at ./src/main.hype:16`, and LLDB's
/// `` frame #1: 0x100000618 pong`main.add(a=1, b=2) + 16 at main.hype:16:5 ``. A line that starts otherwise
/// tells of a stop, and is no answer. LLDB has `main.main [inlined] main.scaled` for a function in the
/// place of a call.
fn stop(line: &str) -> Option<(&str, u32)> {
    if !(line.starts_with('#') || line.starts_with("frame #")) {
        return None;
    }
    let (function, place) = line.split_once(" at ")?;
    let function = match function.split_once('`') {
        Some((_, function)) => match function.split_once(" [inlined] ") {
            Some((_, inlined)) => inlined.split([' ', '(']).next(),
            None => function.split([' ', '(']).next(),
        },
        None => function.split_once(" (")?.0.split(' ').next_back(),
    };
    let (_, line) = place.split_once("main.hype:")?;
    let line = line.split(':').next()?;
    Some((function?, line.parse().ok()?))
}
