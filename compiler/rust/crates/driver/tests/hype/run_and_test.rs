//! `run` and `test`, which the compiler in Hype alone has.

use std::env::consts::{ARCH, OS};
use std::fs;
use std::path::PathBuf;
use std::process::Command;

use crate::self_hosted::{COMPILER, hype};
use crate::{
    Run, SCRATCH, ended, executable_name, fed, gave, library_beside, package, printed, workspace,
};

/// Tests that end in each way there is, the first of them the slowest.
const TESTED: &str = r#"//- package
name = "mona.tested"
unsafe = true
allow_unsafe = ["hype.std"]
dependencies = (std: (path: "../library/std"), lib: (path: "../lib"))
//- main
use lib.number.one
use core.panic.assert

test "counts" {
    mut n = 0_u64
    while n < 20000000 { n += 1 }
    assert(n == 20000000)
}

test "is not equal" { assert(one() + 1 == 3) }

test "overflows" {
    mut n = 255_u8
    n += u8.from(one())
}
//- world.map
use std.fs.File
use std.fs.Fs
use std.fs.OpenMode
use core.io_error.IoError
use std.out.Out

test "fails" fn() -> Result[(), i64] { fail 7 }

test "finds the file of its package" fn() -> Result[(), IoError] uses Fs {
    let mark = File.open("mark", OpenMode.Read)?
    mark.close()
}

test "prints" fn() uses Out { Out.print("a line\nand the start of one") }

test "prints and fails" fn() -> Result[(), &Str] uses Out {
    Out.print("a line\nand the start of one")
    fail "no more"
}
//- world.wait
use std.clock.Duration
use std.tasks.{Stopped, Tasks}

test "waits" async fn() -> Result[(), Stopped] uses Tasks {
    Tasks.sleep(Duration(ns: 1000)).await()
}

test "waits and fails" async fn() -> Result[(), u8] uses Tasks {
    Tasks.sleep(Duration(ns: 1000)).await().drop()
    fail 9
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
                b"export fn one() -> i32 { 1 }\ntest \"is not run\" { let _x = 1_i32 / (one() - 1) }\n",
            ),
        ],
    );
    let folder = above.join(name);
    fs::write(folder.join("mark"), "").unwrap();
    folder
}

#[test]
#[ignore = "`cargo gate-self` runs it"]
fn the_tests_of_a_package_are_run_and_reported_in_their_order() {
    let folder = tested("tests-all", "tested");
    let expected = "\
test main: counts ... ok
test main: is not equal ... failed
    src/main.hype:10:23: panic: assertion `left == right` failed
      left:  2
      right: 3
test main: overflows ... failed
    src/main.hype:14:5: panic: integer overflow
test world.map: fails ... failed
    error: 7
test world.map: finds the file of its package ... ok
test world.map: prints ... ok
test world.map: prints and fails ... failed
    a line
    and the start of one
    error: no more
test world.wait: waits ... ok
test world.wait: waits and fails ... failed
    error: 9

5 of 9 tests failed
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
        "build/{ARCH}-{OS}/mona.tested.test{}",
        std::env::consts::EXE_SUFFIX
    );
    let program = folder.join(program);
    let one = ended(Command::new(&program).arg("main: is not equal"), &folder);
    assert_eq!(
        one,
        Run {
            status: Some(101),
            stdout: String::new(),
            stderr: String::from(
                "src/main.hype:10:23: panic: assertion `left == right` failed\n  left:  2\n  right: 3\n"
            ),
        }
    );
    let several = "error: an executable of tests takes one argument, the name of a test\n";
    for (args, error) in [
        (&["main: is not"][..], "error: no test `main: is not`\n"),
        (&[], several),
        (&["main: counts", "main: counts"], several),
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
#[ignore = "`cargo gate-self` runs it"]
fn the_tests_whose_name_holds_a_text_are_run() {
    let folder = tested("tests-only", "tested");
    let run = |status, stdout: &str, stderr: &str| Run {
        status: Some(status),
        stdout: String::from(stdout),
        stderr: String::from(stderr),
    };
    assert_eq!(
        hype(&folder, &["test", "--only", "map: prints"]),
        run(
            1,
            "test world.map: prints ... ok\ntest world.map: prints and fails ... failed\n    \
             a line\n    and the start of one\n    error: no more\n\n1 of 2 tests failed, 7 not run\n",
            ""
        )
    );
    assert_eq!(
        hype(&folder, &["test", "--only", "counts"]),
        run(
            0,
            "test main: counts ... ok\n\n1 test passed, 8 not run\n",
            ""
        )
    );
    // A dependency's is none of them.
    assert_eq!(
        hype(&folder, &["test", "--only", "is not run"]),
        run(1, "", "error: no test's name holds `is not run`\n")
    );
}

#[test]
#[ignore = "`cargo gate-self` runs it"]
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
            ("src/lib.hype", b"export fn one() -> i32 { 1 }\n"),
        ],
    );
    assert_eq!(hype(&folder, &["test"]), passed);
    assert!(!folder.join("build").exists());
}

