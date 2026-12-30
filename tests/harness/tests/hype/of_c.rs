//! What the compiler in C alone is held to: the tests that are written in C, what its folders include, and what a build of it says.

use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::Path;
use std::process::Command;

use harness::{repository, side_by_side};

use crate::SCRATCH;
use crate::asked::Compiler;
use crate::bootstrap::UNDER_TEST;
use crate::host::{HOST, TARGETS, executable_name};
use crate::run::{End, ended, gave, printed};

/// Each looks at what no command line reaches.
#[test]
fn the_tests_in_c_pass() {
    let folder = SCRATCH.folder("of_c", &[]);
    let tests = ["encoding_test", "float_test", "intern_test", "path_test"];
    side_by_side(&tests, |_, name| {
        let run = ended(&mut Command::new(UNDER_TEST.tool(name)), &folder);
        assert_eq!(
            run.end,
            End::Status(0),
            "{name}: {}{}",
            run.stdout,
            run.stderr
        );
    });
}

/// The arena tells a sanitizer what is no value's, where the build under test has one.
#[test]
fn a_sanitizer_knows_what_the_arena_gave() {
    let tool = UNDER_TEST.tool("arena_test");
    if !tool.exists() {
        return;
    }
    let run = |way: &str| ended(Command::new(&tool).arg(way), &SCRATCH.folder("arena", &[]));
    assert_eq!(run("in_bounds"), printed(""));
    let after_rewind = run("after_rewind");
    let address = "AddressSanitizer: use-after-poison";
    let memory = "MemorySanitizer: use-of-uninitialized-value";
    let (report, other) = if after_rewind.stderr.contains(address) {
        (address, "past_end")
    } else {
        (memory, "unwritten")
    };
    for run in [after_rewind, run(other)] {
        assert!(run.stderr.contains(report), "{}", run.stderr);
        assert_ne!(run.end, End::Status(0));
    }
}

/// A file of `core` whose name could stand for another in the text that is made of it.
#[test]
fn a_file_of_core_has_a_plain_name() {
    let folder = SCRATCH.folder("embed", &[]);
    let mut embed = Command::new(UNDER_TEST.tool("embed"));
    let mut run = ended(embed.args(["core.inc", "src/No.hype"]), &folder);
    // The C library of Windows ends a line so, which `embed` leaves as it is.
    run.stderr = run.stderr.replace("\r\n", "\n");
    let says = "src/No.hype: a name is of small letters, digits, `_`, `.` and `/`\n";
    assert_eq!(run, gave(1, "", says));
}

/// Whole and for every target, tests and all, on which rests that the cases are asked with `--proven hype.std`.
#[test]
fn the_library_is_right() {
    side_by_side(&TARGETS, |_, (target, _)| {
        let args = ["check", "library/std", "--target", target];
        assert_eq!(Compiler::InC.run(&repository(), &args), printed(""));
    });
}

/// By `--proven`, which no help names. What is asked for is checked whole whatever it says.
#[test]
fn a_proven_dependency_is_checked_as_it_is_reached() {
    let files: [(&str, &[u8]); 4] = [
        (
            "app/package.hon",
            b"Package(name: \"mona.app\", dependencies: (lib: Path(\"../lib\")))",
        ),
        ("app/src/main.hype", b"use lib.a\nfn main() { a.right() }"),
        ("lib/package.hon", b"Package(name: \"mona.lib\")"),
        (
            "lib/src/a.hype",
            b"export fn right() { }\nexport fn wrong() { 1_u8 }\ntest \"t\" { 2_u8 }",
        ),
    ];
    let above = SCRATCH.folder("proven", &files);
    let check = |package: &str, proven: &str| {
        Compiler::InC.run(&above, &["check", package, "--proven", proven])
    };
    let told = |lines: &[(&str, &str, &str)]| {
        let lines = lines.iter().map(|(at, line, mark)| {
            let says = "error: this value is not used: `.drop()` discards it";
            format!("lib/src/a.hype:{at}: {says}\n{line}\n{mark}\n")
        });
        gave(1, "", &lines.collect::<String>())
    };
    let wrong = (
        "2:21",
        "export fn wrong() { 1_u8 }",
        "                    ^^^^",
    );
    let of_test = ("3:12", "test \"t\" { 2_u8 }", "           ^^^^");
    assert_eq!(check("app", "mona.lib"), printed(""));
    assert_eq!(check("app", "mona.app"), told(&[wrong, of_test]));
    assert_eq!(check("lib", "mona.lib"), told(&[wrong, of_test]));
    // As of `core`, a dump has nothing of it.
    let args = ["check", "app", "--dump", "mir", "--proven", "mona.lib"];
    let main =
        "main.main\n    _0: ()\nbb0:\n    _0 = call mona.lib/a.right() -> bb1\nbb1:\n    return\n";
    assert_eq!(Compiler::InC.run(&above, &args), printed(main));
    let main = "use lib.a\nfn main() { a.wrong() }";
    fs::write(above.join("app/src/main.hype"), main).unwrap();
    assert_eq!(check("app", "mona.lib"), told(&[wrong]));
}

