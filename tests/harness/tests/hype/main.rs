//! The compilers as they are run: the executable, a package on disk, what it prints and the status
//! it ends with. What is here is of the bootstrap.

use std::collections::HashMap;
use std::ffi::OsStr;
use std::fmt::Write as _;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::{LazyLock, Mutex};

use harness::{
    Executable, Mode, Outcome, Scratch, Suite, hype_files, repository, side_by_side, tests_folder,
};

mod bootstrap;
mod compiler;
mod debug_info;
mod debugger;
mod examples;
mod formatter;
mod host;
mod libraries;
mod lsp;
mod messages;
mod processor;
mod program;
mod random;
mod random_calls;
mod random_program;
mod refactorings;
mod releases;
mod run;
mod run_and_test;
mod secrets;
mod self_hosted;
mod texts;

use bootstrap::{BOOTSTRAP, bootstrap};
use host::{HOST, TARGETS, executable, executable_name, mark};
use program::Program;
use run::{End, Run, ended, ended_into, fed, gave, printed, transcript};
use texts::{OF_BOTH, Text, facts, trees, without_halves};

/// A test function is handed nothing, so what they share is a static.
static SCRATCH: LazyLock<Scratch> =
    LazyLock::new(|| Scratch::lock(Path::new(env!("CARGO_TARGET_TMPDIR"))));

fn packages() -> PathBuf {
    tests_folder().join("packages")
}

const USAGE: &str = "\
Usage: bootstrap-c <command> [package] [options] [-- arguments]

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

#[test]
fn a_package_with_nothing_wrong_prints_nothing() {
    let silent = printed("");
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
        gave(1, "", expected)
    );
    // From inside the package a file is named from there, by `.` or by nothing.
    let inside = expected.replace("errors/", "");
    for args in [&["check"][..], &["check", "."]] {
        let run = bootstrap(&packages().join("errors"), args);
        assert_eq!(run.stderr, inside);
        assert_eq!(run.end, End::Status(1));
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
            gave(1, "", expected),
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
            gave(
                0,
                "",
                "game/src/main.hype:1:13: warning: `old` is deprecated: use `new`\n\
                     fn main() { old() }\n            ^^^\n"
            ),
            "{args:?}"
        );
    }
    // It is told before the program says anything of its own.
    let main = "fn main() { old() }\n@deprecated(\"use `new`\") fn old() { 1_u8 - 2 }\n";
    let main = main.replace(
        "1_u8 - 2",
        "below(1).drop() }\nfn below(n: u8) -> u8 { n - 2",
    );
    fs::write(above.join("game/src/main.hype"), main).unwrap();
    assert_eq!(
        bootstrap(&above, &["interpret", "game"]),
        gave(
            101,
            "",
            "game/src/main.hype:1:13: warning: `old` is deprecated: use `new`\n\
                 fn main() { old() }\n            ^^^\n\
                 src/main.hype:3:25: panic: integer overflow\n"
        )
    );
}

/// What stands in a file with a `bench` is no part of the program for the bootstrap, which names the file.
#[test]
fn a_file_that_is_left_out_is_named() {
    let gone: &[u8] = b"pub struct Thing { }\nbench \"none\" { }\n";
    let package = SCRATCH.folder(
        "left_out",
        &[
            ("package.hype", b"name = \"mona.game\""),
            ("src/gone.hype", gone),
            (
                "src/main.hype",
                b"use gone.Thing\nuse gone\nfn main() { }\n",
            ),
        ],
    );
    let error = "error: `src/gone.hype` holds what the bootstrap leaves out";
    assert_eq!(
        bootstrap(&package, &["check"]),
        gave(
            1,
            "",
            &format!(
                "src/main.hype:1:5: {error}\nuse gone.Thing\n    ^^^^^^^^^^\n\
                 src/main.hype:2:5: {error}\nuse gone\n    ^^^^\n"
            )
        )
    );
    fs::write(
        package.join("src/main.hype"),
        "fn main() { }\nbench \"none\" { }\n",
    )
    .unwrap();
    assert_eq!(
        bootstrap(&package, &["interpret"]),
        gave(
            1,
            "",
            "src/main.hype: error: holds what the bootstrap leaves out\n"
        )
    );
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
                end: End::Status(2),
                stdout: String::new(),
                stderr: format!("error: {error}\n\n{USAGE}"),
            },
            "{args:?}"
        );
    }
    for help in ["help", "--help", "-h"] {
        assert_eq!(bootstrap(&packages(), &[help]), gave(0, USAGE, ""));
    }
}

