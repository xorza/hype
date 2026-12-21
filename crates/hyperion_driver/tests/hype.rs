//! `hype` as a user runs it: the executable, a package on disk, what it prints and the status
//! it ends with.

use std::env::consts::{ARCH, OS};
use std::fmt::Write as _;
use std::fs;
use std::path::{MAIN_SEPARATOR_STR, Path, PathBuf};
use std::process::Command;

use hyperion_corpus::{Corpus, Fixture, Mode, Outcome};

/// What one run of `hype` gave. Paths in `stderr` are written with `/` on every system.
#[derive(Debug, PartialEq, Eq)]
struct Run {
    status: Option<i32>,
    stdout: String,
    stderr: String,
}

fn hype(folder: &Path, args: &[&str]) -> Run {
    let output = Command::new(env!("CARGO_BIN_EXE_hype"))
        .args(args)
        .current_dir(folder)
        .output()
        .unwrap();
    Run {
        status: output.status.code(),
        stdout: String::from_utf8(output.stdout).unwrap(),
        stderr: String::from_utf8(output.stderr)
            .unwrap()
            .replace(MAIN_SEPARATOR_STR, "/"),
    }
}

fn packages() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/packages")
}

/// A fresh folder under the target directory with the files given, each by its path in it.
fn folder(name: &str, files: &[(&str, &[u8])]) -> PathBuf {
    let folder = Path::new(env!("CARGO_TARGET_TMPDIR")).join(name);
    if folder.exists() {
        fs::remove_dir_all(&folder).unwrap();
    }
    fs::create_dir_all(&folder).unwrap();
    for (file, bytes) in files {
        let path = folder.join(file);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, bytes).unwrap();
    }
    folder
}

const USAGE: &str = "\
Usage: hype <command> [package] [options]

Commands:
  check        Report every error in a package
  interpret    Run a package's program in the compiler
  build        Compile a package's program to an executable
  run          Build a package's program for this machine and run it
  help         Print this text

Options of build:
  --target <arch>-<os>    What the executable runs on, as aarch64-linux: this machine where
                          none is named
  --output <path>         Where the executable is written: build/<target>/<package> in the
                          package where none is named

A package is a folder with a `package.hype` and a `src`: the current folder where none is named.
";

/// The one target an executable is written for.
const TARGET: &str = "aarch64-linux";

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
}

