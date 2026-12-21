//! `hype` as a user runs it: the executable, a package on disk, what it prints and the status
//! it ends with.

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
Usage: hype <command> [package]

Commands:
  check        Report every error in a package
  interpret    Run a package's program in the compiler
  help         Print this text

A package is a folder with a `package.hype` and a `src`: the current folder where none is named.
";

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

/// Each case of `tests/run` is a package, split as the checker's cases are, whose program is
/// run: what it prints, what the compiler says of how it ended, and the status.
#[test]
fn run() {
    let cases = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/run");
    let corpus = Corpus {
        folder: &cases,
        case_extension: "hype",
        expectation_extensions: &["out"],
    };
    corpus.check(Mode::from_env(), |case, text| {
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
        // Run from the folder above, so a place prints as `case/src/main.hype`.
        let package = folder(&format!("run/{name}"), &files);
        let run = hype(package.parent().unwrap(), &["interpret", name]);

        let mut text = run.stdout;
        if !run.stderr.is_empty() {
            text.push_str("--- stderr\n");
            text.push_str(&run.stderr);
        }
        let status = run.status.expect("the compiler ends by itself");
        writeln!(text, "--- status {status}").unwrap();
        Outcome {
            extension: "out",
            text,
        }
    });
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
