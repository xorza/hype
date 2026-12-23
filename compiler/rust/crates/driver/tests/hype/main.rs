//! `bootstrap` as it is run: the executable, a package on disk, what it prints and the status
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

use corpus::{
    Executable, Fixture, Half, Mode, Outcome, Scratch, Suite, hype_files, repository, side_by_side,
    tests_folder,
};
use syntax::Tokens;

mod debug_info;
mod debugger;
mod formatter;
mod lsp;
mod processor;
mod random_program;
mod releases;
mod run_and_test;
mod self_hosted;

/// A test function is handed nothing, so what they share is a static.
static SCRATCH: LazyLock<Scratch> =
    LazyLock::new(|| Scratch::lock(Path::new(env!("CARGO_TARGET_TMPDIR"))));

/// The cases the compiler in Rust leaves no file of out.
const OF_BOTH: Half = Half::OfBoth(Tokens::leaves_out);
/// The others, which the compiler in Hype alone is held to.
const OF_HYPE: Half = Half::OfHype(Tokens::leaves_out);

/// What one run of a program gave. Paths in `stderr` are written with `/` on every system.
#[derive(Debug, PartialEq, Eq)]
struct Run {
    status: Option<i32>,
    stdout: String,
    stderr: String,
}

fn bootstrap(folder: &Path, args: &[&str]) -> Run {
    ended(
        Command::new(env!("CARGO_BIN_EXE_bootstrap")).args(args),
        folder,
    )
}

/// The command that runs the executable `build` has written for this machine of the package `name`
/// in the folder `above`.
fn native(above: &Path, name: &str) -> Command {
    let host = format!("{ARCH}-{OS}");
    let folder = above.join(name).join("build").join(&host);
    Command::new(folder.join(executable_name(name, &host)))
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
Usage: bootstrap <command> [package] [options] [-- arguments]

Commands:
  check        Report every error in a package
  interpret    Run a package's program in the compiler
  build        Compile a package's program to an executable
  help         Print this text

Options of check, interpret and build:
  --target <arch>-<os>    What the program is compiled for, as aarch64-linux: this machine
                          where none is named

Options of build:
  --output <path>         Where the executable is written: build/<target>/<name> in the
                          package's folder, or its workspace's, where none is named

What follows `--` goes to the program that interpret runs.

A package is a folder with a `package.hype` and a `src`: the current folder where none is named.
In the folder of a `workspace.hype`, a command takes each package it lists; interpret takes the one
that has a program.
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

/// The one of [`TARGETS`] this machine is, for which it runs the cases of `tests/run`: in CI each
/// target has a machine.
fn here() -> (&'static str, &'static [u8]) {
    let host = format!("{ARCH}-{OS}");
    let found = TARGETS.into_iter().find(|&(target, _)| target == host);
    found.expect("the compiler is developed on a machine it builds for")
}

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
    assert_eq!(bootstrap(&packages(), &["check", "clean"]), silent);
    assert_eq!(bootstrap(&packages().join("clean"), &["check"]), silent);
    assert_eq!(
        bootstrap(&packages().join("clean"), &["check", "."]),
        silent
    );
    // The standard library too, which a case of `tests/run` names.
    let library = repository().join("library");
    assert_eq!(bootstrap(&library, &["check", "std"]), silent);
    // Nothing runs the tests of `core` alone, and that is no error of its own.
    assert_eq!(bootstrap(&library, &["check", "core"]), silent);
}

#[test]
fn every_error_of_a_package_prints_in_one_order() {
    // The manifest, then each folder's files by name, then its folders: `src/b.hype` is
    // read, has no error, and stands before `src/a/deep.hype`.
    let expected = "\
errors/package.hype:1:10: error: expected `true` or `false`
unsafe = maybe
         ^^^^^
errors/package.hype:2:8: error: a package's name is an owner and a package, as `\"mona.game\"`: each a lowercase letter, then lowercase letters, digits and `_`, 32 at most, and no device of Windows, as `aux`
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
        bootstrap(&packages(), &["check", "errors"]),
        Run {
            status: Some(1),
            stdout: String::new(),
            stderr: String::from(expected),
        }
    );
    // From inside the package a file is named from there, by `.` or by nothing.
    let inside = expected.replace("errors/", "");
    for args in [&["check"][..], &["check", "."]] {
        let run = bootstrap(&packages().join("errors"), args);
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
            bootstrap(&packages(), args),
            Run {
                status: Some(1),
                stdout: String::new(),
                stderr: String::from(expected),
            },
            "{args:?}"
        );
    }
}

