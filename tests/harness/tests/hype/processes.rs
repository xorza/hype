//! What a program asks of the system it runs on: its arguments, its environment, its streams, other programs
//! and its stack.

use std::ffi::OsStr;
#[cfg(unix)]
use std::fs;
use std::path::Path;
use std::process::Command;

use harness::side_by_side;

use crate::asked::{Compiler, of_both};
use crate::beside::children_beside;
use crate::compiler::hype;
use crate::host::{HOST, LINUX_HOSTS, TARGETS, executable_name};
use crate::program::Program;
use crate::run::{End, Run, ended, ended_into, fed, gave, printed, transcript};

of_both! {
    a_program_with_no_stack_left_says_so,
    #[cfg(all(target_os = "linux", target_arch = "x86_64"))]
    a_large_frame_steps_over_no_guard_page,
    a_program_reads_its_arguments_and_its_environment,
    a_variable_is_found_by_its_name,
    a_child_is_waited_for,
    a_program_reads_its_input,
    #[cfg(unix)]
    a_stream_that_is_closed_is_no_other_file,
    a_print_that_cannot_be_written_panics,
    #[cfg(unix)]
    an_argument_or_a_variable_that_is_not_utf_8_is_an_error,
}

/// A program that prints each argument after its name, twice, then the variable `HYPE_A`.
const ENV_PROGRAM: &str = r#"
use std.env.Env
use std.out.Out

fn print{Out}(text: &Str) {
    Out.write(text.as_bytes()) catch _ { }
    Out.write("\n".as_bytes()) catch _ { }
}

fn print_args{Env, Out}() {
    match Env.args() {
        Ok(args) => {
            for nth in 1..args.len() {
                print(args[nth])
            }
        },
        Err(error) => print(if error.index == 2 { "the second is not UTF-8" } else { "wrong" }),
    }
}

fn main{Env, Out}() {
    print_args()
    print_args()
    print(match Env.var("HYPE_A") {
        Ok(Some(value)) => value,
        Ok(None) => "not set",
        Err(_) => "not UTF-8",
    })
}
"#;

/// A program whose `main` gives back what is wrong with its arguments.
const ARGS_PROGRAM: &str = "
use std.env.ArgsError
use std.env.Env

fn main{Env}() -> Result<u8, ArgsError> {
    let args = Env.args()?
    if args.len() == 1 { 0 } else { 3 }
}
";

/// Runs `program` with `args` and `HYPE_A` as given, by the compiler and as an executable, each to end as `expected`.
fn check_env(
    asked: Compiler,
    group: &str,
    program: &str,
    args: &[&OsStr],
    var: Option<&OsStr>,
    expected: &Run,
) {
    let group = &asked.place(group);
    let program = Program::new(group, "env", program);
    for (target, mut run) in program.everywhere(asked) {
        // The compiler alone has arguments of its own before the program's, and `hype` takes text alone.
        if run.get_program() != program.native().get_program() && !args.is_empty() {
            if asked == Compiler::InHype && args.iter().any(|arg| arg.to_str().is_none()) {
                continue;
            }
            run.arg("--");
        }
        run.args(args);
        run.env_remove("HYPE_A");
        if let Some(value) = var {
            run.env("HYPE_A", value);
        }
        assert_eq!(
            ended(&mut run, &program.above),
            *expected,
            "{target}: {run:?}"
        );
    }
}

fn a_program_reads_its_arguments_and_its_environment(asked: Compiler) {
    let several = ["a", "", "é --target"].map(OsStr::new);
    let one = ["--"].map(OsStr::new);
    let lines = "a\n\né --target\n";
    let failed = Run {
        end: End::Status(3),
        ..printed("")
    };
    let runs: [(&str, &[&OsStr], Option<&str>, Run); 5] = [
        (ENV_PROGRAM, &[], None, printed("not set\n")),
        (
            ENV_PROGRAM,
            &several,
            Some("b=c"),
            printed(&format!("{lines}{lines}b=c\n")),
        ),
        (ENV_PROGRAM, &one, Some(""), printed("--\n--\n\n")),
        // What `main` returns is the status.
        (ARGS_PROGRAM, &[], None, printed("")),
        (ARGS_PROGRAM, &one, None, failed),
    ];
    side_by_side(&runs, |nth, (program, args, var, expected)| {
        let group = format!("env_{nth}");
        check_env(asked, &group, program, args, var.map(OsStr::new), expected);
    });
}

