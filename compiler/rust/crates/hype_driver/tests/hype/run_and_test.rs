//! `run` and `test`, asked of both compilers, which do the same.

use std::env::consts::{ARCH, OS};
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

use crate::self_hosted::{COMPILER, port};
use crate::{
    Run, SCRATCH, ended, executable_name, fed, gave, hype, library_beside, package, printed,
    workspace,
};

/// What both compilers give for `args`, run from `folder` one after the other.
fn both(folder: &Path, args: &[&str]) -> Run {
    let given = port(folder, args);
    assert_eq!(given, hype(folder, args), "{args:?}");
    given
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
#[ignore = "`cargo gate-self` runs it"]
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
    assert_eq!(both(above, &["test", "tested"]), failed(expected));
    assert_eq!(both(&folder, &["test", "--jobs", "1"]), failed(expected));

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
#[ignore = "`cargo gate-self` runs it"]
fn the_tests_whose_name_holds_a_text_are_run() {
    let folder = tested("tests-only", "tested");
    let run = |status, stdout: &str, stderr: &str| Run {
        status: Some(status),
        stdout: String::from(stdout),
        stderr: String::from(stderr),
    };
    assert_eq!(
        both(&folder, &["test", "--only", "map.prints"]),
        run(
            1,
            "test world.map.prints ... ok\ntest world.map.prints_and_fails ... failed\n    \
             a line\n    and the start of one\n    error: no more\n\n1 of 2 tests failed, 5 not run\n",
            ""
        )
    );
    assert_eq!(
        both(&folder, &["test", "--only", "counts"]),
        run(
            0,
            "test main.counts ... ok\n\n1 test passed, 6 not run\n",
            ""
        )
    );
    // A dependency's is none of them.
    assert_eq!(
        both(&folder, &["test", "--only", "is_not_run"]),
        run(1, "", "error: no test's name holds `is_not_run`\n")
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
            ("src/lib.hype", b"pub fn one() -> i32 { 1 }\n"),
        ],
    );
    assert_eq!(both(&folder, &["test"]), passed);
    assert!(!folder.join("build").exists());
}

#[test]
#[ignore = "`cargo gate-self` runs it"]
fn a_workspace_runs_its_program_and_the_tests_of_its_members() {
    let root = workspace("run/members");
    // The tests of one package are named as they are alone; of several, by its name too.
    assert_eq!(
        both(&root, &["test", "app"]),
        printed("test main.runs ... ok\n\n1 test passed\n")
    );
    assert_eq!(
        both(&root, &["test"]),
        printed(
            "test mona.app/main.runs ... ok\ntest mona.lib/number.counts ... ok\n\n\
             2 tests passed\n"
        )
    );
    assert_eq!(
        both(&root, &["test", "--only", "mona.lib/"]),
        printed("test mona.lib/number.counts ... ok\n\n1 test passed, 1 not run\n")
    );

    // Two programs: `run` is told which.
    let several = "workspace.hype: error: several members have a program: `app`, `tool`: the \
                   command takes the folder of one\n";
    assert_eq!(both(&root, &["run"]), gave(1, "", several));
    assert_eq!(both(&root, &["run", "tool"]), gave(2, "", ""));
    fs::write(
        root.join("workspace.hype"),
        "members = [\"libs/lib\"]\ndependencies = (std: (path: \"../library/std\"))\n",
    )
    .unwrap();
    let none = "workspace.hype: error: no member has a `src/main.hype`\n";
    assert_eq!(both(&root, &["run"]), gave(1, "", none));
}

/// It has this program's three streams, what follows `--`, and its status is the command's.
#[test]
#[ignore = "`cargo gate-self` runs it"]
fn a_program_is_built_and_run() {
    const PROGRAM: &str = r#"//- package
name = "corpus.program"
executable = "greet"
unsafe = true
dependencies = (std: (path: "../library/std"))
//- main
use std.alloc.Heap
use std.env.Env
use std.input.{In, read_text}
use std.out.{Out, print}
use std.panic.panic
use std.ptr.from_address

fn main(heap: Heap) -> u8 uses impl Env, impl In, impl Out {
    let args = Env.args() else panic("not UTF-8")
    for arg in &args[1..args.len()] {
        if *arg == "crash" {
            unsafe { from_address[u64](8).write(1) }
        }
        print("[${*arg}]")
    }
    let input = read_text(heap) else panic("not read")
    Out.write_error(input.as_str()).drop()
    3
}

@test
fn passes() { }
"#;
    let (name, above) = package("run/program", "program.hype", PROGRAM);
    library_beside("run/program");
    let build = above.join(&name).join("build");
    let run = |args: &[&str]| {
        let [given, expected] =
            [&*COMPILER, Path::new(env!("CARGO_BIN_EXE_hype"))].map(|compiler| {
                let _none = fs::remove_dir_all(&build);
                fed(Command::new(compiler).args(args), &above, b"some\ntext")
            });
        assert_eq!(given, expected, "{args:?}");
        given
    };
    let stderr = "some\ntext";
    assert_eq!(run(&["run", &name]), gave(3, "", stderr));
    assert_eq!(
        run(&["run", &name, "--", "a b", "", "--", "\"é\\"]),
        gave(3, "[a b]\n[]\n[--]\n[\"é\\]\n", stderr)
    );
    // The one of the tests is named after the package.
    assert_eq!(both(&above, &["test", &name]).status, Some(0));
    let target = format!("{ARCH}-{OS}");
    let mut built: Vec<String> = fs::read_dir(build.join(&target))
        .unwrap()
        .map(|file| file.unwrap().path())
        .filter(|file| file.extension() != Some("pdb".as_ref()))
        .map(|file| file.file_name().unwrap().to_str().unwrap().to_owned())
        .collect();
    built.sort_unstable();
    let expected = ["greet", "program.test"].map(|name| executable_name(name, &target));
    assert_eq!(built, expected);

    #[cfg(unix)]
    assert_eq!(
        port(&above, &["run", &name, "--", "crash"]),
        gave(1, "", "error: the program was ended: signal 11\n")
    );
}
