//! `hype` as a user runs it: the executable, a package on disk, what it prints and the status
//! it ends with.

use std::collections::HashMap;
use std::env::consts::{ARCH, OS};
use std::ffi::OsStr;
use std::fmt::Write as _;
use std::fs;
use std::io::Write as _;
use std::path::{MAIN_SEPARATOR_STR, Path, PathBuf};
use std::process::{Command, Output, Stdio};
use std::sync::{LazyLock, Mutex};

use hype_corpus::{
    Fixture, Mode, Outcome, Scratch, Suite, hype_files, repository, side_by_side, tests_folder,
};

mod debug_info;
mod debugger;
mod formatter;
mod self_hosted;

/// A test function is handed nothing, so what they share is a static.
static SCRATCH: LazyLock<Scratch> =
    LazyLock::new(|| Scratch::lock(Path::new(env!("CARGO_TARGET_TMPDIR"))));

/// What one run of `hype` gave. Paths in `stderr` are written with `/` on every system.
#[derive(Debug, PartialEq, Eq)]
struct Run {
    status: Option<i32>,
    stdout: String,
    stderr: String,
}

fn hype(folder: &Path, args: &[&str]) -> Run {
    ended(Command::new(env!("CARGO_BIN_EXE_hype")).args(args), folder)
}

/// What a command run from `folder` gave, with an empty input.
fn ended(command: &mut Command, folder: &Path) -> Run {
    run_of(command.current_dir(folder).output().unwrap())
}

/// What a command run from `folder` gave that has `input` to read.
fn fed(command: &mut Command, folder: &Path, input: &[u8]) -> Run {
    let command = command.current_dir(folder).stdin(Stdio::piped());
    let command = command.stdout(Stdio::piped()).stderr(Stdio::piped());
    let mut child = command.spawn().unwrap();
    // Less than a pipe holds, so it is taken whether or not anything is read.
    child.stdin.take().unwrap().write_all(input).unwrap();
    run_of(child.wait_with_output().unwrap())
}

fn run_of(output: Output) -> Run {
    Run {
        status: output.status.code(),
        stdout: String::from_utf8(output.stdout).unwrap(),
        stderr: String::from_utf8(output.stderr)
            .unwrap()
            .replace(MAIN_SEPARATOR_STR, "/"),
    }
}

fn packages() -> PathBuf {
    tests_folder().join("packages")
}

const USAGE: &str = "\
Usage: hype <command> [package] [options] [-- arguments]

Commands:
  check        Report every error in a package
  interpret    Run a package's program in the compiler
  build        Compile a package's program to an executable
  run          Build a package's program for this machine and run it
  test         Run a package's tests on this machine
  help         Print this text

Options of check, interpret and build:
  --target <arch>-<os>    What the program is compiled for, as aarch64-linux: this machine
                          where none is named

Options of build:
  --output <path>         Where the executable is written: build/<target>/<package> in the
                          package where none is named

Options of test:
  --only <text>           The tests to run: those whose name, as world.map.reads_a_row, holds
                          the text
  --jobs <count>          How many run at once: as many as this machine has processors where
                          no count is given

What follows `--` goes to the program that interpret or run starts.

A package is a folder with a `package.hype` and a `src`: the current folder where none is named.
In the folder of a `workspace.hype`, a command takes each package it lists; interpret and run take
the one that has a program.
";

const WINDOWS: &str = "x86_64-windows";

/// The targets an executable is written for, each with what its file starts with: the
/// mark of the format its system runs, up to the machine it is for.
const TARGETS: [(&str, &[u8]); 4] = [
    (
        "aarch64-linux",
        b"\x7fELF\x02\x01\x01\0\0\0\0\0\0\0\0\0\x02\0\xb7\0",
    ),
    ("aarch64-macos", &[0xcf, 0xfa, 0xed, 0xfe, 0x0c, 0, 0, 0x01]),
    (
        "x86_64-linux",
        b"\x7fELF\x02\x01\x01\0\0\0\0\0\0\0\0\0\x02\0\x3e\0",
    ),
    // Its header is where the 32 bits at 60 say, at 64.
    (
        WINDOWS,
        b"MZ\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\
          \x40\0\0\0PE\0\0\x64\x86",
    ),
];

/// The file of an executable for `target` in its folder, where no other name is given.
fn executable_name(name: &str, target: &str) -> String {
    if target.ends_with("windows") {
        format!("{name}.exe")
    } else {
        String::from(name)
    }
}

#[test]
fn a_package_with_nothing_wrong_prints_nothing() {
    let silent = Run {
        status: Some(0),
        stdout: String::new(),
        stderr: String::new(),
    };
    // It holds `src/notes.txt`, which is no source file and is not read.
    assert_eq!(hype(&packages(), &["check", "clean"]), silent);
    assert_eq!(hype(&packages().join("clean"), &["check"]), silent);
    assert_eq!(hype(&packages().join("clean"), &["check", "."]), silent);
    // The standard library too, which a case of `tests/run` names.
    let library = repository().join("library");
    assert_eq!(hype(&library, &["check", "std"]), silent);
}