/// The case of a variable's name counts where the system says so: not on Windows, for letters
/// outside ASCII either. A name is the whole of it, and none holds an `=`.
fn a_variable_is_found_by_its_name(asked: Compiler) {
    const PROGRAM: &str = r#"
use std.env.Env
use std.out.Out

fn show{Env, Out}(name: &Str) {
    match Env.var(name) {
        Ok(Some(value)) => Out.print(value),
        Ok(None) => Out.print("none"),
        Err(_) => Out.print("not UTF-8"),
    }
}

fn main{Env, Out}() {
    show("HYPE_É")
    show("Hype_é")
    show("HYPE_")
    show("HYPE_É2")
    show("HYPE_É=a")
    show("")
}
"#;
    let program = Program::new(&asked.place("var"), "var", PROGRAM);
    for (target, mut command) in program.everywhere(asked) {
        let other_case = if target.ends_with("-windows") {
            "a=b"
        } else {
            "none"
        };
        let expected = printed(&format!("a=b\n{other_case}\nnone\nnone\nnone\nnone\n"));
        command.env("HYPE_É", "a=b");
        assert_eq!(ended(&mut command, &program.above), expected, "{command:?}");
    }
}

/// Runs the executable of `children` that was built in its folder `package`: the program starts
/// itself, and checks what each child did.
fn starts_others(package: &Path) {
    const SEEN: &str = "\
both outputs
bytes
a log
19 arguments
variables
each end
more than a pipe holds
late, and stopped
a folder of its own
one that leaves another behind
64 at once
each that does not start
a path of any length
no other file
an input
one
three
";
    let executable = Path::new("build")
        .join(*HOST)
        .join(executable_name("children", *HOST));
    let seen = Run {
        stderr: String::from("two\n"),
        ..printed(SEEN)
    };
    // By a shell, as its path is from the package, where the shell runs. On Unix it is started again
    // with a file more, which no child has, and without an input, and once more where the end of a child
    // would be lost.
    let shells: &[&[&str]] = if cfg!(windows) {
        &[&["cmd", "/c"]]
    } else {
        &[
            &["sh", "-c", "exec \"$0\""],
            &["sh", "-c", "exec \"$0\" 0<&- 7</dev/null"],
            &["sh", "-c", "trap '' CHLD; exec \"$0\""],
        ]
    };
    for shell in shells {
        let mut command = Command::new(shell[0]);
        command.args(&shell[1..]).arg(&executable);
        assert_eq!(ended(&mut command, package), seen, "{shell:?}");
    }
}

#[test]
fn a_program_starts_others() {
    let package = children_beside("children");
    assert_eq!(Compiler::InC.run(&package, &["build"]), printed(""));
    starts_others(&package);

    let run = Compiler::InC.run_program(&package, &[]);
    // What it has none of is a system call on Linux, and a function elsewhere.
    let starts = [
        "error: the interpreter answers no system call",
        "error: the interpreter has no external function",
    ];
    let is_refused = starts.iter().any(|start| run.stderr.starts_with(start));
    assert!(is_refused, "{}", run.stderr);
    assert_eq!(run.end, End::Status(1));
}

fn a_child_is_waited_for(asked: Compiler) {
    const PROGRAM: &str = r#"use core.io_error.IoError
use std.process.{Child, Command, Processes, Streams}

fn main{Processes}() -> Result<(), IoError> {
    let child = Child.start{Processes}(&Command(program: "a", args: &[], vars: &[], folder: None, streams: Streams.Read(&[])))?
}
"#;
    const ERROR: &str = "\
forgotten/src/main.hype:6:1: error: `child` is must-close, and is neither closed nor passed on here
}
^
";
    let Program { above, name } = Program::new(&asked.place("forgotten"), "forgotten", PROGRAM);
    assert_eq!(asked.run(&above, &["check", &name]), gave(1, "", ERROR));
}