/// A function that a proven dependency only gives by its name, as the system is given a callback, where what names it
/// is a method that is found as an instance is made. All that it calls and makes is generated with it.
#[test]
fn a_callback_of_a_proven_dependency_is_generated() {
    let std = repository().join("library/std");
    let manifest = format!(
        "Package(name: \"mona.app\", allow_unsafe: [\"hype.std\", \"mona.lib\"], dependencies: (std: Path({:?}), lib: \
         Path(\"../lib\")))",
        std.to_str().unwrap().replace('\\', "/")
    );
    let lib = b"use core.panic.assert

export trait Starts { fn start(self: &Self) }

export struct System { }

impl Starts for System {
    fn start(self: &Self) {
        let callback: extern fn(i32) -> i32 = called
        assert(unsafe { callback(3) } == 7)
    }
}

extern fn called(x: i32) -> i32 { applied(&|y: i32| y * 2 + x - 2) }

fn applied(f: &fn(i32) -> i32) -> i32 { f(3) }

export fn starts<T: Starts>(it: &T) { it.start() }
";
    let files: [(&str, &[u8]); 4] = [
        ("app/package.hon", manifest.as_bytes()),
        (
            "app/src/main.hype",
            b"use lib.a\nuse lib.a.System\nfn main() { a.starts(&System()) }",
        ),
        (
            "lib/package.hon",
            b"Package(name: \"mona.lib\", has_unsafe: true)",
        ),
        ("lib/src/a.hype", lib),
    ];
    let above = SCRATCH.folder("callback", &files);
    for (target, _) in TARGETS {
        let args = ["build", "app", "--proven", "mona.lib", "--target", target];
        assert_eq!(Compiler::InC.run(&above, &args), printed(""), "{target}");
    }
    let built = above.join("app/build").join(*HOST);
    let run = ended(
        &mut Command::new(built.join(executable_name("app", *HOST))),
        &above,
    );
    assert_eq!(run, printed(""));
}

/// Ninja is told which headers a file takes, by TinyCC too, or a change of one builds nothing.
#[test]
fn a_build_knows_the_headers_of_each_file() {
    let build = UNDER_TEST.compiler().parent().unwrap();
    if !build.join("build.ninja").exists() {
        return;
    }
    let run = ended(
        Command::new("cmake").args(["--build", ".", "--", "-t", "deps"]),
        build,
    );
    let header = Path::new("src").join("sema").join("hir").join("hir.h");
    let has_header =
        run.stdout.contains(header.to_str().unwrap()) || run.stdout.contains("src/sema/hir/hir.h");
    assert!(has_header, "{}{}", run.stdout, run.stderr);
}

/// The folders of its source, each after those that it includes from, so no two of them need each other.
const FOLDERS: [(&str, &[&str]); 8] = [
    ("base", &[]),
    ("source", &["base"]),
    ("target", &[]),
    ("syntax", &["source"]),
    ("manifest", &["syntax"]),
    ("sema", &["base", "manifest", "syntax", "target"]),
    ("codegen", &["base", "sema", "target"]),
    (
        "driver",
        &["codegen", "manifest", "sema", "source", "syntax", "target"],
    ),
];

#[test]
fn a_folder_includes_from_what_is_listed_for_it() {
    for (nth, (folder, uses)) in FOLDERS.iter().enumerate() {
        for of in *uses {
            let before = FOLDERS[..nth].iter().any(|(it, _)| it == of);
            assert!(before, "{folder} stands before {of}");
        }
    }
    let root = repository().join("compiler/c/src");
    let mut found = BTreeMap::new();
    for entry in fs::read_dir(&root).unwrap() {
        let name = entry.unwrap().file_name().into_string().unwrap();
        let mut uses = BTreeSet::new();
        let mut has_file = false;
        let mut folders = vec![root.join(&name)];
        while let Some(folder) = folders.pop() {
            for entry in fs::read_dir(folder).unwrap() {
                let path = entry.unwrap().path();
                if path.is_dir() {
                    folders.push(path);
                    continue;
                }
                has_file = true;
                let text = fs::read_to_string(&path).unwrap();
                let included = text.lines().filter_map(|line| {
                    let (of, _) = line.strip_prefix("#include \"")?.split_once('/')?;
                    (of != name).then(|| String::from(of))
                });
                uses.extend(included);
            }
        }
        // Git keeps no folder that is empty, and a checkout may.
        if has_file {
            found.insert(name, uses);
        }
    }
    let listed = FOLDERS.map(|(folder, uses)| {
        let uses = uses.iter().copied().map(String::from).collect();
        (String::from(folder), uses)
    });
    assert_eq!(found, BTreeMap::from(listed));
}