#[test]
fn every_error_of_a_package_prints_in_one_order() {
    // The manifest, then each folder's files by name, then its folders: `src/b.hype` is
    // read, has no error, and stands before `src/a/deep.hype`.
    let expected = "\
errors/package.hype:1:10: error: expected `true` or `false`
unsafe = maybe
         ^^^^^
errors/package.hype:2:8: error: a package's name is an owner and a package, as `\"mona.game\"`: each a lowercase letter, then lowercase letters, digits and `_`, 32 at most
name = \"game\"
       ^^^^^^
errors/package.hype:3:1: error: a manifest has no key of this name
title = \"Game\"
^^^^^
errors/src/a.hype:2:19: error: expected `,` or `)`, found the end of the line
    let x = (1 + 2
                  ^
errors/src/a/deep.hype:1:12: error: expected the end of the line, found a name
fn f() { a b }
           ^
";
    assert_eq!(
        hype(&packages(), &["check", "errors"]),
        Run {
            status: Some(1),
            stdout: String::new(),
            stderr: String::from(expected),
        }
    );
    // From inside the package a file is named from there, by `.` or by nothing.
    let inside = expected.replace("errors/", "");
    for args in [&["check"][..], &["check", "."]] {
        let run = hype(&packages().join("errors"), args);
        assert_eq!(run.stderr, inside);
        assert_eq!(run.status, Some(1));
    }
}

#[test]
fn a_package_that_parses_is_checked() {
    // By file in the order read, in a file by place, a note after its error.
    let expected = "\
mistyped/src/main.hype:4:23: error: expected `bool`, found `u8`
    let level: bool = map.load(1)
                      ^^^^^^^^^^^
mistyped/src/main.hype:5:9: error: `secret` is private to its module
    map.secret()
        ^^^^^^
mistyped/src/world/map.hype:5:4: note: declared here
fn secret() { }
   ^^^^^^
mistyped/src/main.hype:6:5: error: this value is not used: `.drop()` discards it
    level
    ^^^^^
mistyped/src/world/map.hype:2:13: error: expected `u8`, found a float
    level + 1.5
            ^^^
mistyped/src/world/my-file.hype: error: `my-file` names no module: a file or a folder under `src` is named as a name is written, and no keyword
";
    // What is wrong with a package is the same whatever is asked for.
    let commands = [
        &["check", "mistyped"][..],
        &["interpret", "mistyped"],
        &["build", "mistyped", "--target", TARGETS[0].0],
    ];
    for args in commands {
        assert_eq!(
            hype(&packages(), args),
            Run {
                status: Some(1),
                stdout: String::new(),
                stderr: String::from(expected),
            },
            "{args:?}"
        );
    }
}

#[test]
fn a_warning_prints_and_the_command_goes_on() {
    let main = "fn main() { old() }\n@deprecated(\"use `new`\") fn old() { }\n";
    let above = SCRATCH.folder("warned", &[]);
    SCRATCH.folder(
        "warned/game",
        &[
            ("package.hype", b"name = \"mona.game\""),
            ("src/main.hype", main.as_bytes()),
        ],
    );
    let commands = [
        &["check", "game"][..],
        &["interpret", "game"],
        &["build", "game", "--target", TARGETS[0].0],
    ];
    for args in commands {
        assert_eq!(
            hype(&above, args),
            Run {
                status: Some(0),
                stdout: String::new(),
                stderr: String::from(
                    "game/src/main.hype:1:13: warning: `old` is deprecated: use `new`\n\
                     fn main() { old() }\n            ^^^\n"
                ),
            },
            "{args:?}"
        );
    }
}

#[test]
fn a_command_line_that_is_no_command_prints_the_usage() {
    let cases = [
        (&[][..], "no command"),
        (&["chek", "clean"], "no command `chek`"),
        (
            &["check", "clean", "errors"],
            "one argument too many: `errors`",
        ),
        (
            &["interpret", "clean", "errors"],
            "one argument too many: `errors`",
        ),
        (&["check", "--fast"], "no option `--fast`"),
        (
            &["run", "clean", "--target", TARGETS[0].0],
            "no option `--target`",
        ),
        (&["build", "clean", "--target"], "`--target` names nothing"),
        (&["build", "--target", "linux"], "no target `linux`"),
        (&["test", "clean", "--target", "a"], "no option `--target`"),
        (&["run", "--only", "a"], "no option `--only`"),
        (
            &["test", "--jobs", "0"],
            "`--jobs` takes a number from 1 on, not `0`",
        ),
        (
            &["build", "--output", "a", "--output", "b"],
            "`--output` is given twice",
        ),
    ];
    for (args, error) in cases {
        assert_eq!(
            hype(&packages(), args),
            Run {
                status: Some(2),
                stdout: String::new(),
                stderr: format!("error: {error}\n\n{USAGE}"),
            },
            "{args:?}"
        );
    }
    for help in ["help", "--help", "-h"] {
        assert_eq!(
            hype(&packages(), &[help]),
            Run {
                status: Some(0),
                stdout: String::from(USAGE),
                stderr: String::new(),
            }
        );
    }
}

/// Writes a case's package in a fresh folder of its name under `group`, and returns that
/// name and the folder above it: a run from there names an error's file `case/src/main.hype`,
/// and a panic's `src/main.hype`, as from any folder.
fn package(group: &str, case: &str, text: &str) -> (String, PathBuf) {
    let name = case.strip_suffix(".hype").unwrap();
    (
        String::from(name),
        fixture(group, name, &Fixture::parse(name, text)),
    )
}

/// Writes the package `name` of a case, whatever stands in it, as [`package`] does.
fn fixture(group: &str, name: &str, fixture: &Fixture<'_>) -> PathBuf {
    // Its executable is looked for under that name, so a manifest it states gives it too.
    let mut files = Vec::new();
    for package in fixture.packages() {
        for module in &package.modules {
            files.push((package.module_path(module), String::from(module.text)));
        }
        files.push((package.manifest_path(), package.manifest));
    }
    let files: Vec<(&str, &[u8])> = files
        .iter()
        .map(|(path, text)| (path.as_str(), text.as_bytes()))
        .collect();
    let package = SCRATCH.folder(&format!("{group}/{name}"), &files);
    PathBuf::from(package.parent().unwrap())
}

/// Copies the repository's `library` beside the cases of `group`, which name a package of it
/// by the path `../library/<package>`.
fn library_beside(group: &str) {
    let library = SCRATCH.folder(&format!("{group}/library"), &[]);
    copy_tree(&repository().join("library"), &library, 0);
}

/// Copies the package that starts itself, and the library, to where each lies in the repository, of
/// which `group` stands for the root. Returns the package's folder.
fn children_beside(group: &str) -> PathBuf {
    let package = SCRATCH.folder(&format!("{group}/tests/packages/children"), &[]);
    copy_tree(&packages().join("children"), &package, 0);
    library_beside(group);
    fs::create_dir_all(package.join("inside")).unwrap();
    package
}

/// Copies the repository's workspace to `group`: its file and its packages, each where the
/// repository has it. Returns the folder that holds them.
fn repository_beside(group: &str) -> PathBuf {
    let root = SCRATCH.folder(group, &[]);
    for path in hype_files() {
        // The suites are no packages of it.
        if !path.starts_with("tests/") {
            let to = root.join(&path);
            fs::create_dir_all(to.parent().unwrap()).unwrap();
            fs::copy(repository().join(&path), to).unwrap();
        }
    }
    root
}

/// Copies the folder `from` to `to`, as deep as a package nests: `depth` folders down.
fn copy_tree(from: &Path, to: &Path, depth: u32) {
    const DEPTH_MAX: u32 = 8;
    assert!(depth <= DEPTH_MAX, "{} nests too deep", from.display());
    fs::create_dir_all(to).unwrap();
    for entry in fs::read_dir(from).unwrap() {
        let entry = entry.unwrap();
        let to = to.join(entry.file_name());
        if entry.file_type().unwrap().is_dir() {
            copy_tree(&entry.path(), &to, depth + 1);
        } else {
            fs::copy(entry.path(), to).unwrap();
        }
    }
}

/// What a run gave, as an expectation holds it: what it printed, what the compiler or the
/// program said of how it ended, and the status.
fn transcript(run: Run) -> String {
    let mut text = run.stdout;
    if !run.stderr.is_empty() {
        text.push_str("--- stderr\n");
        text.push_str(&run.stderr);
    }
    let status = run.status.expect("the program ends by itself");
    writeln!(text, "--- status {status}").unwrap();
    text
}

/// Holds each case of a suite to what `hype` gives for it, run with `args` before the
/// package's name.
fn check_programs(suite: Suite, args: &[&str]) {
    // A folder a command, as two tests may run a case at one time.
    let folder = format!("{}_{}", suite.name(), args[0]);
    library_beside(&folder);
    suite.corpus().check(Mode::from_env(), |case, text| {
        let (name, above) = package(&folder, case, text);
        let args: Vec<&str> = args.iter().copied().chain([name.as_str()]).collect();
        vec![Outcome {
            extension: "out",
            text: transcript(hype(&above, &args)),
        }]
    });
}

/// The programs both the interpreter and an executable run, to one result: here in the
/// interpreter, which answers the calls of each target's system.
#[test]
fn run() {
    // A folder a target, as a case may write a file in its own.
    let group = |target: &str| format!("run_interpret/{target}");
    for (target, _) in TARGETS {
        library_beside(&group(target));
    }
    let corpus = Suite::Run.corpus();
    // Every case for every target at once: target after target, the slowest case would hold
    // each of them up.
    let runs: Vec<(PathBuf, &str)> = corpus
        .cases()
        .into_iter()
        .flat_map(|case| TARGETS.map(|(target, _)| (case.clone(), target)))
        .collect();
    let texts = side_by_side(&runs, |_, (case, target)| {
        let text = fs::read_to_string(case).unwrap();
        let file_name = case.file_name().unwrap().to_str().unwrap();
        let (name, above) = package(&group(target), file_name, &text);
        transcript(hype(&above, &["interpret", "--target", target, &name]))
    });

    let mut given = HashMap::new();
    let mut wrong = String::new();
    for ((case, target), text) in runs.iter().zip(&texts) {
        let name = case.file_name().unwrap().to_str().unwrap();
        let first = *given.entry(name).or_insert(text);
        if text != first {
            writeln!(wrong, "{name} for {target}:\n{text}first:\n{first}").unwrap();
        }
    }
    assert!(wrong.is_empty(), "{wrong}");
    corpus.check(Mode::from_env(), |case, _| {
        vec![Outcome {
            extension: "out",
            text: given[case].clone(),
        }]
    });
}

/// The programs that meet a bound or a function that the interpreter alone has, for one
/// target: the number of a system call in one is aarch64's.
#[test]
fn interpret() {
    check_programs(
        Suite::Interpret,
        &["interpret", "--target", "aarch64-linux"],
    );
}

/// The programs whose result is their target's: each is built for every target and, where
/// it builds, run in the interpreter for it, with a part of the `.out` each. Where this
/// machine is the target, the executable runs to what the interpreter gives, but where the
/// interpreter refuses to: it alone knows the types of the functions it answers.
#[test]
fn target() {
    let host = format!("{ARCH}-{OS}");
    library_beside("target");
    let wrong = Mutex::new(String::new());
    let corpus = Suite::Target.corpus();
    corpus.check(Mode::from_env(), |case, text| {
        let (name, above) = package("target", case, text);
        let mut out = String::new();
        for (target, _) in TARGETS {
            let built = hype(&above, &["build", "--target", target, &name]);
            let is_built = built.status == Some(0);
            writeln!(out, "=== {target}: build").unwrap();
            out.push_str(&transcript(built));
            if !is_built {
                continue;
            }
            let interpreted = transcript(hype(&above, &["interpret", "--target", target, &name]));
            let is_refused = interpreted.contains("error: the interpreter ");
            if target == host && !is_refused {
                let native = transcript(hype(&above, &["run", &name]));
                if native != interpreted {
                    writeln!(
                        wrong.lock().unwrap(),
                        "{name}:\n{native}expected:\n{interpreted}"
                    )
                    .unwrap();
                }
            }
            writeln!(out, "=== {target}: interpret").unwrap();
            out.push_str(&interpreted);
        }
        vec![Outcome {
            extension: "out",
            text: out,
        }]
    });
    let wrong = wrong.into_inner().unwrap();
    assert!(wrong.is_empty(), "{wrong}");
}

/// The programs that are no executable, whatever the target.
#[test]
fn build() {
    for (target, _) in TARGETS {
        check_programs(Suite::Build, &["build", "--target", target]);
    }
}

/// The programs of `tests/run` as executables: each is built for every target on every
/// machine, and run where the machine is one of them, to the `.out` the interpreter gives.
#[test]
fn run_native() {
    // The one place a test asks what machine it is on: an executable runs on one alone.
    let host = format!("{ARCH}-{OS}");
    let is_target = TARGETS.iter().any(|&(target, _)| target == host);
    library_beside("run_native");
    let wrong = side_by_side(&Suite::Run.corpus().cases(), |_, case| {
        let text = fs::read_to_string(case).unwrap();
        let expected = fs::read_to_string(case.with_extension("out")).unwrap();
        let file_name = case.file_name().unwrap().to_str().unwrap();
        let (name, above) = package("run_native", file_name, &text);
        for (target, mark) in TARGETS {
            let built = hype(&above, &["build", "--target", target, &name]);
            assert_eq!(transcript(built), "--- status 0\n", "{name} for {target}");
            let folder = above.join(&name).join("build").join(target);
            let path = folder.join(executable_name(&name, target));
            executable(&path, mark);
        }
        if !is_target {
            return String::new();
        }
        let given = transcript(hype(&above, &["run", &name]));
        if given == expected {
            return String::new();
        }
        format!("{name} for {host}:\n{given}expected:\n{expected}\n")
    });
    let wrong = wrong.concat();
    assert!(wrong.is_empty(), "{wrong}");
}

/// The bytes of an executable at a path: a file that starts with its format's mark.
fn executable(path: &Path, mark: &[u8]) -> Vec<u8> {
    let file = fs::read(path).unwrap_or_else(|error| panic!("{}: {error}", path.display()));
    assert!(file.starts_with(mark), "{}", path.display());
    file
}

#[test]
fn an_executable_is_written_where_it_is_asked_for() {
    let files: [(&str, &[u8]); 2] = [
        ("package.hype", b"name = \"mona.game\"\nunsafe = true"),
        ("src/main.hype", b"fn main() { }"),
    ];
    let silent = Run {
        status: Some(0),
        stdout: String::new(),
        stderr: String::new(),
    };
    for (target, mark) in TARGETS {
        let above = SCRATCH.folder("build_outputs", &[]);
        let package = SCRATCH.folder("build_outputs/pong", &files);

        // In the package's `build`, under the target and the package's part of the name its
        // manifest declares, which its folder's is not, whether the package is named from
        // above or is the current folder.
        let built = package.join("build").join(target);
        let built = built.join(executable_name("game", target));
        assert_eq!(hype(&above, &["build", "pong", "--target", target]), silent);
        let first = executable(&built, mark);
        fs::remove_dir_all(package.join("build")).unwrap();
        assert_eq!(hype(&package, &["build", "--target", target]), silent);
        // Two builds of one program are the same bytes, and the second replaces the first.
        assert_eq!(executable(&built, mark), first);
        assert_eq!(hype(&package, &["build", ".", "--target", target]), silent);
        assert_eq!(executable(&built, mark), first);

        // Or at the path named, in folders made for it.
        let args = [
            "build",
            "pong",
            "--output",
            "out/bin/game",
            "--target",
            target,
        ];
        assert_eq!(hype(&above, &args), silent);
        assert_eq!(executable(&above.join("out/bin/game"), mark), first);
        fs::remove_dir_all(package.join("build")).unwrap();

        // It names its functions, which a debugger shows the stack by.
        assert!(
            first.windows(9).any(|bytes| bytes == b"main.main"),
            "{target}"
        );

        // A path that is a folder is no place for a file.
        let run = hype(
            &above,
            &["build", "pong", "--target", target, "--output", "pong"],
        );
        assert!(run.stderr.starts_with("pong: error: "), "{run:?}");
        assert_eq!(run.status, Some(1));
    }

    // A target with no backend yet is one, and says so.
    let above = SCRATCH.folder("build_outputs", &[]);
    SCRATCH.folder("build_outputs/pong", &files);
    let run = hype(&above, &["build", "pong", "--target", "aarch64-windows"]);
    assert_eq!(
        run.stderr,
        "error: no code is generated for `aarch64-windows` yet\n"
    );
    assert_eq!(run.status, Some(1));
}

/// A program that prints each argument after its name, twice, then the variable `HYPE_A`.
const ENV_PROGRAM: &str = r#"
use std.env.Env
use std.out.Out

fn print(text: &Str) uses impl Out {
    Out.write(text) else ()
    Out.write("\n") else ()
}

fn print_args() uses impl Env, impl Out {
    match Env.args() {
        Ok(args) => {
            for nth in 1..args.len() {
                print(args[nth])
            }
        },
        Err(error) => print(if error.index == 2 { "the second is not UTF-8" } else { "wrong" }),
    }
}

fn main() uses impl Env, impl Out {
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

fn main() -> Result[u8, ArgsError] uses impl Env {
    let args = Env.args()?
    if args.len() == 1 { 0 } else { 3 }
}
";

/// Runs `program` with `args` and `HYPE_A` as given, in the interpreter for each target and
/// as an executable where this machine is one, each to end as `expected`.
fn check_env(group: &str, program: &str, args: &[&OsStr], var: Option<&OsStr>, expected: &Run) {
    let (name, above) = package(
        group,
        "env.hype",
        &format!(
            "{program}//- package\nname = \"corpus.env\"\ndependencies = (std: (path: \"../library/std\"))\n"
        ),
    );
    library_beside(group);
    let host = format!("{ARCH}-{OS}");
    let mut commands = Vec::new();
    for (target, _) in TARGETS {
        commands.push(vec!["interpret", "--target", target, &name]);
        if target == host {
            commands.push(vec!["run", &name]);
        }
    }
    for command in commands {
        let mut run = Command::new(env!("CARGO_BIN_EXE_hype"));
        run.args(&command).env_remove("HYPE_A");
        if !args.is_empty() {
            run.arg("--").args(args);
        }
        if let Some(value) = var {
            run.env("HYPE_A", value);
        }
        assert_eq!(ended(&mut run, &above), *expected, "{command:?} {args:?}");
    }
}

/// What a run that prints `stdout` and ends well gives.
fn printed(stdout: &str) -> Run {
    Run {
        status: Some(0),
        stdout: String::from(stdout),
        stderr: String::new(),
    }
}

#[test]
fn a_program_reads_its_arguments_and_its_environment() {
    check_env("env", ENV_PROGRAM, &[], None, &printed("not set\n"));
    let args = ["a", "", "é --target"].map(OsStr::new);
    let lines = "a\n\né --target\n";
    let given = printed(&format!("{lines}{lines}b=c\n"));
    let var = Some(OsStr::new("b=c"));
    check_env("env", ENV_PROGRAM, &args, var, &given);
    let (args, var) = ([OsStr::new("--")], Some(OsStr::new("")));
    let given = printed("--\n--\n\n");
    check_env("env", ENV_PROGRAM, &args, var, &given);

    // What `main` returns is the status.
    check_env("env", ARGS_PROGRAM, &[], None, &printed(""));
    let given = Run {
        status: Some(3),
        ..printed("")
    };
    check_env("env", ARGS_PROGRAM, &args, None, &given);
}

/// The case of a variable's name counts where the system says so: not on Windows, for letters
/// outside ASCII either. A name is the whole of it, and none holds an `=`.
#[test]
fn a_variable_is_found_by_its_name() {
    const PROGRAM: &str = r#"
use std.env.Env
use std.out.Out
use std.out.print

fn show(name: &Str) uses impl Env, impl Out {
    match Env.var(name) {
        Ok(Some(value)) => print(value),
        Ok(None) => print("none"),
        Err(_) => print("not UTF-8"),
    }
}

fn main() uses impl Env, impl Out {
    show("HYPE_É")
    show("Hype_é")
    show("HYPE_")
    show("HYPE_É2")
    show("HYPE_É=a")
    show("")
}
"#;
    let manifest = "//- package\nname = \"corpus.var\"\n\
                    dependencies = (std: (path: \"../library/std\"))\n";
    let (name, above) = package("var", "var.hype", &format!("{PROGRAM}{manifest}"));
    library_beside("var");
    let host = format!("{ARCH}-{OS}");
    for (target, _) in TARGETS {
        let other_case = if target.ends_with("-windows") {
            "a=b"
        } else {
            "none"
        };
        let expected = printed(&format!("a=b\n{other_case}\nnone\nnone\nnone\nnone\n"));
        let interpret = &["interpret", "--target", target, &name][..];
        let run = &["run", &name][..];
        let commands = if target == host {
            &[interpret, run][..]
        } else {
            &[interpret]
        };
        for args in commands {
            let mut command = Command::new(env!("CARGO_BIN_EXE_hype"));
            command.args(*args).env("HYPE_É", "a=b");
            assert_eq!(ended(&mut command, &above), expected, "{args:?}");
        }
    }
}

/// The program starts itself, and checks what each child did.
#[test]
fn a_program_starts_others() {
    const SEEN: &str = "\
both outputs
19 arguments
each end
more than a pipe holds
late, and stopped
a folder of its own
one that leaves another behind
64 at once
each that does not start
no other file
one
three
";
    let package = children_beside("children");
    assert_eq!(hype(&package, &["build"]), printed(""));
    let target = format!("{ARCH}-{OS}");
    let executable = Path::new("build")
        .join(&target)
        .join(executable_name("children", &target));
    let seen = Run {
        stderr: String::from("two\n"),
        ..printed(SEEN)
    };
    assert_eq!(ended(&mut Command::new(&executable), &package), seen);
    #[cfg(unix)]
    {
        // Started with a file more, which no child has, and without an input.
        let mut shell = Command::new("sh");
        shell
            .args(["-c", "exec \"$0\" 0<&- 7</dev/null"])
            .arg(&executable);
        assert_eq!(ended(&mut shell, &package), seen);
    }

    let run = hype(&package, &["interpret"]);
    let start = "error: the interpreter answers no system call";
    assert!(run.stderr.starts_with(start), "{}", run.stderr);
    assert_eq!(run.status, Some(1));
}

#[test]
fn a_child_is_waited_for() {
    const PROGRAM: &str = r#"//- package
name = "corpus.forgotten"
dependencies = (std: (path: "../library/std"))
//- main
use std.io_error.IoError
use std.process.{Child, Command, Processes, Streams}

fn main() -> Result[(), IoError] uses impl Processes {
    let child = Child.start(&Command(program: "a", args: &[], folder: None, streams: Streams.Read))?
}
"#;
    const ERROR: &str = "\
forgotten/src/main.hype:6:1: error: `child` is must-close, and is neither closed nor passed on here
}
^
";
    let (name, above) = package("forgotten", "forgotten.hype", PROGRAM);
    library_beside("forgotten");
    assert_eq!(hype(&above, &["check", &name]), gave(1, "", ERROR));
}

/// In the interpreter for each target and as an executable where this machine is one.
#[test]
fn a_program_reads_its_input() {
    const PROGRAM: &str = r#"//- package
name = "corpus.input"
dependencies = (std: (path: "../library/std"))
//- main
use std.alloc.Heap
use std.input.{In, read_text}
use std.io_error.IoError
use std.out.{Out, print}

fn main(heap: Heap) -> Result[(), IoError] uses impl In, impl Out {
    mut first = [0_u8, 0, 0, 0]
    let count = In.read(&mut first)?
    print("${count}: ${first[0]}")
    let rest = read_text(heap)?
    print("${rest.len()}: ${rest}")
}
"#;
    let (name, above) = package("input", "input.hype", PROGRAM);
    library_beside("input");
    let long = "é".repeat(5000);
    let text = format!("abcd{long}");
    let bad = Run {
        stderr: String::from("error: not UTF-8\n"),
        status: Some(1),
        ..printed("4: 97\n")
    };
    let cases: [(&[u8], Run); 3] = [
        (b"", printed("0: 0\n0: \n")),
        (text.as_bytes(), printed(&format!("4: 97\n10000: {long}\n"))),
        (b"abcd\xff", bad),
    ];
    let host = format!("{ARCH}-{OS}");
    let mut commands: Vec<Vec<&str>> = TARGETS
        .iter()
        .map(|&(target, _)| vec!["interpret", "--target", target, &name])
        .collect();
    if TARGETS.iter().any(|&(target, _)| target == host) {
        commands.push(vec!["run", &name]);
    }
    for args in &commands {
        for (input, expected) in &cases {
            let mut command = Command::new(env!("CARGO_BIN_EXE_hype"));
            let given = fed(command.args(args), &above, input);
            assert_eq!(given, *expected, "{args:?}, {} bytes", input.len());
        }
    }
}

/// A system whose arguments are text gives no other.
#[cfg(unix)]
#[test]
fn a_print_that_cannot_be_written_panics() {
    let (name, above) = package(
        "unwritten",
        "unwritten.hype",
        "//- package
name = \"corpus.unwritten\"
dependencies = (std: (path: \"../library/std\"))
//- main
use std.out.Out
use std.out.print

fn main() uses impl Out { print(1_i64) }
",
    );
    library_beside("unwritten");
    let (reader, writer) = std::io::pipe().unwrap();
    drop(reader);
    let mut command = Command::new(env!("CARGO_BIN_EXE_hype"));
    command.args(["interpret", &name]).stdout(writer);
    let run = ended(&mut command, &above);
    assert_eq!(run.status, Some(101));
    assert_eq!(
        run.stderr,
        "hype.std/src/out.hype:24:23: panic: nothing more is printed: the pipe is closed\n"
    );
}

/// A system whose arguments are bytes alone gives one that is not UTF-8.
#[cfg(unix)]
#[test]
fn an_argument_or_a_variable_that_is_not_utf_8_is_an_error() {
    use std::os::unix::ffi::OsStrExt as _;

    let bytes = OsStr::from_bytes(b"a\xff");
    let told = "the second is not UTF-8\n";
    let args = [OsStr::new("a"), bytes, bytes];
    let given = printed(&format!("{told}{told}not UTF-8\n"));
    check_env("env_bytes", ENV_PROGRAM, &args, Some(bytes), &given);
    let given = Run {
        status: Some(1),
        stdout: String::new(),
        stderr: String::from("error: argument 2 is not UTF-8\n"),
    };
    check_env("env_bytes", ARGS_PROGRAM, &args, None, &given);
}

#[test]
fn a_program_runs_from_inside_its_package() {
    let package = SCRATCH.folder(
        "interpret_inside",
        &[
            ("package.hype", b"name = \"mona.game\"\nunsafe = true"),
            (
                "src/main.hype",
                b"fn take(x: i64) { }\nfn main() {\n    take(7 / (7 - 7))\n}",
            ),
        ],
    );
    // From inside the package a file is named from there, by `.` or by nothing.
    for args in [&["interpret"][..], &["interpret", "."]] {
        assert_eq!(
            hype(&package, args),
            Run {
                status: Some(101),
                stdout: String::new(),
                stderr: String::from("src/main.hype:3:10: panic: division by zero\n"),
            }
        );
    }
    // A `main` that is no function is none.
    for main in ["", "struct main { }"] {
        let package = SCRATCH.folder(
            "interpret_no_main",
            &[
                ("package.hype", b"name = \"mona.game\""),
                ("src/main.hype", main.as_bytes()),
            ],
        );
        assert_eq!(
            hype(&package, &["interpret"]),
            Run {
                status: Some(1),
                stdout: String::new(),
                stderr: String::from("src/main.hype: error: no `fn main`\n"),
            },
            "{main:?}"
        );
    }
}

/// The package of `examples/tour` runs as its comments say. In the interpreter alone, which
/// writes nothing into the folder: `tests/run` holds an executable to the same.
#[test]
fn the_tour_runs() {
    let examples = repository().join("examples");
    assert_eq!(
        hype(&examples, &["interpret", "tour"]),
        Run {
            status: Some(101),
            // Eleven Fibonacci numbers, the areas 4 * 3 and 6 * 5, the largest square in
            // 30, a square found, and the eight steps from 6 to 1.
            stdout: String::from("0\n1\n1\n2\n3\n5\n8\n13\n21\n34\n55\n12\n30\n5\n1\n8\n"),
            // From 27 the ninth step is 47 * 3, past 127.
            stderr: String::from("src/main.hype:28:17: panic: integer overflow\n"),
        }
    );
}

/// The run of `hype check` on a folder that cannot be loaded: its status is 1, it prints one
/// line, and the line starts with this.
fn assert_not_loaded(folder: &Path, line_start: &str) {
    let run = hype(folder, &["check"]);
    assert_eq!(run.status, Some(1), "{run:?}");
    assert_eq!(run.stdout, "");
    assert!(run.stderr.starts_with(line_start), "{run:?}");
    assert_eq!(run.stderr.matches('\n').count(), 1, "{run:?}");
    assert!(run.stderr.ends_with('\n'), "{run:?}");
}

#[test]
fn a_package_that_cannot_be_read_says_which_file() {
    // The rest of each line is the system's own words.
    let no_manifest = SCRATCH.folder("no_manifest", &[("src/main.hype", b"")]);
    assert_not_loaded(&no_manifest, "package.hype: error: ");

    assert_not_loaded(&no_manifest.join("src"), "package.hype: error: ");
    let no_folder = hype(&no_manifest, &["check", "src/main.hype"]);
    assert_eq!(no_folder.status, Some(1));
    assert!(
        no_folder
            .stderr
            .starts_with("src/main.hype/package.hype: error: "),
        "{no_folder:?}"
    );

    let no_src = SCRATCH.folder("no_src", &[("package.hype", b"name = \"mona.game\"")]);
    assert_not_loaded(&no_src, "src: error: ");

    // 0xff is in no UTF-8 text.
    let not_text = SCRATCH.folder(
        "not_text",
        &[
            ("package.hype", b"name = \"mona.game\""),
            ("src/a/main.hype", b"fn main() { }\xff"),
        ],
    );
    assert_not_loaded(&not_text, "src/a/main.hype: error: the text is not UTF-8\n");
    let not_text = SCRATCH.folder("not_text_manifest", &[("package.hype", b"\xff")]);
    assert_not_loaded(&not_text, "package.hype: error: the text is not UTF-8\n");
}

#[test]
fn folders_nest_to_a_bound() {
    // 32 folders under `src` are read, the file in the last one too.
    let nested = |depth: usize| format!("src/{}", vec!["d"; depth].join("/"));
    let wrong = b"fn f( { }";
    let at_bound = SCRATCH.folder(
        "depth_32",
        &[
            ("package.hype", b"name = \"mona.game\""),
            (&format!("{}/deep.hype", nested(32)), wrong),
        ],
    );
    let run = hype(&at_bound, &["check"]);
    assert_eq!(run.status, Some(1));
    assert!(
        run.stderr.starts_with(&format!(
            "{}/deep.hype:1:7: error: expected a name, found `{{`\n",
            nested(32)
        )),
        "{run:?}"
    );

    // The 33rd is not, with a file in it or without.
    let past_bound = SCRATCH.folder(
        "depth_33",
        &[
            ("package.hype", b"name = \"mona.game\""),
            (&format!("{}/deep.hype", nested(33)), wrong),
        ],
    );
    assert_not_loaded(
        &past_bound,
        &format!("{}: error: folders are nested too deep\n", nested(33)),
    );
}

#[test]
fn a_package_reached_by_two_paths_is_loaded_once() {
    // `app` reaches `text` itself and through `json`, by two paths to one folder: loaded
    // twice, its module would be two, and the error in it printed twice.
    let packages = SCRATCH.folder(
        "two_paths",
        &[
            (
                "app/package.hype",
                b"name = \"mona.app\"\ndependencies = (json: (path: \"../json\"), text: (path: \"../text/\"))",
            ),
            ("app/src/main.hype", b"use text.words\nfn main() { words.f() }"),
            (
                "json/package.hype",
                b"name = \"mona.json\"\ndependencies = (text: (path: \"../app/../text\"))",
            ),
            ("json/src/parse.hype", b""),
            ("text/package.hype", b"name = \"mona.text\""),
            ("text/src/words.hype", b"pub fn f() { 1_i32 }"),
        ],
    );
    let run = hype(&packages.join("app"), &["check"]);
    assert_eq!(
        run,
        Run {
            status: Some(1),
            stdout: String::new(),
            stderr: String::from(
                "../text/src/words.hype:1:14: error: this value is not used: \
                 `.drop()` discards it
pub fn f() { 1_i32 }
             ^^^^^
"
            ),
        }
    );
}

/// `a/..` is not left out where `a` is a link, as what is above it lies elsewhere.
#[cfg(unix)]
#[test]
fn a_path_through_a_link_is_shown_as_it_is_written() {
    let wrong: &[u8] = b"fn f() { a b }";
    let root = SCRATCH.folder(
        "links",
        &[
            ("workspace.hype", b"members = [\"app\", \"link\"]"),
            (
                "app/package.hype",
                b"name = \"mona.app\"\ndependencies = (text: (path: \"../link/../text\"))",
            ),
            ("app/src/main.hype", b"fn main() { }"),
            ("text/package.hype", b"name = \"mona.other\""),
            ("text/src/words.hype", b""),
            ("far/lib/package.hype", b"name = \"mona.lib\""),
            ("far/text/package.hype", b"name = \"mona.text\""),
            ("far/text/src/words.hype", wrong),
        ],
    );
    let link = root.join("link");
    std::os::unix::fs::symlink("far/lib", &link).unwrap();
    let run = hype(&root, &["check", "app"]);
    let stray = hype(&root, &["check"]);
    fs::remove_file(link).unwrap();
    assert!(
        run.stderr
            .starts_with("app/../link/../text/src/words.hype:1:12: error: "),
        "{run:?}"
    );
    let error = "workspace.hype: error: the member `link` is behind a link, or in a workspace of \
                 its own\n";
    assert_eq!(stray, gave(1, "", error));
}

#[test]
fn packages_that_depend_on_each_other_are_not_loaded() {
    let manifest = |name: &str, other: &str| {
        format!("name = \"mona.{name}\"\ndependencies = ({other}: (path: \"../{other}\"))")
    };
    let (a, b) = (manifest("a", "b"), manifest("b", "a"));
    let packages = SCRATCH.folder(
        "cycle",
        &[
            ("a/package.hype", a.as_bytes()),
            ("a/src/main.hype", b"fn main() { }"),
            ("b/package.hype", b.as_bytes()),
            ("b/src/lib.hype", b""),
        ],
    );
    assert_eq!(
        hype(&packages.join("a"), &["check"]),
        Run {
            status: Some(1),
            stdout: String::new(),
            stderr: String::from(
                "package.hype: error: the package depends on itself: . -> ../b -> .\n"
            ),
        }
    );
}

/// Writes a workspace at `group/workspace`, with the library beside it: `app` and `tool` have a program, `lib` is what they share, and
/// `alone` is not listed.
fn workspace(group: &str) -> PathBuf {
    library_beside(group);
    SCRATCH.folder(
        &format!("{group}/workspace"),
        &[
            (
                "workspace.hype",
                b"members = [\"app\", \"libs/lib\", \"tool\"]\n\
                  dependencies = (std: (path: \"../library/std\"), lib: (path: \"libs/lib\"))\n",
            ),
            (
                "app/package.hype",
                b"name = \"mona.app\"\ndependencies = (std: workspace, lib: workspace)\n",
            ),
            (
                "app/src/main.hype",
                b"use lib.number.one\n\nfn main() -> u8 {\n    one()\n}\n\n@test\nfn runs() { }\n",
            ),
            (
                "libs/lib/package.hype",
                b"name = \"mona.lib\"\ndependencies = (std: workspace)\n",
            ),
            (
                "libs/lib/src/number.hype",
                b"pub fn one() -> u8 {\n    1\n}\n\n@test\nfn counts() { }\n",
            ),
            (
                "tool/package.hype",
                b"name = \"mona.tool\"\ndependencies = (lib: workspace)\n",
            ),
            (
                "tool/src/main.hype",
                b"use lib.number.one\n\nfn main() -> u8 {\n    one() + 1\n}\n",
            ),
            ("alone/package.hype", b"name = \"mona.alone\"\n"),
            ("alone/src/main.hype", b"fn main() { }\n"),
        ],
    )
}

fn gave(status: i32, stdout: &str, stderr: &str) -> Run {
    Run {
        status: Some(status),
        stdout: String::from(stdout),
        stderr: String::from(stderr),
    }
}

#[test]
fn a_command_in_a_workspace_takes_its_members() {
    let root = workspace("members");
    let above = root.parent().unwrap();
    let host = format!("{ARCH}-{OS}");
    for (folder, args) in [
        (&*root, &["check"][..]),
        (&root, &["check", "."]),
        (above, &["check", "workspace"]),
        (&root, &["check", "app"]),
        (&root.join("app"), &["check"]),
        (&root.join("libs/lib/src"), &["check", "../../../app"]),
        (&root, &["check", "alone"]),
    ] {
        assert_eq!(hype(folder, args), gave(0, "", ""), "{args:?}");
    }

    // The tests of one package are named as they are alone; of several, by its name too.
    assert_eq!(
        hype(&root, &["test", "app"]),
        gave(0, "test main.runs ... ok\n\n1 test passed\n", "")
    );
    assert_eq!(
        hype(&root, &["test"]),
        gave(
            0,
            "test mona.app/main.runs ... ok\ntest mona.lib/number.counts ... ok\n\n2 tests passed\n",
            ""
        )
    );
    assert_eq!(
        hype(&root, &["test", "--only", "mona.lib/"]),
        gave(
            0,
            "test mona.lib/number.counts ... ok\n\n1 test passed, 1 not run\n",
            ""
        )
    );

    // Each program is what it is where its package is built alone.
    let program = |package: &str| {
        let folder = root.join(package).join("build").join(&host);
        let program = folder.join(executable_name(package, &host));
        let bytes = fs::read(&program).unwrap();
        fs::remove_file(program).unwrap();
        bytes
    };
    assert_eq!(hype(&root, &["build"]), gave(0, "", ""));
    let together = ["app", "tool"].map(program);
    for package in ["app", "tool"] {
        assert_eq!(hype(&root, &["build", package]), gave(0, "", ""));
    }
    assert_eq!(together, ["app", "tool"].map(program));

    // Two programs: a command that takes one is told which.
    let several = "workspace.hype: error: several members have a program: `app`, `tool`: the \
                   command takes the folder of one\n";
    for args in [
        &["run"][..],
        &["interpret"],
        &["build", "--output", "program"],
    ] {
        assert_eq!(hype(&root, args), gave(1, "", several), "{args:?}");
    }
    assert_eq!(hype(&root, &["run", "tool"]), gave(2, "", ""));
}

#[test]
fn a_program_is_found_among_the_members() {
    let root = workspace("one_program");
    let list = |members: &str| {
        let shared = "(std: (path: \"../library/std\"), lib: (path: \"libs/lib\"))";
        let text = format!("members = [{members}]\ndependencies = {shared}\n");
        fs::write(root.join("workspace.hype"), text).unwrap();
    };
    list("\"libs/lib\", \"tool\"");
    assert_eq!(hype(&root, &["run"]), gave(2, "", ""));
    assert_eq!(hype(&root, &["interpret"]), gave(2, "", ""));
    list("\"libs/lib\"");
    for command in ["run", "interpret", "build"] {
        assert_eq!(
            hype(&root, &[command]),
            gave(
                1,
                "",
                "workspace.hype: error: no member has a `src/main.hype`\n"
            )
        );
    }

    // A package in the workspace's own folder comes before the others.
    fs::create_dir_all(root.join("src")).unwrap();
    fs::write(root.join("package.hype"), "name = \"mona.root\"\n").unwrap();
    fs::write(root.join("src/main.hype"), "fn main() -> u8 { 7 }\n").unwrap();
    list("\"tool\", \".\", \"libs/lib\"");
    assert_eq!(hype(&root, &["run"]), gave(7, "", ""));
    assert_eq!(hype(&root, &["run", "tool"]), gave(2, "", ""));
    assert_eq!(hype(&root, &["check"]), gave(0, "", ""));
}

#[test]
fn what_is_wrong_in_a_workspace_is_told_once_and_by_the_shortest_path() {
    let root = workspace("wrong_workspace");
    let write = |file: &str, text: &str| fs::write(root.join(file), text).unwrap();
    write("libs/lib/src/number.hype", "pub fn one() -> u8 { true }\n");
    let wrong = |file: &str| {
        gave(
            1,
            "",
            &format!(
                "{file}:1:22: error: expected `u8`, found `bool`\n\
                 pub fn one() -> u8 {{ true }}\n                     ^^^^\n"
            ),
        )
    };
    assert_eq!(hype(&root, &["check"]), wrong("libs/lib/src/number.hype"));
    assert_eq!(
        hype(&root, &["check", "app"]),
        wrong("libs/lib/src/number.hype")
    );
    assert_eq!(
        hype(&root.join("app"), &["check"]),
        wrong("../libs/lib/src/number.hype")
    );

    // A package that no workspace lists takes nothing from one, though it lies in its folder.
    write(
        "alone/package.hype",
        "name = \"mona.alone\"\ndependencies = (lib: workspace)\n",
    );
    assert_eq!(
        hype(&root, &["check", "alone"]),
        gave(
            1,
            "",
            "alone/package.hype:2:22: error: no workspace lists this package, so it has no \
             dependency to take from one\n\
             dependencies = (lib: workspace)\n                     ^^^^^^^^^\n"
        )
    );

    // The members of a workspace whose file is wrong are not known, so it alone is told of.
    write("workspace.hype", "members = [\"app\", 1]\ntitle = 1\n");
    let of_the_workspace = |file: &str| {
        gave(
            1,
            "",
            &format!(
                "{file}:1:19: error: expected a string with no substitution\n\
                 members = [\"app\", 1]\n                  ^\n\
                 {file}:2:1: error: a workspace has no key of this name\n\
                 title = 1\n^^^^^\n"
            ),
        )
    };
    for args in [
        &["check"][..],
        &["build"],
        &["run"],
        &["test"],
        &["check", "tool"],
    ] {
        let run = hype(&root, args);
        let Run { stderr, .. } = of_the_workspace("workspace.hype");
        assert!(run.stderr.starts_with(&stderr), "{args:?}: {}", run.stderr);
        assert_eq!(run.status, Some(1), "{args:?}");
    }
}

#[test]
fn a_member_lies_in_its_workspace() {
    let root = SCRATCH.folder(
        "stray",
        &[
            ("workspace.hype", b"members = [\"inner/lib\"]"),
            ("inner/workspace.hype", b"members = [\"lib\"]"),
            ("inner/lib/package.hype", b"name = \"mona.lib\""),
            ("inner/lib/src/lib.hype", b""),
        ],
    );
    let stray = "workspace.hype: error: the member `inner/lib` is behind a link, or in a \
                 workspace of its own\n";
    assert_eq!(hype(&root, &["check"]), gave(1, "", stray));
    // The nearest workspace is the one that counts.
    assert_eq!(hype(&root, &["check", "inner"]), gave(0, "", ""));
    assert_eq!(hype(&root, &["check", "inner/lib"]), gave(0, "", ""));

    fs::write(root.join("workspace.hype"), "members = [\"gone\"]").unwrap();
    assert_not_loaded(&root, "gone: error: ");
}

/// Tests that end in each way there is, the first of them the slowest.
const TESTED: &str = r#"//- package
name = "mona.tested"
unsafe = true
dependencies = (std: (path: "../library/std"), lib: (path: "../lib"))
//- main
use lib.number.one
use std.panic.assert_eq

@test
fn counts() {
    mut n = 0_u64
    while n < 20000000 { n += 1 }
    assert_eq(n, 20000000)
}

@test
fn is_not_equal() { assert_eq(one() + 1, 3) }

@test
fn overflows() {
    mut n = 255_u8
    n += u8.from(one())
}
//- world.map
use std.fs.File
use std.fs.Fs
use std.fs.OpenMode
use std.io_error.IoError
use std.out.Out
use std.out.print

@test
fn fails() -> Result[(), i64] { fail 7 }

@test
fn finds_the_file_of_its_package() -> Result[(), IoError] uses impl Fs {
    let mark = File.open("mark", OpenMode.Read)?
    mark.close()
}

@test
fn prints() uses impl Out { print("a line\nand the start of one") }

@test
fn prints_and_fails() -> Result[(), &Str] uses impl Out {
    print("a line\nand the start of one")
    fail "no more"
}
"#;

/// Writes the package of [`TESTED`] as `case` under `group`, beside the library.
fn tested(group: &str, case: &str) -> PathBuf {
    let (name, above) = package(group, &format!("{case}.hype"), TESTED);
    library_beside(group);
    SCRATCH.folder(
        &format!("{group}/lib"),
        &[
            ("package.hype", b"name = \"mona.lib\""),
            (
                "src/number.hype",
                b"pub fn one() -> i32 { 1 }\n@test\nfn is_not_run() { let _x = 1_i32 / (one() - 1) }\n",
            ),
        ],
    );
    let folder = above.join(name);
    fs::write(folder.join("mark"), "").unwrap();
    folder
}

#[test]
fn the_tests_of_a_package_are_run_and_reported_in_their_order() {
    let folder = tested("tests-all", "tested");
    let expected = "\
test main.counts ... ok
test main.is_not_equal ... failed
    src/main.hype:12:21: panic: not equal
      left:  2
      right: 3
test main.overflows ... failed
    src/main.hype:17:5: panic: integer overflow
test world.map.fails ... failed
    error: 7
test world.map.finds_the_file_of_its_package ... ok
test world.map.prints ... ok
test world.map.prints_and_fails ... failed
    a line
    and the start of one
    error: no more

4 of 7 tests failed
";
    let failed = |stdout: &str| Run {
        status: Some(1),
        stdout: String::from(stdout),
        stderr: String::new(),
    };
    // From above the package: a test runs in the package's folder all the same.
    let above = folder.parent().unwrap();
    assert_eq!(hype(above, &["test", "tested"]), failed(expected));
    assert_eq!(hype(&folder, &["test", "--jobs", "1"]), failed(expected));

    let program = format!(
        "build/{ARCH}-{OS}/tested.test{}",
        std::env::consts::EXE_SUFFIX
    );
    let program = folder.join(program);
    let one = ended(Command::new(&program).arg("main.is_not_equal"), &folder);
    assert_eq!(
        one,
        Run {
            status: Some(101),
            stdout: String::new(),
            stderr: String::from("src/main.hype:12:21: panic: not equal\n  left:  2\n  right: 3\n"),
        }
    );
    let several = "error: an executable of tests takes one argument, the name of a test\n";
    for (args, error) in [
        (&["main.is_not"][..], "error: no test `main.is_not`\n"),
        (&[], several),
        (&["main.counts", "main.counts"], several),
    ] {
        assert_eq!(
            ended(Command::new(&program).args(args), &folder),
            Run {
                status: Some(1),
                stdout: String::new(),
                stderr: String::from(error),
            },
            "{args:?}"
        );
    }
}

#[test]
fn the_tests_whose_name_holds_a_text_are_run() {
    let folder = tested("tests-only", "tested");
    let run = |status, stdout: &str, stderr: &str| Run {
        status: Some(status),
        stdout: String::from(stdout),
        stderr: String::from(stderr),
    };
    assert_eq!(
        hype(&folder, &["test", "--only", "map.prints"]),
        run(
            1,
            "test world.map.prints ... ok\ntest world.map.prints_and_fails ... failed\n    \
             a line\n    and the start of one\n    error: no more\n\n1 of 2 tests failed, 5 not run\n",
            ""
        )
    );
    assert_eq!(
        hype(&folder, &["test", "--only", "counts"]),
        run(
            0,
            "test main.counts ... ok\n\n1 test passed, 6 not run\n",
            ""
        )
    );
    // A dependency's is none of them.
    assert_eq!(
        hype(&folder, &["test", "--only", "is_not_run"]),
        run(1, "", "error: no test's name holds `is_not_run`\n")
    );
}

#[test]
fn a_package_with_no_tests_passes() {
    let passed = Run {
        status: Some(0),
        stdout: String::from("0 tests passed\n"),
        stderr: String::new(),
    };
    // It has no `main` either.
    let folder = SCRATCH.folder(
        "no-tests/lib",
        &[
            ("package.hype", b"name = \"mona.lib\""),
            ("src/lib.hype", b"pub fn one() -> i32 { 1 }\n"),
        ],
    );
    assert_eq!(hype(&folder, &["test"]), passed);
    assert!(!folder.join("build").exists());
}

/// A program holds none of its package's tests.
#[test]
fn a_program_is_the_same_with_a_test_and_without() {
    let build = |case: &str, text: &str| {
        let (name, above) = package("tests-left-out", case, text);
        assert_eq!(hype(&above, &["build", &name]).stderr, "");
        let program = format!("build/{ARCH}-{OS}/{}", executable_name(&name, OS));
        fs::metadata(above.join(&name).join(program)).unwrap().len()
    };
    library_beside("tests-left-out");
    let head = "//- package\nname = \"corpus.CASE\"\nunsafe = true\n\
                dependencies = (std: (path: \"../library/std\"))\n//- main\nuse std.panic.assert_eq\nfn main() { assert_eq(1_i32, 1) }\n";
    let test = "@test\nfn a_test() { assert_eq(\"one\", \"two\") }\n";
    let without = build("none.hype", &head.replace("CASE", "none"));
    let with = build("some.hype", &(head.replace("CASE", "some") + test));
    assert_eq!(without, with);
}
