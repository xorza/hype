//! `run` and `test`, which the compiler in Hype alone has.

use std::fs;
use std::path::PathBuf;
use std::process::Command;

use crate::compiler::{COMPILER, hype};
use crate::host::{HOST, executable_name};
use crate::program::Program;
use crate::run::{Run, ended, fed, gave, printed};
use crate::{SCRATCH, library_beside, package_beside, workspace};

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
    let program = Program::of_case(group, case, TESTED);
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
    let folder = program.folder();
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
    let failed = |stdout: &str| gave(1, stdout, "");
    // From above the package: a test runs in the package's folder all the same.
    let above = folder.parent().unwrap();
    assert_eq!(hype(above, &["test", "tested"]), failed(expected));
    assert_eq!(hype(&folder, &["test", "--jobs", "1"]), failed(expected));

    let program = format!(
        "build/{}/{}",
        *HOST,
        executable_name("mona.tested.test", *HOST)
    );
    let program = folder.join(program);
    let one = ended(Command::new(&program).arg("main: is not equal"), &folder);
    assert_eq!(
        one,
        gave(
            101,
            "",
            "src/main.hype:10:23: panic: assertion `left == right` failed\n  left:  2\n  right: 3\n"
        )
    );
    let none = "error: an executable of tests takes the name of a test\n";
    for (args, error) in [
        (&["main: is not"][..], "error: no test `main: is not`\n"),
        (&[], none),
    ] {
        assert_eq!(
            ended(Command::new(&program).args(args), &folder),
            gave(1, "", error),
            "{args:?}"
        );
    }
}

#[test]
#[ignore = "`cargo gate-self` runs it"]
fn the_tests_whose_name_holds_a_text_are_run() {
    let folder = tested("tests-only", "tested");
    assert_eq!(
        hype(&folder, &["test", "--only", "map: prints"]),
        gave(
            1,
            "test world.map: prints ... ok\ntest world.map: prints and fails ... failed\n    \
             a line\n    and the start of one\n    error: no more\n\n1 of 2 tests failed, 7 not run\n",
            ""
        )
    );
    assert_eq!(
        hype(&folder, &["test", "--only", "counts"]),
        gave(
            0,
            "test main: counts ... ok\n\n1 test passed, 8 not run\n",
            ""
        )
    );
    // A dependency's is none of them.
    assert_eq!(
        hype(&folder, &["test", "--only", "is not run"]),
        gave(1, "", "error: no test's name holds `is not run`\n")
    );
}