/// Of what the one in Hype has more, nothing is taken for a command, and of the forms it prints only its own.
#[test]
fn what_the_compiler_in_hype_alone_has_is_refused() {
    let folder = SCRATCH.folder("refused", &[]);
    let refused = |args: &[&str], command: &str, reason: &str| {
        let says = format!("error: {reason}\nfor more: bootstrap-c{command} --help\n");
        assert_eq!(
            Compiler::InC.run(&folder, args),
            gave(2, "", &says),
            "{args:?}"
        );
    };
    for command in [
        "",
        "help;extra",
        "help",
        "run",
        "test",
        "bench",
        "fmt",
        "add",
        "update",
        "cache",
        "lsp",
        "syntax",
        "interpret",
    ] {
        refused(&[command], "", &format!("no command `{command}`"));
    }
    for form in ["ast", "ir"] {
        let reason = format!("`--dump` takes `hir` or `mir`, not `{form}`");
        refused(&["check", "--dump", form], " check", &reason);
    }
}

/// What `hype` takes from elsewhere is left to it.
#[test]
fn a_package_that_would_be_fetched_is_refused() {
    let source =
        "Git(url: \"https://example.org/a\", name: \"mona.a\", at: Tag(\"v1.0.0\"), hash: \"\")";
    for (field, column, marked) in [
        (format!("dependencies: (a: {source})"), 46, source.len()),
        (String::from("pins: ()"), 34, 2),
    ] {
        let manifest = format!("Package(name: \"mona.game\", {field})");
        let files: [(&str, &[u8]); 2] =
            [("package.hon", manifest.as_bytes()), ("src/game.hype", b"")];
        let folder = SCRATCH.folder("of_c_fetched", &files);
        let says = format!(
            "package.hon:1:{column}: error: `bootstrap-c` takes neither `Git` nor `pins`, which `hype` does\n\
             {manifest}\n{}{}\n",
            " ".repeat(column - 1),
            "^".repeat(marked)
        );
        assert_eq!(Compiler::InC.run(&folder, &["check"]), gave(1, "", &says));
    }
}

#[test]
fn each_help_is_whole() {
    let folder = SCRATCH.folder("of_c_help", &[]);
    let of_all = "bootstrap-c 0.1.0
The C compiler for Hype

Usage: bootstrap-c [options] <command>

Commands:
  check  Report every error in a package
  build  Compile a package's program to an executable

Options:
  -h, --help     Print this text
      --version  Print the version

A package is a folder with a `package.hon` and a `src`. In the folder of a
`workspace.hon`, check takes every member and build takes every program.
";
    let of_check = "Report every error in a package

Usage: bootstrap-c check [options] [package]

Arguments:
  [package]  The package's folder: the current one where none is named

Options:
      --target <arch-os>  What the program is compiled for, as aarch64-linux, or
                          aarch64-linux-musl where the C library is musl: this
                          machine where none is named
  -h, --help              Print this text
";
    let of_build = "Compile a package's program to an executable

Usage: bootstrap-c build [options] [package]

Arguments:
  [package]  The package's folder: the current one where none is named

Options:
      --target <arch-os>  What the program is compiled for, as aarch64-linux, or
                          aarch64-linux-musl where the C library is musl: this
                          machine where none is named
      --output <path>     Where the executable is written: build/<target>/<name>
                          in the package's folder, or its workspace's, where
                          none is named
  -h, --help              Print this text
";
    for (args, help) in [
        (&["--help"][..], of_all),
        (&["check", "--help"], of_check),
        (&["build", "--help"], of_build),
    ] {
        assert_eq!(Compiler::InC.run(&folder, args), printed(help), "{args:?}");
    }
}

/// Only Linux holds a process to such a limit, and a sanitizer takes more for itself.
#[test]
fn no_memory_is_told() {
    if !HOST.ends_with("-linux") || UNDER_TEST.tool("arena_test").exists() {
        return;
    }
    let folder = SCRATCH.folder(
        "of_c_memory",
        &[
            ("package.hon", b"Package(name: \"mona.game\")"),
            ("src/game.hype", b""),
        ],
    );
    let mut command = Command::new("sh");
    command
        .args(["-c", "ulimit -c 0 && ulimit -d 4096 && exec \"$0\" check"])
        .arg(Compiler::InC.path());
    let told = gave(1, "", "error: out of memory\n");
    assert_eq!(ended(&mut command, &folder), told);
}