/// A package named `hype.core` in the workspace of what is built is the one each of them sees, where
/// the compiler's own has no module `answer`.
#[test]
fn a_member_takes_the_place_of_the_core_the_compiler_holds() {
    let run = bootstrap(&packages(), &["interpret", "own_core/app"]);
    // 42 less its half.
    assert_eq!(run, gave(21, "", ""));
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
            bootstrap(&above, args),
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
        (&["run", "clean"], "no command `run`"),
        (&["build", "clean", "--target"], "`--target` names nothing"),
        (&["build", "--target", "linux"], "no target `linux`"),
        (&["test"], "no command `test`"),
        (&["interpret", "--output", "a"], "no option `--output`"),
        (
            &["build", "--output", "a", "--output", "b"],
            "`--output` is given twice",
        ),
    ];
    for (args, error) in cases {
        assert_eq!(
            bootstrap(&packages(), args),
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
            bootstrap(&packages(), &[help]),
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

/// Removes from the folder `package`, and what is in it, the files that the compiler in Rust leaves out
/// of a package, each with the modules in its folder: what is left is the same to both compilers.
fn leave_out(package: &Path) {
    let mut folders = vec![package.to_path_buf()];
    while let Some(folder) = folders.pop() {
        for entry in fs::read_dir(folder).unwrap() {
            let path = entry.unwrap().path();
            // The folder of a file that is left out went with it.
            if path.is_dir() {
                folders.push(path);
            } else if path.extension().is_some_and(|it| it == "hype")
                && Tokens::leaves_out(&fs::read_to_string(&path).unwrap())
            {
                let below = path.with_extension("");
                if below.exists() {
                    fs::remove_dir_all(&below).unwrap();
                    folders.retain(|folder| *folder != below);
                }
                fs::remove_file(path).unwrap();
            }
        }
    }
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

/// Holds each case of a suite to what `bootstrap` gives for it, run with `args` before the
/// package's name.
fn check_programs(suite: Suite, args: &[&str]) {
    // A folder a command, as two tests may run a case at one time.
    let folder = format!("{}_{}", suite.name(), args[0]);
    library_beside(&folder);
    suite
        .corpus()
        .of(OF_BOTH)
        .check(Mode::from_env(), |case, text| {
            let (name, above) = package(&folder, case, text);
            let args: Vec<&str> = args.iter().copied().chain([name.as_str()]).collect();
            vec![Outcome {
                extension: "out",
                text: transcript(bootstrap(&above, &args)),
            }]
        });
}

/// The programs both the interpreter and an executable run, to one result: here in the
/// interpreter, which answers the calls of this machine's system.
#[test]
fn run() {
    let (target, _) = here();
    check_programs(Suite::Run, &["interpret", "--target", target]);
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
    let corpus = Suite::Target.corpus().of(OF_BOTH);
    corpus.check(Mode::from_env(), |case, text| {
        let (name, above) = package("target", case, text);
        let mut out = String::new();
        for (target, _) in TARGETS {
            let built = bootstrap(&above, &["build", "--target", target, &name]);
            let is_built = built.status == Some(0);
            writeln!(out, "=== {target}: build").unwrap();
            out.push_str(&transcript(built));
            if !is_built {
                continue;
            }
            let interpreted =
                transcript(bootstrap(&above, &["interpret", "--target", target, &name]));
            let is_refused = interpreted.contains("error: the interpreter ");
            if target == host && !is_refused {
                let native = transcript(ended(&mut native(&above, &name), &above));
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

/// The programs of `tests/run` as executables: each is built for this machine and run, to the `.out`
/// the interpreter gives.
#[test]
fn run_native() {
    let (target, mark) = here();
    library_beside("run_native");
    let wrong = side_by_side(&Suite::Run.corpus().of(OF_BOTH).cases(), |_, case| {
        let text = fs::read_to_string(case).unwrap();
        let expected = fs::read_to_string(case.with_extension("out")).unwrap();
        let file_name = case.file_name().unwrap().to_str().unwrap();
        let (name, above) = package("run_native", file_name, &text);
        let built = bootstrap(&above, &["build", "--target", target, &name]);
        assert_eq!(transcript(built), "--- status 0\n", "{name}");
        let folder = above.join(&name).join("build").join(target);
        executable(&folder.join(executable_name(&name, target)), mark);
        let given = transcript(ended(&mut native(&above, &name), &above));
        if given == expected {
            return String::new();
        }
        format!("{name}:\n{given}expected:\n{expected}\n")
    });
    let wrong = wrong.concat();
    assert!(wrong.is_empty(), "{wrong}");
}

/// Each address the data of an executable holds is listed for the loader, and is of what the
/// program refers to: for every target, as the machine that runs this is one alone.
#[test]
fn an_executable_lists_each_address_its_data_holds() {
    const PROGRAM: &str = "\
//- package
name = \"mona.tables\"
allow_unsafe = [\"hype.std\"]
dependencies = (std: (path: \"../library/std\"))
//- main
comptime LINE = [\"many\", \"last\", \"many\", \"many\"]
comptime LINES = [LINE, LINE, LINE, LINE, LINE, LINE, LINE, LINE]
comptime PAGES = [LINES, LINES, LINES, LINES, LINES, LINES, LINES, LINES, LINES]
comptime TABLE = Table(first: &PAGES, copies: [PAGES, PAGES, PAGES, PAGES])
comptime Pages = Array[Array[Array[&Str, 4], 8], 9]

struct Table { first: &Pages, copies: Array[Pages, 4] }

fn text(table: &Table, nth: usize) -> &Str { table.copies[nth][0][0][0] }

fn main() -> u8 { u8.wrapping_from(text(&TABLE, 1).len()) }
";
    library_beside("tables");
    let (name, above) = package("tables", "tables.hype", PROGRAM);
    for (target, mark) in TARGETS {
        let built = bootstrap(&above, &["build", "--target", target, &name]);
        assert_eq!(transcript(built), "--- status 0\n", "{target}");
        let folder = above.join(&name).join("build").join(target);
        let file = executable(&folder.join(executable_name(&name, target)), mark);
        let read = Executable::read(&file);
        let word = |bytes: &[u8]| u64::from_le_bytes(bytes[..8].try_into().unwrap());
        let addresses = Executable::addresses(&file).unwrap_or_else(|| {
            // One that is not moved has them in a section of their own, and no other word of
            // it is past the first page.
            let data = read.section("data.rel.ro").unwrap();
            let words = (data.addr..).step_by(8).zip(data.bytes.as_chunks::<8>().0);
            let words = words.map(|(at, bytes)| (at, u64::from_le_bytes(*bytes)));
            words.filter(|&(_, held)| held > 0x1000).collect()
        });
        // `PAGES` is there five times, of 9 * 8 * 4 texts, a quarter of them the last, and one
        // more address is of the first.
        let mut texts = [0; 2];
        let mut others = Vec::new();
        for &(place, held) in &addresses {
            assert_eq!(place % 8, 0, "{target}");
            match &read.at(held)[..4] {
                b"many" => texts[0] += 1,
                b"last" => texts[1] += 1,
                _ => {
                    others.push(held);
                    continue;
                }
            }
            assert_eq!(word(&read.at(place)[8..]), 4, "{target}");
        }
        assert_eq!(texts, [5 * 9 * 8 * 3, 5 * 9 * 8], "{target}");
        let held: HashMap<u64, u64> = addresses.iter().copied().collect();
        assert_eq!(held.len(), addresses.len(), "{target}");
        // The library's data has some of its own, as the table of what a panic prints.
        let is_first = |at: &&u64| {
            held.get(at)
                .is_some_and(|&to| read.at(to).starts_with(b"many"))
        };
        assert_eq!(others.iter().filter(is_first).count(), 1, "{target}");
    }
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
        assert_eq!(
            bootstrap(&above, &["build", "pong", "--target", target]),
            silent
        );
        let first = executable(&built, mark);
        fs::remove_dir_all(package.join("build")).unwrap();
        assert_eq!(bootstrap(&package, &["build", "--target", target]), silent);
        // Two builds of one program are the same bytes, and the second replaces the first.
        assert_eq!(executable(&built, mark), first);
        assert_eq!(
            bootstrap(&package, &["build", ".", "--target", target]),
            silent
        );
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
        assert_eq!(bootstrap(&above, &args), silent);
        assert_eq!(executable(&above.join("out/bin/game"), mark), first);
        fs::remove_dir_all(package.join("build")).unwrap();

        // It names its functions, which a debugger shows the stack by.
        assert!(
            first.windows(9).any(|bytes| bytes == b"main.main"),
            "{target}"
        );

        // A path that is a folder is no place for a file.
        let run = bootstrap(
            &above,
            &["build", "pong", "--target", target, "--output", "pong"],
        );
        assert!(run.stderr.starts_with("pong: error: "), "{run:?}");
        assert_eq!(run.status, Some(1));
    }

    // A target with no backend yet is one, and says so.
    let above = SCRATCH.folder("build_outputs", &[]);
    SCRATCH.folder("build_outputs/pong", &files);
    let run = bootstrap(&above, &["build", "pong", "--target", "aarch64-windows"]);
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

fn print(text: &Str) uses Out {
    Out.write(text) catch _ { }
    Out.write("\n") catch _ { }
}

fn print_args() uses Env, Out {
    match Env.args() {
        Ok(args) => {
            for nth in 1..args.len() {
                print(args[nth])
            }
        },
        Err(error) => print(if error.index == 2 { "the second is not UTF-8" } else { "wrong" }),
    }
}

fn main() uses Env, Out {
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

fn main() -> Result[u8, ArgsError] uses Env {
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
            "{program}//- package\nname = \"corpus.env\"\nallow_unsafe = [\"hype.std\"]\ndependencies = (std: (path: \"../library/std\"))\n"
        ),
    );
    library_beside(group);
    let host = format!("{ARCH}-{OS}");
    let mut commands = Vec::new();
    for (target, _) in TARGETS {
        let mut interpret = Command::new(env!("CARGO_BIN_EXE_bootstrap"));
        interpret.args(["interpret", "--target", target, &name]);
        if !args.is_empty() {
            interpret.arg("--").args(args);
        }
        commands.push(interpret);
        if target == host {
            assert_eq!(bootstrap(&above, &["build", &name]), printed(""));
            let mut run = native(&above, &name);
            run.args(args);
            commands.push(run);
        }
    }
    for mut run in commands {
        run.env_remove("HYPE_A");
        if let Some(value) = var {
            run.env("HYPE_A", value);
        }
        assert_eq!(ended(&mut run, &above), *expected, "{run:?}");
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

fn show(name: &Str) uses Env, Out {
    match Env.var(name) {
        Ok(Some(value)) => Out.print(value),
        Ok(None) => Out.print("none"),
        Err(_) => Out.print("not UTF-8"),
    }
}

fn main() uses Env, Out {
    show("HYPE_É")
    show("Hype_é")
    show("HYPE_")
    show("HYPE_É2")
    show("HYPE_É=a")
    show("")
}
"#;
    let manifest = "//- package\nname = \"corpus.var\"\n\
                    allow_unsafe = [\"hype.std\"]\n\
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
        let mut interpret = Command::new(env!("CARGO_BIN_EXE_bootstrap"));
        interpret.args(["interpret", "--target", target, &name]);
        let mut commands = vec![interpret];
        if target == host {
            assert_eq!(bootstrap(&above, &["build", &name]), printed(""));
            commands.push(native(&above, &name));
        }
        for mut command in commands {
            command.env("HYPE_É", "a=b");
            assert_eq!(ended(&mut command, &above), expected, "{command:?}");
        }
    }
}

/// Runs the executable of `children` that was built in its folder `package`: the program starts
/// itself, and checks what each child did.
fn starts_others(package: &Path) {
    const SEEN: &str = "\
both outputs
19 arguments
variables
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
    let target = format!("{ARCH}-{OS}");
    let executable = Path::new("build")
        .join(&target)
        .join(executable_name("children", &target));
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
    assert_eq!(bootstrap(&package, &["build"]), printed(""));
    starts_others(&package);

    let run = bootstrap(&package, &["interpret"]);
    // What it has none of is a system call on Linux, and a function elsewhere.
    let starts = [
        "error: the interpreter answers no system call",
        "error: the interpreter has no external function",
    ];
    let is_refused = starts.iter().any(|start| run.stderr.starts_with(start));
    assert!(is_refused, "{}", run.stderr);
    assert_eq!(run.status, Some(1));
}

#[test]
fn a_child_is_waited_for() {
    const PROGRAM: &str = r#"//- package
name = "corpus.forgotten"
allow_unsafe = ["hype.std"]
dependencies = (std: (path: "../library/std"))
//- main
use core.io_error.IoError
use std.process.{Child, Command, Processes, Streams}

fn main() -> Result[(), IoError] uses Processes {
    let child = Child.start(&Command(program: "a", args: &[], vars: &[], folder: None, streams: Streams.Read))?
}
"#;
    const ERROR: &str = "\
forgotten/src/main.hype:6:1: error: `child` is must-close, and is neither closed nor passed on here
}
^
";
    let (name, above) = package("forgotten", "forgotten.hype", PROGRAM);
    library_beside("forgotten");
    assert_eq!(bootstrap(&above, &["check", &name]), gave(1, "", ERROR));
}

/// In the interpreter for each target and as an executable where this machine is one.
#[test]
fn a_program_reads_its_input() {
    const PROGRAM: &str = r#"//- package
name = "corpus.input"
allow_unsafe = ["hype.std"]
dependencies = (std: (path: "../library/std"))
//- main
use core.alloc.Heap
use std.input.In
use core.io_error.IoError
use std.out.Out

fn main(heap: Heap) -> Result[(), IoError] uses In, Out {
    mut first = [0_u8, 0, 0, 0]
    let count = In.read(&mut first)?
    Out.print("${count}: ${first[0]}")
    let rest = In.read_text(heap)?
    Out.print("${rest.len()}: ${rest}")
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
    let interpret = |target| {
        let mut command = Command::new(env!("CARGO_BIN_EXE_bootstrap"));
        command.args(["interpret", "--target", target, &name]);
        command
    };
    let mut commands: Vec<Command> = TARGETS.iter().map(|&(of, _)| interpret(of)).collect();
    if TARGETS.iter().any(|&(target, _)| target == host) {
        assert_eq!(bootstrap(&above, &["build", &name]), printed(""));
        commands.push(native(&above, &name));
    }
    for command in &mut commands {
        for (input, expected) in &cases {
            let given = fed(command, &above, input);
            assert_eq!(given, *expected, "{command:?}, {} bytes", input.len());
        }
    }
}

/// The next file opened would have the number of the stream.
#[cfg(unix)]
#[test]
fn a_stream_that_is_closed_is_no_other_file() {
    let (name, above) = package(
        "closed",
        "closed.hype",
        "//- package
name = \"corpus.closed\"
allow_unsafe = [\"hype.std\"]
dependencies = (std: (path: \"../library/std\"))
//- main
use core.io_error.IoError
use std.fs.{File, Fs, OpenMode}
use std.input.In
use std.out.Out

fn main() -> Result[(), IoError] uses Fs, In, Out {
    let first = File.open(\"first\", OpenMode.Write)?
    defer first.close()
    let second = File.open(\"second\", OpenMode.Write)?
    defer second.close()
    first.write(\"1\".as_bytes())?
    second.write(\"2\".as_bytes())?
    Out.print(\"out\")
    Out.write_error(\"error\\n\")?
    mut room = [0_u8, 0, 0, 0]
    first.write(if In.read(&mut room)? == 0 { \"none\" } else { \"some\" }.as_bytes())
}
",
    );
    library_beside("closed");
    assert_eq!(bootstrap(&above, &["build", &name]), printed(""));
    let program = native(&above, &name);
    for (closed, expected) in [
        ("", gave(0, "out\n", "error\n")),
        ("0<&-", gave(0, "out\n", "error\n")),
        ("1>&-", gave(0, "", "error\n")),
        ("0<&- 1>&- 2>&-", gave(0, "", "")),
    ] {
        let mut command = Command::new("sh");
        command.args(["-c", &format!("exec \"$0\" {closed}")]);
        command.arg(program.get_program());
        assert_eq!(ended(&mut command, &above), expected, "{closed}");
        assert_eq!(fs::read_to_string(above.join("first")).unwrap(), "1none");
        assert_eq!(fs::read_to_string(above.join("second")).unwrap(), "2");
    }
}

/// The system's own way, on Linux and macOS, is to end the program by a signal.
#[test]
fn a_print_that_cannot_be_written_panics() {
    let (name, above) = package(
        "unwritten",
        "unwritten.hype",
        "//- package
name = \"corpus.unwritten\"
allow_unsafe = [\"hype.std\"]
dependencies = (std: (path: \"../library/std\"))
//- main
use core.io_error.IoError
use std.out.Out

fn main() uses Out {
    if Out.write(\"1\") == Err(IoError.BrokenPipe) {
        Out.write_error(\"nobody reads\\n\").drop()
    }
    Out.print(1_i64)
}
",
    );
    library_beside("unwritten");
    assert_eq!(bootstrap(&above, &["build", &name]), printed(""));
    let mut interpret = Command::new(env!("CARGO_BIN_EXE_bootstrap"));
    interpret.args(["interpret", &name]);
    for mut command in [interpret, native(&above, &name)] {
        let (reader, writer) = std::io::pipe().unwrap();
        drop(reader);
        let error = "\
nobody reads
hype.std/src/out.hype:25:27: panic: nothing more is printed: the pipe is closed
";
        let run = ended(command.stdout(writer), &above);
        assert_eq!(run, gave(101, "", error), "{command:?}");
    }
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
            bootstrap(&package, args),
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
            bootstrap(&package, &["interpret"]),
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
        bootstrap(&examples, &["interpret", "tour"]),
        Run {
            status: Some(101),
            // Eleven Fibonacci numbers, the areas 4 * 3 and 6 * 5, the largest square in
            // 30, a square found, and the eight steps from 6 to 1.
            stdout: String::from("0\n1\n1\n2\n3\n5\n8\n13\n21\n34\n55\n12\n30\n5\n1\n8\n"),
            // From 27 the ninth step is 47 * 3, past 127.
            stderr: String::from("src/main.hype:27:17: panic: integer overflow\n"),
        }
    );
}

/// The run of `check` on a folder that cannot be loaded: its status is 1, it prints one
/// line, and the line starts with this.
fn assert_not_loaded(folder: &Path, line_start: &str) {
    let run = bootstrap(folder, &["check"]);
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
    let no_folder = bootstrap(&no_manifest, &["check", "src/main.hype"]);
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

/// A package with what programs leave beside a file under names that start with a `.`: no module of it.
fn with_dot_names(group: &str) -> PathBuf {
    let folder = SCRATCH.folder(
        group,
        &[
            ("package.hype", b"name = \"mona.game\"\n"),
            ("src/main.hype", b"fn main() { }\n"),
            ("src/._main.hype", b"\x00\x05\x16\x07\xff"),
            ("src/.old/main.hype", b"no module"),
            ("src/.hype", b"no module"),
        ],
    );
    // As Emacs keeps beside a file that is being changed: it leads to nothing.
    #[cfg(unix)]
    std::os::unix::fs::symlink("somebody@a.1:2", folder.join("src/.#main.hype")).unwrap();
    folder
}

#[test]
fn a_name_that_starts_with_a_dot_is_no_module() {
    let folder = with_dot_names("dot_names");
    assert_eq!(bootstrap(&folder, &["check"]), printed(""));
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
    let run = bootstrap(&at_bound, &["check"]);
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
            ("text/src/words.hype", b"export fn f() { 1_i32 }"),
        ],
    );
    let run = bootstrap(&packages.join("app"), &["check"]);
    assert_eq!(
        run,
        Run {
            status: Some(1),
            stdout: String::new(),
            stderr: String::from(
                "../text/src/words.hype:1:17: error: this value is not used: \
                 `.drop()` discards it
export fn f() { 1_i32 }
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
    let run = bootstrap(&root, &["check", "app"]);
    let stray = bootstrap(&root, &["check"]);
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
        bootstrap(&packages.join("a"), &["check"]),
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
                  allow_unsafe = [\"hype.std\"]\n\
                  dependencies = (std: (path: \"../library/std\"), lib: (path: \"libs/lib\"))\n",
            ),
            (
                "app/package.hype",
                b"name = \"mona.app\"\ndependencies = (std: workspace, lib: workspace)\n",
            ),
            (
                "app/src/main.hype",
                b"use lib.number.one\n\nfn main() -> u8 {\n    one()\n}\n\ntest \"runs\" { }\n",
            ),
            (
                "libs/lib/package.hype",
                b"name = \"mona.lib\"\ndependencies = (std: workspace)\n",
            ),
            (
                "libs/lib/src/number.hype",
                b"export fn one() -> u8 {\n    1\n}\n\ntest \"counts\" { }\n",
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
        assert_eq!(bootstrap(folder, args), gave(0, "", ""), "{args:?}");
    }

    // Each program is what it is where its package is built alone.
    let folder = root.join("build").join(&host);
    let program = |package: &str| {
        let program = folder.join(executable_name(package, &host));
        let bytes = fs::read(&program).unwrap();
        fs::remove_file(program).unwrap();
        bytes
    };
    assert_eq!(bootstrap(&root, &["build"]), gave(0, "", ""));
    let together = ["app", "tool"].map(program);
    // They go to one folder, from wherever one is built.
    assert_eq!(bootstrap(&root, &["build", "app"]), gave(0, "", ""));
    assert_eq!(bootstrap(&root.join("tool"), &["build"]), gave(0, "", ""));
    assert_eq!(together, ["app", "tool"].map(program));
    assert!(!root.join("app/build").exists());
    // A package that is not listed keeps its own.
    assert_eq!(bootstrap(&root, &["build", "alone"]), gave(0, "", ""));
    fs::metadata(root.join("alone/build").join(&host)).unwrap();

    // No two members write one file, whether one is built or all, unless a path is named.
    let manifest = fs::read_to_string(root.join("tool/package.hype")).unwrap();
    let executable = |name: &str| {
        let text = format!("{manifest}executable = \"{name}\"\n");
        fs::write(root.join("tool/package.hype"), text).unwrap();
    };
    executable("app");
    let shared = |first: &str, second: &str, workspace: &str| {
        let text = format!(
            "{workspace}: error: the executables of `mona.{first}` and `mona.{second}` are both \
             `app`: an `executable` in the manifest of one names it another way\n"
        );
        gave(1, "", &text)
    };
    let file = "workspace.hype";
    assert_eq!(bootstrap(&root, &["build"]), shared("app", "tool", file));
    assert_eq!(
        bootstrap(&root, &["build", "tool"]),
        shared("tool", "app", file)
    );
    let above_file = "../workspace.hype";
    let from_tool = bootstrap(&root.join("tool"), &["build"]);
    assert_eq!(from_tool, shared("tool", "app", above_file));
    let named = ["build", "tool", "--output", "tool.exe"];
    assert_eq!(bootstrap(&root, &named), gave(0, "", ""));
    executable("lib");
    // `lib` has no program, so its name is free.
    assert_eq!(bootstrap(&root, &["build"]), gave(0, "", ""));
    program("lib");
    program("app");
    fs::write(root.join("tool/package.hype"), manifest).unwrap();

    // Two programs: a command that takes one is told which.
    let several = "workspace.hype: error: several members have a program: `app`, `tool`: the \
                   command takes the folder of one\n";
    for args in [&["interpret"][..], &["build", "--output", "program"]] {
        assert_eq!(bootstrap(&root, args), gave(1, "", several), "{args:?}");
    }
    assert_eq!(bootstrap(&root, &["interpret", "tool"]), gave(2, "", ""));
}

#[test]
fn a_workspace_lists_what_may_have_unsafe_code_for_its_members() {
    let root = workspace("unsafe_packages");
    let shared = "dependencies = (std: (path: \"../library/std\"), lib: (path: \"libs/lib\"))\n";
    let members = "members = [\"app\", \"libs/lib\", \"tool\"]\n";
    fs::write(root.join("workspace.hype"), format!("{members}{shared}")).unwrap();
    // A member has its own word alone.
    fs::write(
        root.join("libs/lib/package.hype"),
        "name = \"mona.lib\"\nunsafe = true\ndependencies = (std: workspace)\n",
    )
    .unwrap();
    let refused = "workspace.hype: error: `hype.std` may have `unsafe` code, which this file \
                   allows only to the packages it lists, as `allow_unsafe = [\"hype.std\"]`\n\
                   app/package.hype:2:17: note: it is taken here\n\
                   dependencies = (std: workspace, lib: workspace)\n                ^^^\n";
    for package in [".", "app"] {
        assert_eq!(
            bootstrap(&root, &["check", package]),
            gave(1, "", refused),
            "{package}"
        );
    }
}

#[test]
fn a_program_is_found_among_the_members() {
    let root = workspace("one_program");
    let list = |members: &str| {
        let shared = "(std: (path: \"../library/std\"), lib: (path: \"libs/lib\"))";
        let text = format!(
            "members = [{members}]\nallow_unsafe = [\"hype.std\"]\ndependencies = {shared}\n"
        );
        fs::write(root.join("workspace.hype"), text).unwrap();
    };
    list("\"libs/lib\", \"tool\"");
    assert_eq!(bootstrap(&root, &["interpret"]), gave(2, "", ""));
    list("\"libs/lib\"");
    for command in ["interpret", "build"] {
        assert_eq!(
            bootstrap(&root, &[command]),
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
    assert_eq!(bootstrap(&root, &["interpret"]), gave(7, "", ""));
    assert_eq!(bootstrap(&root, &["interpret", "tool"]), gave(2, "", ""));
    assert_eq!(bootstrap(&root, &["check"]), gave(0, "", ""));
}

#[test]
fn what_is_wrong_in_a_workspace_is_told_once_and_by_the_shortest_path() {
    let root = workspace("wrong_workspace");
    let write = |file: &str, text: &str| fs::write(root.join(file), text).unwrap();
    write(
        "libs/lib/src/number.hype",
        "export fn one() -> u8 { true }\n",
    );
    let wrong = |file: &str| {
        gave(
            1,
            "",
            &format!(
                "{file}:1:25: error: expected `u8`, found `bool`\n\
                 export fn one() -> u8 {{ true }}\n                        ^^^^\n"
            ),
        )
    };
    assert_eq!(
        bootstrap(&root, &["check"]),
        wrong("libs/lib/src/number.hype")
    );
    assert_eq!(
        bootstrap(&root, &["check", "app"]),
        wrong("libs/lib/src/number.hype")
    );
    assert_eq!(
        bootstrap(&root.join("app"), &["check"]),
        wrong("../libs/lib/src/number.hype")
    );

    // A package that no workspace lists takes nothing from one, though it lies in its folder.
    write(
        "alone/package.hype",
        "name = \"mona.alone\"\ndependencies = (lib: workspace)\n",
    );
    assert_eq!(
        bootstrap(&root, &["check", "alone"]),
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
        &["interpret"],
        &["check", "tool"],
    ] {
        let run = bootstrap(&root, args);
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
    assert_eq!(bootstrap(&root, &["check"]), gave(1, "", stray));
    // The nearest workspace is the one that counts.
    assert_eq!(bootstrap(&root, &["check", "inner"]), gave(0, "", ""));
    assert_eq!(bootstrap(&root, &["check", "inner/lib"]), gave(0, "", ""));

    fs::write(root.join("workspace.hype"), "members = [\"gone\"]").unwrap();
    assert_not_loaded(&root, "gone: error: ");
}

/// A program holds none of its package's tests.
#[test]
fn a_program_is_the_same_with_a_test_and_without() {
    let build = |case: &str, text: &str| {
        let (name, above) = package("tests-left-out", case, text);
        assert_eq!(bootstrap(&above, &["build", &name]).stderr, "");
        let program = format!("build/{ARCH}-{OS}/{}", executable_name(&name, OS));
        fs::metadata(above.join(&name).join(program)).unwrap().len()
    };
    library_beside("tests-left-out");
    let head = "//- package\nname = \"corpus.CASE\"\nunsafe = true\n\
                allow_unsafe = [\"hype.std\"]\n\
                dependencies = (std: (path: \"../library/std\"))\n//- main\nuse core.panic.assert\nfn main() { assert(1_i32 == 1) }\n";
    let test = "test \"a test\" { assert(\"one\" == \"two\") }\n";
    let without = build("none.hype", &head.replace("CASE", "none"));
    let with = build("some.hype", &(head.replace("CASE", "some") + test));
    assert_eq!(without, with);
}