/// Copies the repository's `library` beside the cases of `group`, which name a package of it
/// by the path `../library/<package>`.
fn library_beside(group: &str) {
    let library = SCRATCH.folder(&format!("{group}/library"), &[]);
    copy_tree(&repository().join("library"), &library, 0);
}

/// Removes from the folder `package`, and what is in it, the files that the bootstrap leaves out of a
/// package, each with the modules in its folder, and what it reads as blank: what is left is the same to
/// both compilers.
fn leave_out(package: &Path) {
    let mut paths = Vec::new();
    let mut folders = vec![package.to_path_buf()];
    while let Some(folder) = folders.pop() {
        for entry in fs::read_dir(folder).unwrap() {
            let path = entry.unwrap().path();
            if path.is_dir() {
                folders.push(path);
            } else if path.extension().is_some_and(|it| it == "hype") {
                paths.push(path);
            }
        }
    }
    let read = |path: &PathBuf| fs::read_to_string(path).unwrap();
    let written: Vec<String> = paths.iter().map(read).collect();
    let texts: Vec<Text<'_>> = written.iter().map(|text| Text::module(text)).collect();
    let known = without_halves(&texts);
    for ((path, written), known) in paths.iter().zip(&written).zip(&known) {
        if known != written {
            fs::write(path, known).unwrap();
        }
    }
    let texts: Vec<Text<'_>> = known.iter().map(|text| Text::module(text)).collect();
    for (path, facts) in paths.iter().zip(facts(&texts)) {
        // The folder of a file that is left out goes with it, and what was in it is gone.
        if facts.is_left_out && path.exists() {
            let below = path.with_extension("");
            if below.exists() {
                fs::remove_dir_all(below).unwrap();
            }
            fs::remove_file(path).unwrap();
        }
    }
}

/// Copies the package `name` of `tests/packages`, and the library, to where each lies in the repository, of
/// which `group` stands for the root. Returns the package's folder.
fn package_beside(group: &str, name: &str) -> PathBuf {
    let package = SCRATCH.folder(&format!("{group}/tests/packages/{name}"), &[]);
    copy_tree(&packages().join(name), &package, 0);
    library_beside(group);
    package
}

/// The package that starts itself, as [`package_beside`] has it.
fn children_beside(group: &str) -> PathBuf {
    let package = package_beside(group, "children");
    fs::create_dir_all(package.join("inside")).unwrap();
    package
}