#[test]
fn every_error_of_a_package_prints_in_one_order() {
    // The manifest, then each folder's files by name, then its folders: `src/b.hype` is
    // read, has no error, and stands before `src/a/deep.hype`.
    let expected = "\
errors/package.hype:1:10: error: expected `true` or `false`
unsafe = maybe
         ^^^^^
errors/package.hype:2:1: error: a manifest has no key of this name
name = \"game\"
^^^^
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
";
    assert_eq!(
        hype(&packages(), &["check", "mistyped"]),
        Run {
            status: Some(1),
            stdout: String::new(),
            stderr: String::from(expected),
        }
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
        (
            &["run", "clean", "--target", TARGET],
            "no option `--target`",
        ),
        (&["build", "clean", "--target"], "`--target` names nothing"),
        (&["build", "--target", "linux"], "no target `linux`"),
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

/// A corpus of programs: each case a package, split as the checker's cases are, with what a
/// run of it gives in the `.out` beside it.
const fn programs(folder: &Path) -> Corpus<'_> {
    Corpus {
        folder,
        case_extension: "hype",
        expectation_extensions: &["out"],
    }
}

/// Writes a case's package in a fresh folder of its name under `group`, and returns that
/// name and the folder above it: a run from there prints a place as `case/src/main.hype`.
fn package(group: &str, case: &str, text: &str) -> (String, PathBuf) {
    let name = case.strip_suffix(".hype").unwrap();
    let fixture = Fixture::parse(text, "main");
    let mut files = vec![(String::from("package.hype"), "")];
    for &(module, text) in fixture.files() {
        if module == "package" {
            files[0].1 = text;
        } else {
            files.push((format!("src/{}.hype", module.replace('.', "/")), text));
        }
    }
    let files: Vec<(&str, &[u8])> = files
        .iter()
        .map(|(path, text)| (path.as_str(), text.as_bytes()))
        .collect();
    let package = folder(&format!("{group}/{name}"), &files);
    (String::from(name), PathBuf::from(package.parent().unwrap()))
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

/// Holds each case of a folder of `tests` to what `hype` gives for it, run with `args`
/// before the package's name.
fn check_programs(group: &str, args: &[&str]) {
    let cases = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests")
        .join(group);
    programs(&cases).check(Mode::from_env(), |case, text| {
        // A folder a command, as two tests may run a case at one time.
        let (name, above) = package(&format!("{group}_{}", args[0]), case, text);
        let args: Vec<&str> = args.iter().copied().chain([name.as_str()]).collect();
        Outcome {
            extension: "out",
            text: transcript(hype(&above, &args)),
        }
    });
}

/// The programs both the interpreter and an executable run, to one result: here in the
/// interpreter.
#[test]
fn run() {
    check_programs("run", &["interpret"]);
}

/// The programs that meet a bound or a function that the interpreter alone has.
#[test]
fn interpret() {
    check_programs("interpret", &["interpret"]);
}

/// The programs with nothing wrong that are no executable.
#[test]
fn build() {
    check_programs("build", &["build", "--target", TARGET]);
}

/// The programs of `tests/run` as executables: each is built on every machine, and run
/// where the machine is the target, to the `.out` the interpreter gives.
#[test]
fn run_native() {
    // The one place a test asks what machine it is on: an executable runs on one alone.
    let is_target = format!("{ARCH}-{OS}") == TARGET;
    let cases = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/run");
    let mut wrong = String::new();
    for case in programs(&cases).cases() {
        let text = fs::read_to_string(&case).unwrap();
        let expected = fs::read_to_string(case.with_extension("out")).unwrap();
        let file_name = case.file_name().unwrap().to_str().unwrap();
        let (name, above) = package("run_native", file_name, &text);

        let built = hype(&above, &["build", "--target", TARGET, &name]);
        let path = above.join(&name).join("build").join(TARGET).join(&name);
        let given = if built.status == Some(0) {
            assert_eq!(transcript(built), "--- status 0\n", "{name}");
            executable(&path);
            if !is_target {
                continue;
            }
            transcript(hype(&above, &["run", &name]))
        } else {
            // What is wrong with a program is the same for every way to run it.
            transcript(built)
        };
        if given != expected {
            writeln!(wrong, "{name}:\n{given}expected:\n{expected}").unwrap();
        }
    }
    assert!(wrong.is_empty(), "{wrong}");
}

/// The path of an executable, and its bytes: the file of a format the target's system runs.
fn executable(path: &Path) -> Vec<u8> {
    let file = fs::read(path).unwrap_or_else(|error| panic!("{}: {error}", path.display()));
    assert!(file.starts_with(b"\x7fELF"));
    file
}

#[test]
fn an_executable_is_written_where_it_is_asked_for() {
    let files: [(&str, &[u8]); 2] = [
        ("package.hype", b"unsafe = true"),
        (
            "src/main.hype",
            b"extern fn debug_i64(x: i64)\nfn main() {\n    unsafe { debug_i64(7) }\n}",
        ),
    ];
    let above = folder("build_outputs", &[]);
    let package = folder("build_outputs/pong", &files);
    let silent = Run {
        status: Some(0),
        stdout: String::new(),
        stderr: String::new(),
    };

    // In the package's `build`, under the target and the package's name, whether the
    // package is named from above or is the current folder.
    let built = package.join("build").join(TARGET).join("pong");
    assert_eq!(hype(&above, &["build", "pong", "--target", TARGET]), silent);
    let first = executable(&built);
    fs::remove_dir_all(package.join("build")).unwrap();
    assert_eq!(hype(&package, &["build", "--target", TARGET]), silent);
    // Two builds of one program are the same bytes, and the second replaces the first.
    assert_eq!(executable(&built), first);
    assert_eq!(hype(&package, &["build", ".", "--target", TARGET]), silent);
    assert_eq!(executable(&built), first);

    // Or at the path named, in folders made for it.
    let args = [
        "build",
        "pong",
        "--output",
        "out/bin/game",
        "--target",
        TARGET,
    ];
    assert_eq!(hype(&above, &args), silent);
    assert_eq!(executable(&above.join("out/bin/game")), first);

    // A target with no backend yet is one, and says so; so is a path that is a folder.
    let run = hype(&above, &["build", "pong", "--target", "x86_64-windows"]);
    assert_eq!(
        run.stderr,
        "error: no code is generated for `x86_64-windows` yet\n"
    );
    assert_eq!(run.status, Some(1));
    let run = hype(
        &above,
        &["build", "pong", "--target", TARGET, "--output", "pong"],
    );
    assert!(run.stderr.starts_with("pong: error: "), "{run:?}");
    assert_eq!(run.status, Some(1));
}

#[test]
fn a_program_runs_from_inside_its_package() {
    let package = folder(
        "interpret_inside",
        &[
            ("package.hype", b"unsafe = true"),
            (
                "src/main.hype",
                b"extern fn debug_i64(x: i64)\nfn main() {\n    unsafe { debug_i64(7 / (7 - 7)) }\n}",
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
                stderr: String::from("src/main.hype:3:24: panic: division by zero\n"),
            }
        );
    }
    let empty = folder(
        "interpret_no_main",
        &[("package.hype", b""), ("src/a.hype", b"")],
    );
    assert_eq!(
        hype(&empty, &["interpret"]),
        Run {
            status: Some(1),
            stdout: String::new(),
            stderr: String::from("src/main.hype: error: no `fn main`\n"),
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
    let no_manifest = folder("no_manifest", &[("src/main.hype", b"")]);
    assert_not_loaded(&no_manifest, "package.hype: error: ");

    let no_src = folder("no_src", &[("package.hype", b"")]);
    assert_not_loaded(&no_src, "src: error: ");

    // 0xff is in no UTF-8 text.
    let not_text = folder(
        "not_text",
        &[
            ("package.hype", b""),
            ("src/a/main.hype", b"fn main() { }\xff"),
        ],
    );
    assert_not_loaded(&not_text, "src/a/main.hype: error: the text is not UTF-8\n");
    let not_text = folder("not_text_manifest", &[("package.hype", b"\xff")]);
    assert_not_loaded(&not_text, "package.hype: error: the text is not UTF-8\n");
}

#[test]
fn folders_nest_to_a_bound() {
    // 32 folders under `src` are read, the file in the last one too.
    let nested = |depth: usize| format!("src/{}", vec!["d"; depth].join("/"));
    let wrong = b"fn f( { }";
    let at_bound = folder(
        "depth_32",
        &[
            ("package.hype", b""),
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
    let past_bound = folder(
        "depth_33",
        &[
            ("package.hype", b""),
            (&format!("{}/deep.hype", nested(33)), wrong),
        ],
    );
    assert_not_loaded(
        &past_bound,
        &format!("{}: error: folders are nested too deep\n", nested(33)),
    );
}