fn a_program_reads_its_input(asked: Compiler) {
    const PROGRAM: &str = r#"use core.alloc.Heap
use std.input.In
use core.io_error.IoError
use std.out.Out

fn main{In, Out}(heap: Heap) -> Result<(), IoError> {
    mut first = [0_u8, 0, 0, 0]
    let count = In.read(&mut first)?
    Out.print("${count}: ${first[0]}")
    let rest = In.read_text(heap)?
    Out.print("${rest.len()}: ${rest}")
}
"#;
    let program = Program::new(&asked.place("input"), "input", PROGRAM);
    let long = "é".repeat(5000);
    let text = format!("abcd{long}");
    let bad = Run {
        stderr: String::from("error: not UTF-8\n"),
        end: End::Status(1),
        ..printed("4: 97\n")
    };
    let cases: [(&[u8], Run); 3] = [
        (b"", printed("0: 0\n0: \n")),
        (text.as_bytes(), printed(&format!("4: 97\n10000: {long}\n"))),
        (b"abcd\xff", bad),
    ];
    for (_, mut command) in program.everywhere(asked) {
        for (input, expected) in &cases {
            let given = fed(&mut command, &program.above, input);
            assert_eq!(given, *expected, "{command:?}, {} bytes", input.len());
        }
    }
}