/// Copies the repository's workspace to `group`: its file and its packages, each where the
/// repository has it. Returns the folder that holds them.
fn repository_beside(group: &str) -> PathBuf {
    let root = SCRATCH.folder(group, &[]);
    for path in hype_files() {
        // The suites are no packages of it.
        let is_package = [
            "tests/crypto/",
            "tests/gpu/",
            "tests/http/",
            "tests/platform/",
            "tests/window/",
            "tests/tls/",
        ]
        .iter()
        .any(|folder| path.starts_with(folder));
        if !path.starts_with("tests/") || is_package {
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

/// The source files and the manifests alone. `HYPE_BLESS=1` writes from here what each compiler is held to.
#[test]
fn syntax() {
    for suite in [Suite::Syntax, Suite::Manifest] {
        suite.corpus().check(Mode::from_env(), |case, text| {
            let text = Text {
                path: case,
                text,
                is_manifest: suite == Suite::Manifest,
            };
            let parses = facts(&[text])[0].parses;
            vec![Outcome {
                extension: if parses { "ast" } else { "err" },
                text: trees(&[text]).remove(0),
            }]
        });
    }
}

/// The errors and the bodies of the packages that both compilers check.
#[test]
fn check() {
    for (suite, form) in [(Suite::Check, "hir"), (Suite::Mir, "mir")] {
        let group = format!("{}_{form}", suite.name());
        let corpus = suite.corpus().of(OF_BOTH);
        corpus.check(Mode::from_env(), |case, text| {
            Program::of_case(&group, case, text).checked(&BOOTSTRAP, form)
        });
    }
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
            let Program { above, name } = Program::of_case(&folder, case, text);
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
    check_programs(Suite::Run, &["interpret", "--target", *HOST]);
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
    library_beside("target");
    let wrong = Mutex::new(String::new());
    let corpus = Suite::Target.corpus().of(OF_BOTH);
    corpus.check(Mode::from_env(), |case, text| {
        let program = Program::of_case("target", case, text);
        let Program { above, name } = &program;
        let mut out = String::new();
        for (target, _) in TARGETS {
            let built = bootstrap(above, &["build", "--target", target, name]);
            let is_built = built.end == End::Status(0);
            writeln!(out, "=== {target}: build").unwrap();
            out.push_str(&transcript(built));
            if !is_built {
                continue;
            }
            let interpreted = transcript(ended(&mut program.interpreted(target), above));
            let is_refused = interpreted.contains("error: the interpreter ");
            if target == *HOST && !is_refused {
                let native = transcript(ended(&mut program.native(), above));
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
    library_beside("run_native");
    let wrong = side_by_side(&Suite::Run.corpus().of(OF_BOTH).cases(), |_, case| {
        let text = fs::read_to_string(case).unwrap();
        let expected = fs::read_to_string(case.with_extension("out")).unwrap();
        let file_name = case.file_name().unwrap().to_str().unwrap();
        let program = Program::of_case("run_native", file_name, &text);
        program.build();
        executable(&program.executable(*HOST), mark(*HOST));
        let given = transcript(ended(&mut program.native(), &program.above));
        if given == expected {
            return String::new();
        }
        format!("{}:\n{given}expected:\n{expected}\n", program.name)
    });
    let wrong = wrong.concat();
    assert!(wrong.is_empty(), "{wrong}");
}

/// Each address the data of an executable holds is listed for the loader, and is of what the
/// program refers to: for every target, as the machine that runs this is one alone.
#[test]
fn an_executable_lists_each_address_its_data_holds() {
    lists_addresses("tables", bootstrap, |target| Vec::from(mark(target)));
}

fn lists_addresses(group: &str, compiler: fn(&Path, &[&str]) -> Run, mark: fn(&str) -> Vec<u8>) {
    const PROGRAM: &str = "\
comptime LINE = [\"many\", \"last\", \"many\", \"many\"]
comptime LINES = [LINE, LINE, LINE, LINE, LINE, LINE, LINE, LINE]
comptime PAGES = [LINES, LINES, LINES, LINES, LINES, LINES, LINES, LINES, LINES]
comptime TABLE = Table(first: &PAGES, copies: [PAGES, PAGES, PAGES, PAGES])
comptime Pages = Array[Array[Array[&Str, 4], 8], 9]

struct Table { first: &Pages, copies: Array[Pages, 4] }

fn text(table: &Table, nth: usize) -> &Str { table.copies[nth][0][0][0] }

fn main() -> u8 { u8.wrapping_from(text(&TABLE, 1).len()) }
";
    library_beside(group);
    let program = Program::new(group, "tables", PROGRAM);
    for (target, _) in TARGETS {
        let args = ["build", "--target", target, &program.name];
        assert_eq!(compiler(&program.above, &args), printed(""), "{target}");
        let file = executable(&program.executable(target), &mark(target));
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
            match read.at(held).get(..4) {
                Some(b"many") => texts[0] += 1,
                Some(b"last") => texts[1] += 1,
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

#[test]
fn an_executable_is_written_where_it_is_asked_for() {
    let files: [(&str, &[u8]); 2] = [
        ("package.hype", b"name = \"mona.game\"\nunsafe = true"),
        ("src/main.hype", b"fn main() { }"),
    ];
    let silent = printed("");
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

        #[cfg(unix)]
        modes_and_pipes(&above, target);

        // A path that is a folder is no place for a file.
        let run = bootstrap(
            &above,
            &["build", "pong", "--target", target, "--output", "pong"],
        );
        assert!(run.stderr.starts_with("pong: error: "), "{run:?}");
        assert_eq!(run.end, End::Status(1));
    }

    // A target with no backend yet is one, and says so.
    let above = SCRATCH.folder("build_outputs", &[]);
    SCRATCH.folder("build_outputs/pong", &files);
    let run = bootstrap(&above, &["build", "pong", "--target", "aarch64-windows"]);
    assert_eq!(
        run.stderr,
        "error: no code is generated for `aarch64-windows` yet\n"
    );
    assert_eq!(run.end, End::Status(1));
}

/// The mask says who may run what is built, and what is no file stays what it is.
#[cfg(unix)]
fn modes_and_pipes(above: &Path, target: &str) {
    use std::os::unix::fs::{FileTypeExt, PermissionsExt};
    for (mask, expected) in [("077", 0o700), ("022", 0o755)] {
        let script =
            format!("umask {mask} && exec \"$0\" build pong --target {target} --output mode");
        let mut command = Command::new("sh");
        command.args(["-c", &script]).arg(BOOTSTRAP.as_path());
        assert_eq!(ended(&mut command, above), printed(""), "{mask}");
        let mode = fs::metadata(above.join("mode"))
            .unwrap()
            .permissions()
            .mode();
        assert_eq!(mode & 0o777, expected, "{mask}");
    }
    let pipe = above.join("pipe");
    let made = Command::new("mkfifo").arg(&pipe).status().unwrap();
    assert!(made.success());
    let args = ["build", "pong", "--target", target, "--output", "pipe"];
    let error = gave(1, "", "pipe: error: is no file\n");
    assert_eq!(bootstrap(above, &args), error);
    assert!(fs::symlink_metadata(&pipe).unwrap().file_type().is_fifo());
}

/// A program that prints each argument after its name, twice, then the variable `HYPE_A`.
const ENV_PROGRAM: &str = r#"
use std.env.Env
use std.out.Out

fn print(text: &Str) uses Out {
    Out.write(text.as_bytes()) catch _ { }
    Out.write("\n".as_bytes()) catch _ { }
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
    library_beside(group);
    let program = Program::new(group, "env", program);
    for (target, mut run) in program.everywhere() {
        // The interpreter alone has arguments of its own before the program's.
        if run.get_program() != program.native().get_program() && !args.is_empty() {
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
        end: End::Status(3),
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
    library_beside("var");
    let program = Program::new("var", "var", PROGRAM);
    for (target, mut command) in program.everywhere() {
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
    assert_eq!(run.end, End::Status(1));
}

#[test]
fn a_child_is_waited_for() {
    const PROGRAM: &str = r#"use core.io_error.IoError
use std.process.{Child, Command, Processes, Streams}

fn main() -> Result[(), IoError] uses Processes {
    let child = Child.start(&Command(program: "a", args: &[], vars: &[], folder: None, streams: Streams.Read(&[])))?
}
"#;
    const ERROR: &str = "\
forgotten/src/main.hype:6:1: error: `child` is must-close, and is neither closed nor passed on here
}
^
";
    library_beside("forgotten");
    let Program { above, name } = Program::new("forgotten", "forgotten", PROGRAM);
    assert_eq!(bootstrap(&above, &["check", &name]), gave(1, "", ERROR));
}

/// In the interpreter for each target and as an executable where this machine is one.
#[test]
fn a_program_reads_its_input() {
    const PROGRAM: &str = r#"use core.alloc.Heap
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
    library_beside("input");
    let program = Program::new("input", "input", PROGRAM);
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
    for (_, mut command) in program.everywhere() {
        for (input, expected) in &cases {
            let given = fed(&mut command, &program.above, input);
            assert_eq!(given, *expected, "{command:?}, {} bytes", input.len());
        }
    }
}

/// The next file opened would have the number of the stream.
#[cfg(unix)]
#[test]
fn a_stream_that_is_closed_is_no_other_file() {
    library_beside("closed");
    let program = Program::new(
        "closed",
        "closed",
        "use core.io_error.IoError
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
    Out.write_error(\"error\\n\".as_bytes())?
    mut room = [0_u8, 0, 0, 0]
    let read = if In.read(&mut room)? == 0 { \"none\" } else { \"some\" }
    first.write(read.as_bytes())
}
",
    );
    program.build();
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
        let mut command = Command::new("sh");
        command.args(["-c", &format!("exec \"$0\" interpret closed {closed}")]);
        command.arg(BOOTSTRAP.as_path());
        fs::remove_file(above.join("first")).unwrap();
        assert_eq!(ended(&mut command, above), expected, "{closed}");
        assert_eq!(fs::read_to_string(above.join("first")).unwrap(), "1none");
    }
}

/// The system's own way, on Linux and macOS, is to end the program by a signal.
#[test]
fn a_print_that_cannot_be_written_panics() {
    library_beside("unwritten");
    let program = Program::new(
        "unwritten",
        "unwritten",
        "use core.io_error.IoError
use std.out.Out

fn main() uses Out {
    if Out.write(\"1\".as_bytes()) == Err(IoError.BrokenPipe) {
        Out.write_error(\"nobody reads\\n\".as_bytes()).drop()
    }
    Out.print(1_i64)
}
",
    );
    program.build();
    for mut command in [program.interpreted(*HOST), program.native()] {
        let (reader, writer) = std::io::pipe().unwrap();
        drop(reader);
        let error = "\
nobody reads
hype.std/src/out.hype:26:27: panic: nothing more is printed: the pipe is closed
";
        let run = ended_into(&mut command, &program.above, writer.into());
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
    let given = gave(1, "", "error: argument 2 is not UTF-8\n");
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
            gave(101, "", "src/main.hype:3:10: panic: division by zero\n")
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
            gave(1, "", "src/main.hype: error: no `fn main`\n"),
            "{main:?}"
        );
    }
}

/// A system may give a name that is no UTF-8: each byte that is none is told as U+FFFD, also one that says
/// that more follow it than there are.
#[cfg(unix)]
#[test]
fn a_name_that_is_no_text_is_told() {
    use std::ffi::OsStr;
    use std::os::unix::ffi::OsStrExt as _;

    let folder = SCRATCH.folder("name_no_text", &[]);
    let names: [(&[u8], &str); 4] = [
        (b"x\xf0", "x\u{fffd}"),
        (b"x\xe2\x82", "x\u{fffd}\u{fffd}"),
        (b"x\x80\x1by", "x\u{fffd}\\u{001B}y"),
        ("é\u{10ffff}".as_bytes(), "é\u{10ffff}"),
    ];
    for (name, told) in names {
        let mut command = Command::new(&*BOOTSTRAP);
        let run = ended(command.arg("check").arg(OsStr::from_bytes(name)), &folder);
        let missing = format!("{told}: error: no such file or folder\n");
        assert_eq!(run, gave(1, "", &missing));
    }
}

/// The packages of `examples` that need no network run as their comments say. In the interpreter
/// alone, which writes nothing into the folder: `tests/run` holds an executable to the same.
#[test]
fn the_examples_run() {
    let examples = repository().join("examples");
    assert_eq!(
        bootstrap(&examples, &["interpret", "tour"]),
        Run {
            end: End::Status(0),
            // 6, 3, 10, 5, 16, 8, 4, 2, 1. The room is 4 + 2 by 3 + 2, and 5 * 5 <= 30 < 6 * 6. The shapes
            // are a circle of 3.14, the room and a square of 25.
            stdout: String::from(
                "fib 0 is 0\nfib 1 is 1\nfib 2 is 1\nfib 3 is 2\nfib 4 is 3\nfib 5 is 5\nfib 6 is 8\n\
                 fib 7 is 13\nfib 8 is 21\nfib 9 is 34\nfib 10 is 55\n8 steps from 6 to 1\n\
                 the room is 6 by 5, and a square of 5 fits its area\n\
                 5by5 is no rectangle: NotANumber(4)\n3 shapes of 58.14 in all\n",
            ),
            stderr: String::new(),
        }
    );
    assert_eq!(
        bootstrap(&examples, &["interpret", "overflow"]),
        Run {
            end: End::Status(101),
            // 27 * 3 + 1 is 82, its half 41, 41 * 3 + 1 is 124, and 47 * 3 is 141.
            stdout: String::from("27\n82\n41\n124\n62\n31\n94\n47\n"),
            stderr: String::from("src/main.hype:17:17: panic: integer overflow\n"),
        }
    );
}

/// The run of `check` on a folder that cannot be loaded: its status is 1, it prints one
/// line, and the line starts with this.
fn assert_not_loaded(folder: &Path, line_start: &str) {
    let run = bootstrap(folder, &["check"]);
    assert_eq!(run.end, End::Status(1), "{run:?}");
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
    assert_eq!(no_folder.end, End::Status(1));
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

/// What each compiler tells of a link among the modules of a package: `check` is one of them, in a folder.
#[cfg(unix)]
fn links_among_modules_are_told(group: &str, check: fn(&Path) -> Run) {
    use std::os::unix::fs::symlink;
    let file = |name: &'static str| (name, &b"fn f() { }\n"[..]);
    let root = SCRATCH.folder(
        group,
        &[
            ("app/package.hype", b"name = \"mona.app\"\n"),
            file("app/src/a.hype"),
            file("app/src/sub/b.hype"),
            file("app/made/c.hype"),
            file("shared/x.hype"),
            ("other/package.hype", b"name = \"mona.other\"\n"),
        ],
    );
    let refused = |path: &str| {
        let why = "this is a link, and a module has one path: what two packages share is a \
                   package of its own";
        gave(1, "", &format!("{path}: error: {why}\n"))
    };
    let app = root.join("app");
    // Out of the package, to a module of it, to another file of it, and to a folder above.
    for (to, link) in [
        ("../../shared/x.hype", "src/x.hype"),
        ("a.hype", "src/z.hype"),
        ("../made/c.hype", "src/c.hype"),
        ("../../shared", "src/shared"),
        ("..", "src/sub/up"),
    ] {
        symlink(to, app.join(link)).unwrap();
        assert_eq!(check(&app), refused(link), "{link}");
        fs::remove_file(app.join(link)).unwrap();
    }
    symlink("../shared", root.join("other/src")).unwrap();
    assert_eq!(check(&root.join("other")), refused("src"));
    // One that is no module, and the way to the package itself.
    symlink("a.hype", app.join("src/note.txt")).unwrap();
    symlink("app", root.join("way")).unwrap();
    assert_eq!(check(&root.join("way")), printed(""));
}

#[cfg(unix)]
#[test]
fn a_link_is_no_module() {
    links_among_modules_are_told("module_links", |folder| bootstrap(folder, &["check"]));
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
    assert_eq!(run.end, End::Status(1));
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
        gave(
            1,
            "",
            "../text/src/words.hype:1:17: error: this value is not used: \
                 `.drop()` discards it
export fn f() { 1_i32 }
                ^^^^^
"
        )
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
        gave(
            1,
            "",
            "package.hype: error: the package depends on itself: . -> ../b -> .\n"
        )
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

/// Writes a workspace at `group` of `std` and one program, `game`.
fn std_and_a_program(group: &str) -> PathBuf {
    let root = SCRATCH.folder(
        group,
        &[
            (
                "workspace.hype",
                b"members = [\"library/std\", \"game\"]\nallow_unsafe = [\"hype.std\"]\n",
            ),
            ("game/package.hype", b"name = \"mona.game\""),
            ("game/src/main.hype", b"fn main() { }"),
        ],
    );
    library_beside(group);
    root
}

/// A member is a program by its `src/main.hype`, and a package of the library has none.
#[test]
fn a_library_among_the_members_is_no_program() {
    let root = std_and_a_program("std_and_a_program");
    assert_eq!(bootstrap(&root, &["build"]), gave(0, "", ""));
    let built = root.join("build").join(*HOST);
    let names: Vec<_> = fs::read_dir(built)
        .unwrap()
        .map(|entry| entry.unwrap().file_name())
        .collect();
    assert_eq!(names, [executable_name("game", *HOST).as_str()]);
}

#[test]
fn a_command_in_a_workspace_takes_its_members() {
    let root = workspace("members");
    let above = root.parent().unwrap();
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
    let folder = root.join("build").join(*HOST);
    let program = |package: &str| {
        let program = folder.join(executable_name(package, *HOST));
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
    fs::metadata(root.join("alone/build").join(*HOST)).unwrap();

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
        assert_eq!(run.end, End::Status(1), "{args:?}");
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
    library_beside("tests-left-out");
    let len = |name: &str, tests: &str| {
        let main = "use core.panic.assert\nfn main() { assert(1_i32 == 1) }\n";
        let program = Program::new("tests-left-out", name, &format!("{main}{tests}"));
        program.build();
        fs::metadata(program.executable(*HOST)).unwrap().len()
    };
    let test = "test \"a test\" { assert(\"one\" == \"two\") }\n";
    assert_eq!(len("none", ""), len("some", test));
}
