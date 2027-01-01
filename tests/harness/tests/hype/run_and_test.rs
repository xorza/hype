//! `run`, `test` and `bench`, which the compiler in Hype alone has.

use std::env::consts::OS;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

use harness::{remove_folder, with_root};

use crate::SCRATCH;
use crate::beside::{package_beside, workspace};
use crate::compiler::{COMPILER, hype};
use crate::host::{HOST, executable_name};
use crate::program::Program;
use crate::run::{End, Run, ended, fed, gave, printed};

/// Tests that end in each way there is, the first of them the slowest.
const TESTED: &str = r#"//- package.hon
Package(
    name: "mona.tested",
    dependencies: (lib: Path("../lib")),
)
//- src/main.hype
use lib.number.one

test "counts" fn() {
    mut n = 0_u64
    while n < 20000000 { n += 1 }
    assert(n == 20000000)
}

test "is not equal" fn() { assert(one() + 1 == 3) }

test "overflows" fn() {
    mut n = 255_u8
    n += u8.from(one())
}
//- src/world/map.hype
use std.fs.File
use std.fs.Fs
use std.fs.OpenMode
use core.ops.Destroy
use core.sync.Atomic
use std.out.Out

test "fails" fn() { fail 7_i64 }

test "finds the file of its package" fn{Fs}() {
    let mark = File.open{Fs}("mark", OpenMode.Read)?
    mark.move().close{Fs}()
}

test "prints" fn{Out}() { Out.print("a line\nand the start of one") }

test "prints and fails" fn{Out}() {
    Out.print("a line\nand the start of one")
    fail "no more"
}

struct Held { ended: &Atomic<u32> }

impl Destroy for Held {
    fn destroy(self: &mut Self) { self.ended.add(1).drop() }
}

@derive(Show)
enum Wrong { Missing, Bad(at: u8) }

fn checked(at: u8) -> Result<u8, Wrong> {
    if at == 3 { fail .Bad(at) }
    return at
}

test "one error or another leaves it, of what it holds itself"
fn{Out}(heap: Heap) {
    let ended = Atomic<u32>.new(0)
    defer Out.print("${ended.load()} ended")
    {
        let _held = Held(ended: &ended)
        checked(2)?.drop()
        let text = String.from(heap, "it is held")?
        fail text.as_str()
    }
}

test "an error of a call" fn() { checked(3)?.drop() }

test "returns" fn() {
    if checked(1)? == 1 { return }
    fail Wrong.Missing
}
//- src/world/wait.hype
use std.clock.Duration
use std.tasks.Tasks

test "waits" async fn{Tasks}() {
    Tasks.sleep(Duration.from_us(1)).await()?
}

test "waits and fails" async fn{Tasks}() {
    Tasks.sleep(Duration.from_us(1)).await()?
    fail 9_u8
}
"#;

/// What `hype test` gives for `args`. Each test runs, also where another of this harness had one of the same package.
fn tests_of(folder: &Path, args: &[&str]) -> Run {
    hype(folder, &[&["test", "--rerun"][..], args].concat())
}

/// A type that says it is written as a struct, and is a text.
const MISTOLD: &str = r#"//- package.hon
Package(
    name: "mona.mistold",
    dependencies: (std: Compiler, serial: Path("{repo}/library/serial")),
)
//- src/main.hype
use core.alloc.Alloc
use core.number.Parse
use core.ordered_map.OrderedMap
use serial.encode.Encode
use serial.lists.Lists
use serial.saved
use serial.shaped.{Shaped, shape_of}
use serial.shapes.{Shape, Shapes}
use serial.sink.Sink
use std.env.Env

/// A map from a number to a list, of which each `nth` but the first writes something else.
struct Told { nth: usize }

impl Encode for Told {
    fn encode<S: Sink>(self: &Self, to: &mut S) {
        if self.nth == 1 {
            to.text("red")
            return
        }
        if self.nth == 2 {
            return
        }
        to.map(if self.nth == 3 { 2 } else { 1 })
        to.key()
        to.byte(1)
        if self.nth == 4 {
            to.byte(2)
        }
        if self.nth == 5 {
            to.key()
        }
        to.value()
        to.list(if self.nth == 6 { 3 } else { 2 })
        if self.nth == 7 {
            to.bytes(&[1, 2, 3])
        } else {
            to.item()
            to.byte(1)
            to.item()
            if self.nth != 8 {
                to.byte(2)
            }
        }
        to.list_end()
        if self.nth != 9 {
            to.map_end()
        }
    }
}