/// The next file opened would have the number of the stream.
#[cfg(unix)]
fn a_stream_that_is_closed_is_no_other_file(asked: Compiler) {
    let program = Program::new(
        &asked.place("closed"),
        "closed",
        "use core.io_error.IoError
use std.fs.{File, Fs, OpenMode}
use std.input.In
use std.out.Out

fn main{Fs, In, Out}() -> Result<(), IoError> {
    let first = File.open{Fs}(\"first\", OpenMode.Write)?
    defer first.close{Fs}()
    let second = File.open{Fs}(\"second\", OpenMode.Write)?
    defer second.close{Fs}()
    first.write{Fs}(\"1\".as_bytes())?
    second.write{Fs}(\"2\".as_bytes())?
    Out.print(\"out\")
    Out.write_error(\"error\\n\".as_bytes())?
    mut room = [0_u8, 0, 0, 0]
    let read = if In.read(&mut room)? == 0 { \"none\" } else { \"some\" }
    first.write{Fs}(read.as_bytes())
}
",
    );
    program.build(asked);
    let above = &program.above;
    for (closed, expected) in [
        ("", gave(0, "out\n", "error\n")),
        ("0<&-", gave(0, "out\n", "error\n")),
        ("1>&-", gave(0, "", "error\n")),
        ("0<&- 1>&- 2>&-", gave(0, "", "")),
    ] {
        let mut command = Command::new("sh");
        command.args(["-c", &format!("exec \"$0\" {closed}")]);
        command.arg(program.executable(*HOST));
        assert_eq!(ended(&mut command, above), expected, "{closed}");
        assert_eq!(fs::read_to_string(above.join("first")).unwrap(), "1none");
        assert_eq!(fs::read_to_string(above.join("second")).unwrap(), "2");
        // The interpreter is the process whose streams these are.
        if asked == Compiler::InHype {
            continue;
        }
        let mut command = Command::new("sh");
        command.args(["-c", &format!("exec \"$0\" closed {closed}")]);
        command.arg(asked.tool("interpret").get_program());
        fs::remove_file(above.join("first")).unwrap();
        assert_eq!(ended(&mut command, above), expected, "{closed}");
        assert_eq!(fs::read_to_string(above.join("first")).unwrap(), "1none");
    }
}

/// The system's own way, on Linux and macOS, is to end the program by a signal.
fn a_print_that_cannot_be_written_panics(asked: Compiler) {
    let program = Program::new(
        &asked.place("unwritten"),
        "unwritten",
        "use core.io_error.IoError
use std.out.Out

fn main{Out}() {
    if Out.write(\"1\".as_bytes()) == Err(IoError.BrokenPipe) {
        Out.write_error(\"nobody reads\\n\".as_bytes()).drop()
    }
    Out.print(1_i64)
}
",
    );
    program.build(asked);
    for mut command in [program.run_by(asked, *HOST), program.native()] {
        let (reader, writer) = std::io::pipe().unwrap();
        drop(reader);
        let error = "\
nobody reads
hype.std/src/out.hype:LL:COL: panic: nothing more is printed: the pipe is closed
";
        let run = ended_into(&mut command, &program.above, writer.into());
        assert_eq!(
            transcript(run),
            transcript(gave(101, "", error)),
            "{command:?}"
        );
    }
}

/// A system whose arguments are bytes alone gives one that is not UTF-8.
#[cfg(unix)]
fn an_argument_or_a_variable_that_is_not_utf_8_is_an_error(asked: Compiler) {
    use std::os::unix::ffi::OsStrExt as _;

    let bytes = OsStr::from_bytes(b"a\xff");
    let told = "the second is not UTF-8\n";
    let args = [OsStr::new("a"), bytes, bytes];
    let given = printed(&format!("{told}{told}not UTF-8\n"));
    check_env(asked, "env_bytes", ENV_PROGRAM, &args, Some(bytes), &given);
    let given = gave(1, "", "error: argument 2 is not UTF-8\n");
    check_env(asked, "env_bytes", ARGS_PROGRAM, &args, None, &given);
}

#[test]
#[ignore = "`cargo gate-self` runs it"]
fn a_program_the_one_in_hype_builds_starts_others() {
    let package = children_beside("self/children");
    let targets = TARGETS.map(|(target, _)| target);
    let built = side_by_side(&targets, |_, target| {
        hype(&package, &["build", "--verify", "--target", target])
    });
    for (target, built) in targets.iter().zip(built) {
        assert_eq!(built, printed(""), "{target}");
    }
    starts_others(&package);
}

/// A program whose stack is full says so and ends as one that panicked, whichever thread's it is and however
/// much of it a function takes at once. Any other fault ends it as the system has it. On Linux a program that
/// loads a library has threads of another kind.
fn a_program_with_no_stack_left_says_so(asked: Compiler) {
    const PROGRAM: &str = "\
use core.cmp.{max, min}
use core.ptr.dangling
use std.env.Env
use std.out.Out
use std.threads.Threads
LIBRARY
fn down(n: u64) -> u64 { if n == 0 { 0 } else { down(n + 1) + 1 } }

fn wide(n: u64) -> u64 {
    let room: Array<u64, 10000> = Array.filled(n)
    if n == 0 { 0 } else { wide(n + 1) + room[usize.from(n % 10000)] }
}

fn here() -> usize {
    mut byte = 0_u8
    let at: *mut u8 = &mut byte
    at.address()
}

fn main{Env, Out, Threads}() {
    Out.print(\"started\")
    CALL
    let args = Env.args() catch _ { return }
    match args[1] {
        \"down\" => { down(1).drop() },
        \"wide\" => { wide(1).drop() },
        \"thread\" => {
            let first = here()
            Threads.run(2, |_| {
                let apart = max(first, here()) - min(first, here())
                // The first thread waits for the other to end the program.
                while apart < 0x100000 && here() != 0 { }
                down(1).drop()
            })
        },
        _ => {
            let nowhere: *mut u64 = dangling()
            unsafe { nowhere.write(1) }
        },
    }
}
";
    let group = &asked.place("stack");
    let mut programs = vec![("alone", *HOST, "", "")];
    for target in &*LINUX_HOSTS {
        programs.push((
            "linked",
            target,
            "unsafe extern \"libc.so.6\" fn getpid() -> i32\n",
            "unsafe { getpid() }.drop()",
        ));
    }
    for (name, target, library, call) in programs {
        let main = PROGRAM.replace("LIBRARY\n", library).replace("CALL", call);
        let text = format!(
            "//- package.hon\nPackage(name: \"corpus.{name}\", has_unsafe: true, \
             allow_unsafe: [\"hype.std\"], \
             dependencies: (std: Path(\"{{repo}}/library/std\")))\n\
             //- src/main.hype\n{main}"
        );
        let program = Program::of_case(group, name, &text);
        assert_eq!(program.build_for(asked, target), printed(""));
        for how in ["down", "wide", "thread"] {
            assert_eq!(
                ended(program.native_of(target).arg(how), &program.above),
                gave(101, "started\n", "panic: out of stack\n"),
                "{name} {target} {how}"
            );
        }
        let faulted = ended(program.native_of(target).arg("nowhere"), &program.above);
        assert_eq!((faulted.end, &*faulted.stderr), (End::FAULT, ""), "{name}");
    }
}

/// What lies below the page that guards a thread's stack is mapped here, so a frame that steps over the page writes there
/// and nothing tells.
#[cfg(all(target_os = "linux", target_arch = "x86_64"))]
fn a_large_frame_steps_over_no_guard_page(asked: Compiler) {
    const PROGRAM: &str = r#"
use core.cmp.{max, min}
use core.panic.assert
use std.out.Out
use std.threads.Threads

@intrinsic
unsafe fn syscall(number: usize, a: usize, b: usize, c: usize, d: usize, e: usize, f: usize) -> isize

comptime WORDS: usize = WORD_COUNT
comptime PAGE: usize = 4096
// A thread of `std` has so much of a stack, and a page below it that nothing reads or writes.
comptime STACK: usize = 0x80_0000
comptime BELOW: usize = 0x40_0000

fn here() -> usize {
    mut byte = 0_u8
    let at: *mut u8 = &mut byte
    at.address()
}

fn map_below(start: usize, end: usize) {
    if start < end {
        // MAP_FIXED_NOREPLACE keeps the test from replacing an unrelated mapping.
        let placed = unsafe { syscall(9, start, end - start, 3, 0x10_0022, !0_usize, 0) }
        assert(placed == isize.wrapping_from(start))
    }
}

fn down{Out}(guard: usize, n: u64) -> u64 {
    if here() < guard {
        Out.print("below the guard page with no fault")
        return 0
    }
    let rest = down(guard, n + 1)
    let room: Array<u64, WORDS> = Array.filled(rest)
    room[usize.from(n % 8192)]
}

fn main{Out, Threads}() {
    let first = here()
    Threads.run(2, |_| {
        let top = (here() + PAGE - 1) / PAGE * PAGE
        // The first thread, whose stack has no such page, waits for the other to end the program.
        while max(first, top) - min(first, top) < PAGE * 2 && here() != 0 { }
        let guard = top - STACK - PAGE
        // The alternate signal stack may already occupy part of this range.
        mut stack = [0_usize, 0, 0]
        let at: *mut usize = &mut stack[0]
        assert(unsafe { syscall(131, 0, at.address(), 0, 0, 0, 0) } == 0)
        map_below(guard - BELOW, min(guard, stack[0]))
        map_below(max(guard - BELOW, stack[0] + stack[2]), guard)
        down(guard, 0).drop()
        // `exit_group`.
        unsafe { syscall(231, 0, 0, 0, 0, 0, 0) }.drop()
    })
}
"#;
    side_by_side(&["8192", "12288", "16384"], |_, words| {
        let main = PROGRAM.replace("WORD_COUNT", words);
        let name = format!("guard_{words}");
        let text = format!(
            "//- package.hon\nPackage(name: \"corpus.{name}\", has_unsafe: true, \
             allow_unsafe: [\"hype.std\"], \
             dependencies: (std: Path(\"{{repo}}/library/std\")))\n\
             //- src/main.hype\n{main}"
        );
        let program = Program::of_case(&asked.place("guard"), &name, &text);
        assert_eq!(program.build_for(asked, *HOST), printed(""));
        let run = ended(&mut program.native(), &program.above);
        assert_eq!(run, gave(101, "", "panic: out of stack\n"), "{words}");
    });
}