/// `test` holds in what `hype test` builds, a dependency's code included, and in no other program. A
/// test whose condition does not hold there is none.
#[test]
#[ignore = "`cargo gate-self` runs it"]
fn a_condition_knows_whether_the_tests_are_built() {
    const MAIN: &str = r#"use lib.kind.kind
use std.out.Out
use core.panic.assert

comptime ROWS: i32 = comptime if test { 7 } else { 1 }

@when(test)
fn fixture() -> i32 { ROWS }

fn main() uses Out { Out.print("${kind()} ${ROWS}") }

test "is built" {
    assert(fixture() == 7)
    assert(kind() == "tests")
}

@when(!test)
test "is never there" { }
"#;
    const KIND: &str = "\
export fn kind() -> &Str { comptime if test { \"tests\" } else { \"program\" } }
";
    library_beside("tests-when");
    let folder = SCRATCH.folder(
        "tests-when/app",
        &[
            (
                "package.hype",
                b"name = \"mona.app\"\nallow_unsafe = [\"hype.std\"]\n\
                  dependencies = (std: (path: \"../library/std\"), lib: (path: \"lib\"))",
            ),
            ("src/main.hype", MAIN.as_bytes()),
            ("lib/package.hype", b"name = \"mona.lib\""),
            ("lib/src/kind.hype", KIND.as_bytes()),
        ],
    );
    assert_eq!(hype(&folder, &["run"]), printed("program 1\n"));
    assert_eq!(
        hype(&folder, &["test"]),
        printed("test main: is built ... ok\n\n1 test passed\n")
    );
}

#[test]
#[ignore = "`cargo gate-self` runs it"]
fn a_workspace_runs_its_program_and_the_tests_of_its_members() {
    let root = workspace("run/members");
    // The tests of one package are named as they are alone; of several, by its name too.
    assert_eq!(
        hype(&root, &["test", "app"]),
        printed("test main: runs ... ok\n\n1 test passed\n")
    );
    assert_eq!(
        hype(&root, &["test"]),
        printed(
            "test mona.app/main: runs ... ok\ntest mona.lib/number: counts ... ok\n\n\
             2 tests passed\n"
        )
    );
    // Each package's program of them is in the workspace's folder, under its whole name.
    let target = format!("{ARCH}-{OS}");
    for name in ["mona.app.test", "mona.lib.test"] {
        let program = root
            .join("build")
            .join(&target)
            .join(executable_name(name, &target));
        fs::metadata(program).unwrap();
    }
    assert!(!root.join("app/build").exists());
    assert_eq!(
        hype(&root, &["test", "--only", "mona.lib/"]),
        printed("test mona.lib/number: counts ... ok\n\n1 test passed, 1 not run\n")
    );

    // Two programs: `run` is told which.
    let several = "workspace.hype: error: several members have a program: `app`, `tool`: the \
                   command takes the folder of one\n";
    assert_eq!(hype(&root, &["run"]), gave(1, "", several));
    assert_eq!(hype(&root, &["run", "tool"]), gave(2, "", ""));
    fs::write(
        root.join("workspace.hype"),
        "members = [\"libs/lib\"]\nallow_unsafe = [\"hype.std\"]\ndependencies = (std: (path: \"../library/std\"))\n",
    )
    .unwrap();
    let none = "workspace.hype: error: no member has a `src/main.hype`\n";
    assert_eq!(hype(&root, &["run"]), gave(1, "", none));
}

/// It has this program's three streams, what follows `--`, and its status is the command's.
#[test]
#[ignore = "`cargo gate-self` runs it"]
fn a_program_is_built_and_run() {
    const PROGRAM: &str = r#"//- package
name = "corpus.program"
executable = "greet"
unsafe = true
allow_unsafe = ["hype.std"]
dependencies = (std: (path: "../library/std"))
//- main
use core.alloc.Heap
use std.env.Env
use std.input.In
use std.out.Out
use core.panic.panic
use core.ptr.from_address

fn main(heap: Heap) -> u8 uses Env, In, Out {
    let args = Env.args() catch _ { panic("not UTF-8") }
    for arg in &args[1..args.len()] {
        if *arg == "crash" {
            unsafe { from_address[u64](8).write(1) }
        }
        Out.print("[${*arg}]")
    }
    let input = In.read_text(heap) catch _ { panic("not read") }
    Out.write_error(input.as_str()).drop()
    3
}

test "passes" { }
"#;
    let (name, above) = package("run/program", "program.hype", PROGRAM);
    library_beside("run/program");
    let build = above.join(&name).join("build");
    let run = |args: &[&str]| {
        let _none = fs::remove_dir_all(&build);
        fed(Command::new(&*COMPILER).args(args), &above, b"some\ntext")
    };
    let stderr = "some\ntext";
    assert_eq!(run(&["run", &name]), gave(3, "", stderr));
    assert_eq!(
        run(&["run", &name, "--", "a b", "", "--", "\"é\\"]),
        gave(3, "[a b]\n[]\n[--]\n[\"é\\]\n", stderr)
    );
    // The one of the tests is named after the package.
    assert_eq!(hype(&above, &["test", &name]).status, Some(0));
    let target = format!("{ARCH}-{OS}");
    let mut built: Vec<String> = fs::read_dir(build.join(&target))
        .unwrap()
        .map(|file| file.unwrap().path())
        .filter(|file| file.extension() != Some("pdb".as_ref()))
        .map(|file| file.file_name().unwrap().to_str().unwrap().to_owned())
        .collect();
    built.sort_unstable();
    let expected = ["corpus.program.test", "greet"].map(|name| executable_name(name, &target));
    assert_eq!(built, expected);

    #[cfg(unix)]
    assert_eq!(
        hype(&above, &["run", &name, "--", "crash"]),
        gave(1, "", "error: the program was ended: signal 11\n")
    );
}