/// Each wrong rule ends at the least value that breaks it, however many tries run at once.
#[test]
#[ignore = "`cargo gate-self` runs it"]
fn a_failure_is_made_smaller() {
    let folder = package_beside("tests-smaller", "properties");
    let expected = "\
test main: a list is the same backwards ... failed at case 1 of 100
    list: [1, 0]
    src/main.hype:67:5: panic: assertion `left == right` failed
      left:  [1, 0]
      right: [0, 1]
test main: a list has fewer than 3 different numbers ... failed at case 1 of 100
    list: [0, 1, 2]
    src/main.hype:75:5: panic: assertion `left < right` failed
      left:  3
      right: 3
test main: a number at a place picked in the list is below 1000 ... failed at case 3 of 100
    list: [1000]
    at 0
    src/main.hype:84:9: panic: assertion `left < right` failed
      left:  1000
      right: 1000
test main: no price is below 0 with a tag past 2 bytes ... failed at case 2 of 100
    order: Order(id: 0, tags: [\"\u{800}\"], price: -1)
    error: at -1
test main: a sum with no 0 written as a divisor divides by none ... failed at case 173 of 1000
    sum: Divide(left: Number(0), right: Add(left: Number(0), right: Number(0)))
    src/main.hype:101:5: panic: assertion failed
test main: a wait passes ... failed at case 4 of 50
    count: 200
    src/main.hype:108:5: panic: assertion `left < right` failed
      left:  200
      right: 200
test main: an order is itself ... ok
test main: a throw is the same in each run ... failed
    src/main.hype:119:5: panic: assertion `left == right` failed
      left:  16028005419543033415
      right: 0

7 of 8 tests failed
";
    assert_eq!(hype(&folder, &["test"]), gave(1, expected, ""));
    // Another seed fails in another case, of twice as many.
    let args = [
        "test", "--only", "a wait", "--seed", "3", "--times", "2", "--jobs", "1",
    ];
    let expected = "\
test main: a wait passes ... failed at case 12 of 100 with --seed 3
    count: 200
    src/main.hype:108:5: panic: assertion `left < right` failed
      left:  200
      right: 200

1 of 1 test failed, 7 not run
";
    assert_eq!(hype(&folder, &args), gave(1, expected, ""));
}

/// The executable runs the cases it is asked for, and prints the values of one that runs alone.
#[test]
#[ignore = "`cargo gate-self` runs it"]
fn a_case_of_a_test_runs_alone() {
    let folder = package_beside("tests-cases", "properties");
    assert_eq!(
        hype(&folder, &["test", "--only", "is itself"]),
        gave(
            0,
            "test main: an order is itself ... ok\n\n1 test passed, 7 not run\n",
            ""
        )
    );
    let program = folder.join(format!(
        "build/{}/{}",
        *HOST,
        executable_name("corpus.properties.test", *HOST)
    ));
    let case =
        |name: &str, args: &[&str]| ended(Command::new(&program).arg(name).args(args), &folder);
    let list = "main: a list is the same backwards";
    let found = gave(
        101,
        "list: [12, 10, 20, 0, 119]\n",
        "src/main.hype:67:5: panic: assertion `left == right` failed\n  \
         left:  [12, 10, 20, 0, 119]\n  right: [119, 0, 20, 10, 12]\n",
    );
    assert_eq!(case(list, &["7", "3", "4"]), found);
    // One of several prints no value.
    let several = case(list, &["7", "3", "100"]);
    assert_eq!(
        several,
        Run {
            stdout: String::new(),
            ..found
        }
    );
    // The same numbers handed over: how many the values are made of, those, and the test's own.
    let given = |values: &[u64], own: &[u64]| {
        let count = [values.len() as u64];
        let words = count.iter().chain(values).chain(own);
        let bytes: Vec<u8> = words.flat_map(|word| word.to_le_bytes()).collect();
        let place = "main: a number at a place picked in the list is below 1000";
        fed(
            Command::new(&program).args([place, "numbers"]),
            &folder,
            &bytes,
        )
    };
    assert_eq!(given(&[], &[]), printed("list: []\n"));
    assert_eq!(given(&[1], &[]), printed("list: [0]\nat 0\n"));
}

#[test]
#[ignore = "`cargo gate-self` runs it"]
fn a_package_with_no_tests_passes() {
    let passed = gave(0, "0 tests passed\n", "");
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
    for name in ["mona.app.test", "mona.lib.test"] {
        let program = root
            .join("build")
            .join(*HOST)
            .join(executable_name(name, *HOST));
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
use core.ptr.dangling

fn main(heap: Heap) -> u8 uses Env, In, Out {
    let args = Env.args() catch _ { panic("not UTF-8") }
    for arg in &args[1..args.len()] {
        if *arg == "crash" {
            unsafe { dangling[u64]().write(1) }
        }
        Out.print("[${*arg}]")
    }
    let input = In.read_text(heap) catch _ { panic("not read") }
    Out.write_error(input.as_str()).drop()
    3
}

test "passes" { }
"#;
    let Program { above, name } = Program::of_case("run/program", "program", PROGRAM);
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
    assert_eq!(
        hype(&above, &["test", &name]),
        printed("test main: passes ... ok\n\n1 test passed\n")
    );
    let mut built: Vec<String> = fs::read_dir(build.join(*HOST))
        .unwrap()
        .map(|file| file.unwrap().path())
        .filter(|file| file.extension() != Some("pdb".as_ref()))
        .map(|file| file.file_name().unwrap().to_str().unwrap().to_owned())
        .collect();
    built.sort_unstable();
    let expected = ["corpus.program.test", "greet"].map(|name| executable_name(name, *HOST));
    assert_eq!(built, expected);

    #[cfg(unix)]
    assert_eq!(
        hype(&above, &["run", &name, "--", "crash"]),
        gave(1, "", "error: the program was ended: signal 11\n")
    );
}
