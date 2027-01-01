//! What the compiler in C alone is held to: the tests that are written in C, what its folders include, and what a build of it says.

use std::collections::BTreeSet;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

use harness::{repository, side_by_side, with_root};

use crate::SCRATCH;
use crate::asked::Compiler;
use crate::beside::copy_package;
use crate::bootstrap::UNDER_TEST;
use crate::host::{HOST, TARGETS, executable_name};
use crate::run::{End, ended, gave, printed};

/// Each looks at what no command line reaches.
#[test]
fn the_tests_in_c_pass() {
    let folder = SCRATCH.folder("of_c", &[]);
    let run = ended(&mut Command::new(UNDER_TEST.tool("units")), &folder);
    assert_eq!(run, printed(""));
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

/// A file of the library whose name could stand for another in the text that is made of it.
#[test]
fn a_file_of_the_library_has_a_plain_name() {
    let folder = SCRATCH.folder("embed", &[]);
    let mut embed = Command::new(UNDER_TEST.tool("embed"));
    let mut run = ended(embed.args(["library.inc", "src/No.hype"]), &folder);
    // The C library of Windows ends a line so, which `embed` leaves as it is.
    run.stderr = run.stderr.replace("\r\n", "\n");
    let says = "src/No.hype: a name is of small letters, digits, `_`, `.` and `/`\n";
    assert_eq!(run, gave(1, "", says));
}

/// Whole and for every target, tests and all, as the check of a program that has it says nothing of what is not reached.
#[test]
fn the_library_is_right() {
    side_by_side(&TARGETS, |_, (target, _)| {
        let args = ["check", "library/std", "--target", target];
        assert_eq!(Compiler::InC.run(&repository(), &args), printed(""));
    });
}

/// Writes a workspace of `app` and of `std` as it is with one more file, `a.hype`.
fn with_std_of(name: &str, main: &[u8], std: &[u8]) -> PathBuf {
    let root = SCRATCH.folder(
        name,
        &[
            (
                "workspace.hon",
                b"Workspace(members: (app: \"app\", std: \"std\"))",
            ),
            (
                "app/package.hon",
                b"Package(name: \"mona.app\", dependencies: (std: Compiler))",
            ),
            ("app/src/main.hype", main),
        ],
    );
    copy_package(&repository().join("library/std"), &root.join("std"));
    fs::write(root.join("std/src/a.hype"), std).unwrap();
    root
}

/// What is asked for is checked whole.
#[test]
fn the_library_is_checked_as_it_is_reached() {
    let root = with_std_of(
        "reached",
        b"use std.a\nfn main() { a.right() }",
        b"export fn right() { }\nexport fn wrong() { 1_u8 }\ntest \"t\" fn() { 2_u8 }",
    );
    let check = |package: &str| Compiler::InC.run(&root, &["check", package]);
    let told = |lines: &[(&str, &str, &str)]| {
        let lines = lines.iter().map(|(at, line, mark)| {
            let says = "error: this value is not used: `.drop()` discards it";
            format!("std/src/a.hype:{at}: {says}\n{line}\n{mark}\n")
        });
        gave(1, "", &lines.collect::<String>())
    };
    let wrong = (
        "2:21",
        "export fn wrong() { 1_u8 }",
        "                    ^^^^",
    );
    let of_test = ("3:17", "test \"t\" fn() { 2_u8 }", "                ^^^^");
    assert_eq!(check("app"), printed(""));
    assert_eq!(check("std"), told(&[wrong, of_test]));
    // A dump has nothing of it.
    let args = ["check", "app", "--dump", "mir"];
    let main =
        "main.main\n    _0: ()\nbb0:\n    _0 = call hype.std/a.right() -> bb1\nbb1:\n    return\n";
    assert_eq!(Compiler::InC.run(&root, &args), printed(main));
    let main = "use std.a\nfn main() { a.wrong() }";
    fs::write(root.join("app/src/main.hype"), main).unwrap();
    assert_eq!(check("app"), told(&[wrong]));
}

/// A function that the library only gives by its name, as the system is given a callback, where what names it is a method
/// that is found as an instance is made. All that it calls and makes is generated with it.
#[test]
fn a_callback_of_the_library_is_generated() {
    let std = b"\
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
    let main = b"use std.a\nuse std.a.System\nfn main() { a.starts(&System()) }";
    let root = with_std_of("callback", main, std);
    for (target, _) in TARGETS {
        let args = ["build", "app", "--target", target];
        assert_eq!(Compiler::InC.run(&root, &args), printed(""), "{target}");
    }
    let built = root.join("build").join(*HOST);
    let run = ended(
        &mut Command::new(built.join(executable_name("app", *HOST))),
        &root,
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

/// The folders of its source, each after those that it may include from, so no two of them need each other.
const FOLDERS: [&str; 8] = [
    "base", "source", "target", "syntax", "manifest", "sema", "codegen", "driver",
];

/// Those of `sema`, in the same way.
const SEMA_FOLDERS: [&str; 10] = [
    "program", "value", "types", "hir", "mir", "borrowck", "machine", "resolve", "check", "drive",
];

/// What every folder of `sema` may include. A type names a value, a function computes it, and a function has types: these are
/// read and computed when a type first needs them.
const ON_DEMAND: [&str; 2] = ["sema/resolve/on_demand.h", "sema/drive/compute.h"];

#[test]
fn a_folder_includes_from_those_before_it() {
    let root = repository().join("compiler/c/src");
    let (mut wrong, mut count) = (Vec::new(), 0);
    let place = |path: &str| {
        let mut parts = path.split('/');
        let mut within = |folders: &[&str]| {
            let part = parts.next().unwrap();
            let place = folders.iter().position(|it| *it == part);
            place.unwrap_or_else(|| panic!("the folder of {path} has no place"))
        };
        let folder = within(&FOLDERS);
        let is_sema = FOLDERS[folder] == "sema";
        (folder, if is_sema { within(&SEMA_FOLDERS) } else { 0 })
    };
    let mut folders = vec![root.clone()];
    while let Some(folder) = folders.pop() {
        for entry in fs::read_dir(folder).unwrap() {
            let path = entry.unwrap().path();
            if path.is_dir() {
                folders.push(path);
                continue;
            }
            let name = path.strip_prefix(&root).unwrap().to_str().unwrap();
            let name = name.replace('\\', "/");
            let is_header = path.extension().is_some_and(|it| it == "h");
            let text = fs::read_to_string(&path).unwrap();
            for line in text.lines() {
                let included = line.strip_prefix("#include \"");
                let Some(of) = included.and_then(|it| it.strip_suffix('"')) else {
                    continue;
                };
                if ON_DEMAND.contains(&of) {
                    continue;
                }
                count += 1;
                // Only a source names one of its own folder by its file alone: what a header names so, Windows' compilers
                // look for beside each file that leads to the header too, where another of that name may be.
                let is_right = if of.contains('/') {
                    place(of) < place(&name) || (is_header && place(of) == place(&name))
                } else {
                    !is_header
                };
                if !is_right {
                    wrong.push(format!("{name}: {of}"));
                }
            }
        }
    }
    assert!(count > 1000, "{count} includes are found");
    assert_eq!(wrong, [""; 0]);
}

/// The function that a line at the start of a file's column declares or defines, and whether nothing but its file may call it.
fn declared(line: &str) -> Option<(&str, bool)> {
    let (head, _) = line.split_once('(')?;
    let is_code = head.starts_with(|c: char| c.is_ascii_alphabetic())
        && !head.contains('=')
        && !["typedef ", "struct {", "union {", "enum {"]
            .iter()
            .any(|word| head.starts_with(word));
    let name = head.rsplit([' ', '*']).next()?;
    (is_code && name.len() < head.len()).then(|| (name, head.starts_with("static ")))
}

/// Those of the system, which has a file for each, the one that says what the tests may see of Windows', and what the folders
/// below `resolve` ask for.
const OF_OTHER_FILES: [&str; 4] = [
    "driver/host.h",
    "driver/windows_io.h",
    "target/platform.h",
    "sema/resolve/on_demand.h",
];

/// So an include says whose functions a file calls.
#[test]
fn a_header_declares_what_the_file_of_its_name_defines() {
    let root = repository().join("compiler/c/src");
    let mut folders = vec![root.clone()];
    let (mut wrong, mut count) = (Vec::new(), 0);
    while let Some(folder) = folders.pop() {
        for entry in fs::read_dir(folder).unwrap() {
            let path = entry.unwrap().path();
            if path.is_dir() {
                folders.push(path);
                continue;
            }
            let name = path.strip_prefix(&root).unwrap().to_str().unwrap();
            let name = name.replace('\\', "/");
            if path.extension().is_none_or(|it| it != "h") || OF_OTHER_FILES.contains(&&*name) {
                continue;
            }
            let source = fs::read_to_string(path.with_extension("c")).unwrap_or_default();
            let defined: BTreeSet<_> = source
                .lines()
                .filter_map(declared)
                .filter_map(|(function, is_static)| (!is_static).then_some(function))
                .collect();
            let header = fs::read_to_string(&path).unwrap();
            for (function, is_static) in header.lines().filter_map(declared) {
                count += 1;
                if !is_static && !defined.contains(function) {
                    wrong.push(format!("{name}: {function}"));
                }
            }
        }
    }
    assert!(count > 800, "{count} functions are found");
    assert_eq!(wrong, [""; 0]);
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

/// It checks a program with shaders, and builds `hype`, which has none.
#[test]
fn a_shader_is_written_by_hype_alone() {
    const MAIN: &str = "\
@lang(gpu_compute)
struct Compute { group: Array<u32, 3> }
@lang(gpu_shader_forms)
struct ShaderForms { spirv: &[u32], metal: &Str, group: Array<u32, 3>, checks: &[&Str], item_size_max: u32 }
@lang(gpu_compute_shader)
struct ComputeShader<R, F = ()> { forms: &ShaderForms, fixed: Array<u32, 16> }
struct Root { }
@Compute(group: [1, 1, 1])
gpu fn shade(root: Root) { }
fn main() { let _shader = shade }
";
    let folder = SCRATCH.folder(
        "shader-in-c",
        &[
            (
                "package.hon",
                with_root("Package(name: \"mona.shader\", has_unsafe: true)").as_bytes(),
            ),
            ("src/main.hype", MAIN.as_bytes()),
        ],
    );
    assert_eq!(Compiler::InC.run(&folder, &["check"]), printed(""));
    let told = "\
src/main.hype:10:4: error: `main.main` names a shader, which `hype` writes and this compiler, which builds that, does not
fn main() { let _shader = shade }
   ^^^^
";
    assert_eq!(Compiler::InC.run(&folder, &["build"]), gave(1, "", told));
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