impl Shaped for Told {
    fn shape<A: Alloc>(to: &mut Shapes<A>) -> Result<Shape, OutOfMemory> {
        return shape_of<OrderedMap<u8, Vec<u8>>, A>(to)?
    }
}

fn main{Env}(heap: Heap) {
    let args = Env.args() catch _ { panic("they are UTF-8") }
    let nth = usize.parse(args[1]) catch _ { panic("it is a number") }
    saved.write(heap, &Told(nth:), Lists.ByRows).drop()
}
"#;

/// Writes the package of [`TESTED`] as `case` under `group`.
fn tested(group: &str, case: &str) -> PathBuf {
    let program = Program::of_case(group, case, TESTED);
    SCRATCH.folder(
        &format!("{group}/lib"),
        &[
            ("package.hon", b"Package(name: \"mona.lib\")"),
            (
                "src/number.hype",
                b"export fn one() -> i32 { 1 }\ntest \"is not run\" fn() { let _x = 1_i32 / (one() - 1) }\n",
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
    src/main.hype:9:28: panic: assertion `left == right` failed
      left:  2
      right: 3
test main: overflows ... failed
    src/main.hype:13:5: panic: integer overflow
test world.map: fails ... failed
    src/world/map.hype:8:21: error: 7
test world.map: finds the file of its package ... ok
test world.map: prints ... ok
test world.map: prints and fails ... failed
    a line
    and the start of one
    src/world/map.hype:19:5: error: no more
test world.map: one error or another leaves it, of what it holds itself ... failed
    1 ended
    src/world/map.hype:44:9: error: it is held
test world.map: an error of a call ... failed
    src/world/map.hype:48:44: error: Bad(3)
test world.map: returns ... ok
test world.wait: waits ... ok
test world.wait: waits and fails ... failed
    src/world/wait.hype:10:5: error: 9

7 of 12 tests failed
";
    let failed = |stdout: &str| gave(1, stdout, "");
    // From above the package: a test runs in the package's folder all the same.
    let above = folder.parent().unwrap();
    assert_eq!(tests_of(above, &["tested"]), failed(expected));
    assert_eq!(tests_of(&folder, &["--jobs", "1"]), failed(expected));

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
            "src/main.hype:9:28: panic: assertion `left == right` failed\n  left:  2\n  right: 3\n"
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
        tests_of(&folder, &["--only", "map: prints"]),
        gave(
            1,
            "test world.map: prints ... ok\ntest world.map: prints and fails ... failed\n    \
             a line\n    and the start of one\n    src/world/map.hype:19:5: error: no more\n\n1 of 2 tests failed, 10 not run\n",
            ""
        )
    );
    assert_eq!(
        tests_of(&folder, &["--only", "counts"]),
        gave(
            0,
            "test main: counts ... ok\n\n1 test passed, 11 not run\n",
            ""
        )
    );
    // A dependency's is none of them.
    assert_eq!(
        tests_of(&folder, &["--only", "is not run"]),
        gave(1, "", "error: no test's name holds `is not run`\n")
    );
}

/// Each test here fails with the least of its values at once, so its search ends well before the 10 seconds a run has, also
/// on a slow machine: a try is a process. The tests of `case_search` hold what longer searches end at.
#[test]
#[ignore = "`cargo gate-self` runs it"]
fn a_failure_is_made_smaller() {
    let folder = package_beside("tests-smaller", "properties");
    let ran = |only: &str, more: &[&str], expected: &str| {
        let args = [&["--only", only][..], more].concat();
        let expected = format!("{expected}\n1 of 1 test failed, 11 not run\n");
        assert_eq!(tests_of(&folder, &args), gave(1, &expected, ""));
    };
    let expected = "\
test main: a list is empty ... failed at case 2 of 100
    list: [0]
    src/main.hype:109:5: panic: assertion failed
";
    ran("is empty", &[], expected);
    ran("is empty", &["--jobs", "1"], expected);
    // 1 fails by the error of another line.
    let expected = "\
test main: a number is no error ... failed at case 1 of 100
    number: 10
    src/main.hype:146:9: error: it is 10
";
    ran("is no error", &[], expected);
    // Another seed fails in another case, of twice as many.
    let expected = "\
test main: a wait passes ... failed at case 4 of 100 with --seed 1
    is_long: true
    src/main.hype:94:5: panic: assertion failed
";
    ran("a wait", &["--seed", "1", "--times", "2"], expected);
    // One with no cases is printed as it was found.
    let expected = "\
test main: a throw is the same in each run ... failed
    src/main.hype:104:5: panic: assertion `left == right` failed
      left:  16028005419543033415
      right: 0
";
    ran("a throw", &[], expected);
}

/// What is written goes to a file, so a device or a pipe there stays, also at the end of a link.
#[cfg(unix)]
#[test]
#[ignore = "`cargo gate-self` runs it"]
fn a_pipe_is_no_place_for_an_executable() {
    use std::os::unix::fs::{FileTypeExt, symlink};
    let files: [(&str, &[u8]); 2] = [
        ("package.hon", b"Package(name: \"t.app\")\n"),
        ("src/main.hype", b"fn main() { }\n"),
    ];
    let root = SCRATCH.folder("run/pipe", &files);
    let made = ended(Command::new("mkfifo").arg("pipe"), &root);
    assert_eq!(made, printed(""));
    symlink("pipe", root.join("link")).unwrap();
    for name in ["pipe", "link"] {
        let error = format!("{name}: error: is no file\n");
        assert_eq!(
            hype(&root, &["build", "--output", name]),
            gave(1, "", &error)
        );
    }
    let pipe = fs::symlink_metadata(root.join("pipe")).unwrap();
    assert!(pipe.file_type().is_fifo());
    assert!(
        fs::symlink_metadata(root.join("link"))
            .unwrap()
            .is_symlink()
    );
}

/// A test whose executable is gone when it is looked for which of its cases failed is told with what it wrote.
#[test]
#[ignore = "`cargo gate-self` runs it"]
fn a_failure_is_told_where_its_case_is_not_found() {
    const LEAVES: &str = r#"//- package.hon
Package(
    name: "mona.leaves"
)
//- src/main.hype
use std.env.Env
use std.fs.Fs

@cases(2)
test "leaves" fn{Env, Fs}(a: u8) {
    let args = Env.args() catch _ { panic("no arguments") }
    Fs.rename(args[0], "gone") catch _ { panic("not moved") }
    panic("with no executable")
}
"#;
    let folder = Program::of_case("leaves", "leaves", LEAVES).folder();
    let expected = "\
test main: leaves ... failed
    src/main.hype:8:5: panic: with no executable
    which case it is was not found: no such file or folder

1 of 1 test failed
";
    assert_eq!(tests_of(&folder, &[]), gave(1, expected, ""));
    assert!(folder.join("gone").exists());
}

/// The executable runs the cases it is asked for, and prints the values of one that runs alone.
#[test]
#[ignore = "`cargo gate-self` runs it"]
fn a_case_of_a_test_runs_alone() {
    let folder = package_beside("tests-cases", "properties");
    assert_eq!(
        tests_of(&folder, &["--only", "is itself"]),
        gave(
            0,
            "test main: an order is itself ... ok\n\n1 test passed, 11 not run\n",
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
        "src/main.hype:59:5: panic: assertion `left == right` failed\n  \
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
    let given = |place: &str, values: &[u64], own: &[u64]| {
        let count = [values.len() as u64];
        let words = count.iter().chain(values).chain(own);
        let bytes: Vec<u8> = words.flat_map(|word| word.to_le_bytes()).collect();
        fed(
            Command::new(&program).args([place, "numbers"]),
            &folder,
            &bytes,
        )
    };
    let place = "main: a number at a place picked in the list is below 1000";
    assert_eq!(given(place, &[], &[]), printed("list: []\n"));
    assert_eq!(given(place, &[1], &[]), printed("list: [0]\nat 0\n"));
    // One that zeros never end is ended, at the same place for its values and for what it asks for itself.
    let ran = given("main: a die is a 5 in the end", &[], &[]);
    assert_eq!(
        (ran.end, ran.stdout.as_str()),
        (End::Status(101), "65536 throws\n")
    );
    let made = given("main: a made die is a 5 in the end", &[], &[]);
    assert_eq!((made.end, made.stdout.as_str()), (End::Status(101), ""));
    let told =
        ": panic: a case asks for more than 65536 numbers: zeros have to make one that ends\n";
    assert!(ran.stderr.ends_with(told), "{}", ran.stderr);
    assert_eq!(ran.stderr, made.stderr);
}

const BENCHED: &str = r#"//- package.hon
Package(
    name: "mona.benched"
)
//- src/main.hype
use core.build.{bench, test}
use std.bench.Bench

bench "a block" fn(heap: Heap, bench: Bench) {
    bench.move().run(|| Vec.filled(heap, 9, 0_u8)).drop()
}

bench "fails" fn(bench: Bench) { fail 7_i64 }

bench "times nothing" fn(bench: Bench) { }

@when(bench)
bench "is there" fn(bench: Bench) { }

@when(test)
bench "is not there" fn(bench: Bench) { }

test "is no bench" fn() { }
"#;

/// The ten turns of a bench that passes take 2 s, so one turn of it runs here, by the executable.
#[test]
#[ignore = "`cargo gate-self` runs it"]
fn the_benches_of_a_package_are_run_and_an_older_build_is_held_to_be_one() {
    let program = Program::of_case("benches", "benched", BENCHED);
    let folder = program.folder();
    let above = folder.parent().unwrap();
    let nothing =
        "    it has timed nothing: neither `run` nor `run_on` of its `Bench` was called\n";
    let expected =
        format!("bench main: times nothing ... failed\n{nothing}\n1 of 1 bench failed\n");
    let only = |text| ["bench", "benched", "--only", text];
    assert_eq!(hype(above, &only("times")), gave(1, &expected, ""));
    let expected =
        "bench main: fails ... failed\n    src/main.hype:8:34: error: 7\n\n1 of 1 bench failed\n";
    assert_eq!(hype(above, &only("fail")), gave(1, expected, ""));
    let no_name = "error: no bench's name holds `is not`\n";
    assert_eq!(hype(above, &only("is not")), gave(1, "", no_name));

    let built = format!(
        "benched/build/{}/{}",
        *HOST,
        executable_name("mona.benched.bench", *HOST)
    );
    let executable = above.join(&built);
    let run = |args: &[&str]| ended(Command::new(&executable).args(args), &folder);
    let names = "\0main: a block\n\0main: fails\n\0main: times nothing\n\0main: is there\n";
    assert_eq!(run(&[]), printed(names));
    assert_eq!(
        run(&["main: a"]),
        gave(1, "", "error: no bench `main: a`\n")
    );
    let turn = run(&["main: a block"]);
    assert_eq!((turn.end, turn.stderr.as_str()), (End::Status(0), ""));
    let line = turn.stdout.strip_prefix('\0').unwrap();
    let [call_ns, allocations, calls] = line.trim_end().split(' ').collect::<Vec<_>>()[..] else {
        panic!("{line:?} has three numbers");
    };
    assert!(call_ns.parse::<f64>().unwrap() > 0.0, "{line:?}");
    assert_eq!(allocations, calls);

    let against = |older| hype(above, &["bench", "benched", "--against", older]);
    let is_new =
        ": error: this run writes the file: a copy under another name stays the older build\n";
    assert_eq!(against(&built), gave(1, "", &format!("{built}{is_new}")));
    let older = COMPILER.to_str().unwrap();
    let no_names =
        ": error: this tells no benches: `hype bench` of the older code builds one that does\n";
    // A path is told with `/` on every system.
    let told = older.replace('\\', "/");
    assert_eq!(against(older), gave(1, "", &format!("{told}{no_names}")));
}

#[test]
#[ignore = "`cargo gate-self` runs it"]
fn a_package_with_no_tests_passes() {
    let passed = gave(0, "0 tests passed\n", "");
    // It has no `main` either.
    let folder = SCRATCH.folder(
        "no-tests/lib",
        &[
            ("package.hon", b"Package(name: \"mona.lib\")"),
            ("src/lib.hype", b"export fn one() -> i32 { 1 }\n"),
        ],
    );
    assert_eq!(tests_of(&folder, &[]), passed);
    assert_eq!(hype(&folder, &["bench"]), printed("0 benches\n"));
    assert!(!folder.join("build").exists());
}

/// A manifest with an error has no name to call the executable by, in a package alone and in one member of several.
#[test]
#[ignore = "`cargo gate-self` runs it"]
fn a_wrong_manifest_is_told_as_a_check_tells_it() {
    let folder = SCRATCH.folder(
        "wrong-manifest",
        &[
            (
                "workspace.hon",
                b"Workspace(members: (a: \"a\", b: \"b\"))\n",
            ),
            ("a/package.hon", b"Package(name: \"mona.a\")\n"),
            ("a/src/a.hype", b"export fn one() -> i32 { 1 }\n"),
            ("b/package.hon", b"Package(name: \"mona.b\", size: 1)\n"),
            ("b/src/b.hype", b"export fn two() -> i32 { 2 }\n"),
        ],
    );
    for (at, shown) in [(".", "b/package.hon"), ("b", "package.hon")] {
        let told = format!(
            "{shown}:1:25: error: there is no field of this name\nPackage(name: \"mona.b\", size: 1)\n                        ^^^^\n"
        );
        for command in ["check", "test", "bench"] {
            assert_eq!(hype(&folder.join(at), &[command]), gave(1, "", &told));
        }
    }
}

/// `test` holds in what `hype test` builds, a dependency's code included, and in no other program. A
/// test whose condition does not hold there is none.
#[test]
#[ignore = "`cargo gate-self` runs it"]
fn a_condition_knows_whether_the_tests_are_built() {
    const MAIN: &str = r#"use core.build.test
use lib.kind.kind
use std.out.Out

comptime ROWS: i32 = comptime if test { 7 } else { 1 }

@when(test)
fn fixture() -> i32 { ROWS }

fn main{Out}() { Out.print("${kind()} ${ROWS}") }

test "is built" fn() {
    assert(fixture() == 7)
    assert(kind() == "tests")
}

@when(!test)
test "is never there" fn() { }
"#;
    const KIND: &str = "\
use core.build.test

export fn kind() -> &Str { comptime if test { \"tests\" } else { \"program\" } }
";
    let folder = SCRATCH.folder(
        "tests-when/app",
        &[
            (
                "package.hon",
                with_root(
                    "Package(name: \"mona.app\", \
                     dependencies: (std: Compiler, lib: Path(\"lib\")))",
                )
                .as_bytes(),
            ),
            ("src/main.hype", MAIN.as_bytes()),
            ("lib/package.hon", b"Package(name: \"mona.lib\")"),
            ("lib/src/kind.hype", KIND.as_bytes()),
        ],
    );
    assert_eq!(hype(&folder, &["run"]), printed("program 1\n"));
    assert_eq!(
        tests_of(&folder, &[]),
        printed("test main: is built ... ok\n\n1 test passed\n")
    );
}

/// What a pipeline is made of lies in the executable, once for all the arguments that are the same, whatever the compiler kept of the
/// package that declares it.
#[test]
#[ignore = "`cargo gate-self` runs it"]
fn a_program_holds_the_shaders_that_it_names() {
    const MAIN: &str = r#"use lib.shade.{ComputeShader, Root, plain_of, sized, sized_of}
use std.out.Out

fn show{Out}(shader: ComputeShader<Root>) {
    let forms = shader.forms
    // The first word of SPIR-V, and what a text for Metal includes.
    let is_spirv = !forms.spirv.is_empty() && forms.spirv[0] == 0x0723_0203
    let is_metal = forms.metal.contains("include <metal_stdlib>")
    Out.print("${is_spirv} ${is_metal} ${forms.group}")
}

fn main{Out}() {
    show(plain_of())
    show(sized<1>)
    Out.print("${is_same(sized_of(), sized<5>)} ${is_same(sized_of(), sized<6>)}")
}

fn is_same(a: ComputeShader<Root>, b: ComputeShader<Root>) -> bool {
    a.forms.spirv == b.forms.spirv && a.forms.metal == b.forms.metal
}

test "has its group" fn() { assert(sized<7>.forms.group == [9, 1, 1]) }
"#;
    const SHADE: &str = "\
use core.panic.test_assert

@lang(gpu_compute)
export struct Compute { export group: Array<u32, 3> }
@lang(gpu_shader_forms)
export struct ShaderForms { export spirv: &[u32], export metal: &Str, export group: Array<u32, 3>, export checks: &[&Str], export item_size_max: u32 }
@lang(gpu_compute_shader)
export struct ComputeShader<R, F = ()> { export forms: &ShaderForms, export fixed: Array<u32, 16> }
impl<R, F> Copy for ComputeShader<R, F> { }

@derive(Copy)
export struct Root { export x: u32 }

export trait Twice { gpu fn twice(self: Self) -> Self }
impl Twice for u32 { gpu fn twice(self: Self) -> u32 { self * 2 } }

gpu fn within<T: Twice + Copy>(x: T) -> T { x.twice().twice() }

@Compute(group: [7, 2, 1])
gpu fn plain(root: Root) { test_assert(within(root.x) > 0) }

@Compute(group: [SIDE, 1, 1])
export gpu fn sized<N: u32>(root: Root) { let sum = within(root.x) + N }

comptime SIDE = 9_u32

export fn plain_of() -> ComputeShader<Root> { plain }
export fn sized_of() -> ComputeShader<Root> { sized<5> }
";
    let folder = SCRATCH.folder(
        "tests-shaders/app",
        &[
            (
                "package.hon",
                with_root(
                    "Package(name: \"mona.app\", \
                     dependencies: (std: Compiler, lib: Path(\"lib\")), \
                     allow_unsafe: [\"mona.lib\"])",
                )
                .as_bytes(),
            ),
            ("src/main.hype", MAIN.as_bytes()),
            (
                "lib/package.hon",
                b"Package(name: \"mona.lib\", has_unsafe: true)",
            ),
            ("lib/src/shade.hype", SHADE.as_bytes()),
        ],
    );
    let form = if OS == "macos" {
        "false true"
    } else {
        "true false"
    };
    let shown = &format!("{form} [7, 2, 1]\n{form} [9, 1, 1]\ntrue false\n");
    assert_eq!(hype(&folder, &["run"]), printed(shown));
    let changed = MAIN.replace("sized<1>", "sized<2>");
    fs::write(folder.join("src/main.hype"), changed).unwrap();
    assert_eq!(hype(&folder, &["run"]), printed(shown));
    assert_eq!(
        tests_of(&folder, &[]),
        printed("test main: has its group ... ok\n\n1 test passed\n")
    );
    for (target, is_metal) in [("aarch64-macos", true), ("x86_64-linux", false)] {
        let args = ["build", "--target", target, "--output", target];
        assert_eq!(hype(&folder, &args), printed(""), "{target}");
        let built = fs::read(folder.join(target)).unwrap();
        let text = b"kernel void main0(";
        let holds = built.windows(text.len()).any(|found| found == text);
        assert_eq!(holds, is_metal, "{target}");
    }
}

/// `test_assert` is `assert` in what `hype test` builds, a dependency and a `comptime` value included, and nothing in any
/// other program.
#[test]
#[ignore = "`cargo gate-self` runs it"]
fn the_tests_alone_hold_a_test_assert() {
    const MAIN: &str = r#"use core.panic.test_assert
use lib.half.half
use std.out.Out

@panics_at_caller
fn narrow(count: i32) -> i32 {
    test_assert(count < 10)
    count
}

fn main{Out}() { Out.print("${half(3)} ${narrow(11)}") }

test "is even" fn() { assert(half(4) == 2) }
test "is odd" fn() { half(3).drop() }
test "is wide" fn() { narrow(11).drop() }
"#;
    const HALF: &str = "\
use core.panic.test_assert

export fn half(count: i32) -> i32 {
    test_assert(count % 2 == 0)
    count / 2
}
";
    let folder = SCRATCH.folder(
        "tests-alone/app",
        &[
            (
                "package.hon",
                with_root(
                    "Package(name: \"mona.app\", \
                     dependencies: (std: Compiler, lib: Path(\"lib\")))",
                )
                .as_bytes(),
            ),
            ("src/main.hype", MAIN.as_bytes()),
            ("lib/package.hon", b"Package(name: \"mona.lib\")"),
            ("lib/src/half.hype", HALF.as_bytes()),
        ],
    );
    assert_eq!(hype(&folder, &["run"]), printed("1 11\n"));
    let told = "\
test main: is even ... ok
test main: is odd ... failed
    mona.lib/src/half.hype:4:5: panic: assertion `left == right` failed
      left:  1
      right: 0
test main: is wide ... failed
    src/main.hype:15:23: panic: assertion `left < right` failed
      left:  11
      right: 10

2 of 3 tests failed
";
    assert_eq!(tests_of(&folder, &[]), gave(1, told, ""));

    // What is computed as a program is built is held where that is of the tests.
    fs::write(
        folder.join("src/main.hype"),
        "use lib.half.half
use std.out.Out

comptime HALF: i32 = half(5)

fn main{Out}() { Out.print(\"${HALF}\") }

test \"is half\" fn() { assert(HALF == 2) }
",
    )
    .unwrap();
    assert_eq!(hype(&folder, &["run"]), printed("2\n"));
    let told = "\
src/main.hype:4:10: error: computing `HALF` panicked: assertion `left == right` failed, left:  1, right: 0
comptime HALF: i32 = half(5)
         ^^^^
lib/src/half.hype:4:5: note: panicked here
    test_assert(count % 2 == 0)
    ^^^^^^^^^^^^^^^^^^^^^^^^^^^
";
    assert_eq!(tests_of(&folder, &[]), gave(1, "", told));
}

#[test]
#[ignore = "`cargo gate-self` runs it"]
fn a_workspace_runs_its_program_and_the_tests_of_its_members() {
    let root = workspace("run/members");
    // The tests of one package are named as they are alone; of several, by its name too.
    assert_eq!(
        tests_of(&root, &["app"]),
        printed("test main: runs ... ok\n\n1 test passed\n")
    );
    assert_eq!(
        tests_of(&root, &[]),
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
        tests_of(&root, &["--only", "mona.lib/"]),
        printed("test mona.lib/number: counts ... ok\n\n1 test passed, 1 not run\n")
    );

    // The executable is asked by the name that a test has in its package, whatever the run is of.
    let tests = root
        .join("build")
        .join(*HOST)
        .join(executable_name("mona.app.test", *HOST));
    let ran = ended(Command::new(tests).arg("main: runs"), &root);
    assert_eq!(ran, printed(""));

    // Its numbers are its own too, so it fails in one case. That has nothing less in it to find, for which a busy machine has no time.
    let app = root.join("app/src/main.hype");
    let code = fs::read_to_string(&app).unwrap();
    let failing = "\n@cases(100)\ntest \"not all\" fn(a: bool, b: bool, c: bool, d: bool) {\n    \
                   assert(!(a && b && c && d))\n}\n";
    fs::write(&app, format!("{code}{failing}")).unwrap();
    let [alone, among] = [(".", "mona.app/"), ("app", "")].map(|(folder, package)| {
        let run = tests_of(&root, &[folder, "--only", "not all"]);
        assert_eq!(run.end, End::Status(1));
        run.stdout
            .lines()
            .take(3)
            .collect::<Vec<_>>()
            .join("\n")
            .replace(&format!("test {package}main"), "test main")
            .replace("mona.app/src", "src")
    });
    assert_eq!(alone, among);
    assert!(
        alone.starts_with("test main: not all ... failed at case "),
        "{alone}"
    );
    assert!(alone.ends_with("\n    a: true\n    b: true"), "{alone}");
    fs::write(&app, code).unwrap();

    // An older build is of one package.
    for file in ["app/src/main.hype", "libs/lib/src/number.hype"] {
        let code = fs::read_to_string(root.join(file)).unwrap();
        let bench = "\nbench \"a\" fn(bench: Bench) { }\n";
        fs::write(
            root.join(file),
            format!("use std.bench.Bench\n{code}{bench}"),
        )
        .unwrap();
    }
    let several = "error: `--against` takes an older build of one package, and several have benches: \
                   `app`, `libs/lib`\n";
    assert_eq!(
        hype(&root, &["bench", "--against", "old"]),
        gave(1, "", several)
    );

    // Two programs: `run` is told which.
    let several = "workspace.hon: error: several members have a program: `app`, `tool`: the \
                   command takes the folder of one\n";
    assert_eq!(hype(&root, &["run"]), gave(1, "", several));
    assert_eq!(hype(&root, &["run", "tool"]), gave(2, "", ""));
    fs::write(
        root.join("workspace.hon"),
        with_root("Workspace(members: (lib: \"libs/lib\"))\n"),
    )
    .unwrap();
    let none = "workspace.hon: error: no member has a `src/main.hype`\n";
    assert_eq!(hype(&root, &["run"]), gave(1, "", none));
}

/// What several packages run is built once, also where one loads a library, for which the threads of `std` are others.
#[test]
#[ignore = "`cargo gate-self` runs it"]
fn the_tests_of_a_package_are_built_the_same_alone_and_beside_others() {
    const APART: &str = r#"use core.sync.Atomic
use std.threads.Threads

test "adds" fn{Threads}(heap: Heap) {
    let sum = Atomic.new(0_u64)
    Threads.run(4, |nth| sum.add(u64.from(nth)).drop())
    assert(sum.load() == 6)
}
"#;
    let library = if cfg!(windows) {
        "\"msvcrt.dll\" "
    } else if cfg!(target_os = "linux") {
        "\"libc.so.6\" "
    } else {
        ""
    };
    let loads = format!(
        "{APART}\nunsafe extern {library}fn abs(number: i32) -> i32\n\n\
         test \"asks a library\" fn() {{ assert(unsafe {{ abs(-7) }} == 7) }}\n"
    );
    let members = ["loads", "apart", "loads_too"];
    let root = SCRATCH.folder("run/shared/workspace", &[]);
    let allowed = members.map(|name| format!("\"mona.{name}\"")).join(", ");
    let file = format!(
        "Workspace(members: (loads: \"loads\", apart: \"apart\", loads_too: \"loads_too\"), \
         allow_unsafe: [{allowed}])\n"
    );
    fs::write(root.join("workspace.hon"), with_root(&file)).unwrap();
    for name in members {
        let folder = root.join(name);
        fs::create_dir_all(folder.join("src")).unwrap();
        let (word, code) = if name == "apart" {
            ("", APART)
        } else {
            (", has_unsafe: true", &*loads)
        };
        let package = format!("Package(name: \"mona.{name}\"{word})\n");
        fs::write(folder.join("package.hon"), package).unwrap();
        fs::write(folder.join("src/number.hype"), code).unwrap();
    }
    let built = |name: &str| {
        let file = executable_name(&format!("mona.{name}.test"), *HOST);
        fs::read(root.join("build").join(*HOST).join(file)).unwrap()
    };
    let run = tests_of(&root, &[]);
    assert!(run.stdout.ends_with("\n5 tests passed\n"), "{run:?}");
    let beside = members.map(built);
    // The names in it are those of the whole workspace, so that is what is asked for one package.
    for (name, beside) in members.into_iter().zip(beside) {
        let only = format!("mona.{name}/");
        let run = tests_of(&root, &["--only", &only]);
        assert_eq!(run.end, End::Status(0), "{name}");
        assert!(built(name) == beside, "{name}");
    }
}

/// It has this program's three streams, what follows `--`, and its status is the command's.
#[test]
#[ignore = "`cargo gate-self` runs it"]
fn a_program_is_built_and_run() {
    const PROGRAM: &str = r#"//- package.hon
Package(
    name: "corpus.program",
    dependencies: (std: Compiler),
    executable: "greet",
    has_unsafe: true
)
//- src/main.hype
use std.env.Env
use std.input.In
use std.out.Out
use core.ptr.dangling

fn main{Env, In, Out}(heap: Heap) -> u8 {
    let args = Env.args() catch _ { panic("not UTF-8") }
    for arg in &args[1..args.len()] {
        if *arg == "crash" {
            unsafe { dangling<u64>().write(1) }
        }
        Out.print("[${*arg}]")
    }
    let input = In.read_text(heap) catch _ { panic("not read") }
    Out.write_error(input.as_str().as_bytes()).drop()
    3
}

test "passes" fn() { }
"#;
    let Program { above, name } = Program::of_case("run/program", "program", PROGRAM);
    let build = above.join(&name).join("build");
    let run = |args: &[&str]| {
        if build.exists() {
            remove_folder(&build);
        }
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
        tests_of(&above, &[&name]),
        printed("test main: passes ... ok\n\n1 test passed\n")
    );
    let mut built: Vec<String> = fs::read_dir(build.join(*HOST))
        .unwrap()
        .map(|file| file.unwrap().path())
        .map(|file| file.file_name().unwrap().to_str().unwrap().to_owned())
        // Each has its debug file beside it.
        .filter(|name| {
            ![".pdb", ".debug", ".dSYM"]
                .iter()
                .any(|end| name.ends_with(end))
        })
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

/// Nobody could read the file, so it is told where it would be written.
#[test]
#[ignore = "`cargo gate-self` runs it"]
fn a_type_that_writes_what_it_does_not_tell_is_a_panic() {
    let program = Program::of_case("self/mistold", "mistold", MISTOLD);
    let kind = "a type tells by its `shape` that it is a map, and writes a text\n";
    let left_out = "a type leaves out a value\n";
    for (nth, told) in [
        kind,
        left_out,
        "a type says that a value has 4 parts, and writes 2\n",
        "a type writes a value where a part or an end has to come\n",
        "in a map each key comes before its value\n",
        "a type says that a value has 3 parts, and writes 2\n",
        "a type says that a value has 2 parts, and writes 3\n",
        left_out,
        "a type starts a value that it does not end\n",
    ]
    .iter()
    .enumerate()
    {
        let nth = (nth + 1).to_string();
        let run = hype(&program.above, &["run", &program.name, "--", &nth]);
        assert_eq!((run.end, &*run.stdout), (End::Status(101), ""), "{nth}");
        assert!(run.stderr.ends_with(told), "{nth}: {}", run.stderr);
    }
    let run = hype(&program.above, &["run", &program.name, "--", "0"]);
    assert_eq!(run, gave(0, "", ""));
}
