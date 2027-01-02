//! What the compiler in Hype keeps of what it made changes nothing that it builds or tells.

use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::LazyLock;
#[cfg(unix)]
use std::thread;

use harness::metrics::told::Told;
use harness::{Fixture, Mutator, Suite, remove_folder, repository, side_by_side};

use crate::SCRATCH;
use crate::beside::workspace;
use crate::changed::is_tested;
use crate::compared::first_difference;
use crate::compiler::{COMPILER, hype};
use crate::host::{HOST, executable_name};
use crate::lsp::{Server, asked, changed, opened, opened_as, real, told, uri, written};
use crate::program::Program;
use crate::run::{CACHE, End, Run, ended, gave, printed};

/// A folder in which a compiler keeps what it makes.
pub(crate) struct Cache(PathBuf);

/// The trees of the library, as the compiler keeps them in [`CACHE`].
static TREES: LazyLock<Vec<PathBuf>> = LazyLock::new(|| {
    let root = SCRATCH.folder(
        "self/trees",
        &[
            (
                "package.hon",
                b"Package(name: \"t.a\", dependencies: (std: Compiler))\n",
            ),
            ("src/main.hype", b"fn main() { }\n"),
        ],
    );
    let run = hype(&root, &["check", "--dump", "mir"]);
    assert_eq!(run.end, End::Status(0), "{run:?}");
    let trees = Cache(CACHE.clone()).trees();
    assert_eq!(trees.len(), 2, "those of `core` and those of `std`");
    trees
});

/// Has the cache at `folder`, which a test has for itself, hold the trees of the library, which are 8 MB and would be written
/// by each such test.
pub(crate) fn give_trees(folder: &Path) {
    let to = folder.join("made/trees");
    fs::create_dir_all(&to).unwrap();
    for tree in &*TREES {
        fs::hard_link(tree, to.join(tree.file_name().unwrap())).unwrap();
    }
}

impl Cache {
    /// One that holds nothing but the trees of the library.
    fn empty(name: &str) -> Self {
        let folder = SCRATCH.folder(name, &[]);
        give_trees(&folder);
        Self(folder)
    }

    /// One in which nothing is kept.
    pub(crate) fn of_nothing(name: &str) -> Self {
        let cache = Self(SCRATCH.folder(name, &[]));
        assert_eq!(cache.run(&cache.0, &["cache", "--limit", "0"]), printed(""));
        cache
    }

    pub(crate) fn run(&self, folder: &Path, args: &[&str]) -> Run {
        let mut command = Command::new(&*COMPILER);
        ended(command.args(args).env("HYPE_CACHE", &self.0), folder)
    }

    /// The records of packages.
    fn packages(&self) -> Vec<PathBuf> {
        self.entries("packages")
    }

    /// The trees of `core` and those of `std`, as far as they are kept.
    fn trees(&self) -> Vec<PathBuf> {
        self.entries("trees")
    }

    fn entries(&self, kind: &str) -> Vec<PathBuf> {
        let entries = fs::read_dir(self.0.join("made").join(kind)).unwrap();
        entries.map(|entry| entry.unwrap().path()).collect()
    }
}

/// What a build tells, and what it writes to `output` and beside it, with what is kept in `cache`.
fn built(
    cache: &Cache,
    folder: &Path,
    package: &str,
    output: &Path,
) -> (Run, Option<Vec<u8>>, Option<Vec<u8>>) {
    // Where a build fails, what one before it wrote is no answer of its own.
    let is_old = output.exists();
    let run = cache.run(
        folder,
        &["build", "--output", output.to_str().unwrap(), package],
    );
    if run.end != End::Status(0) {
        assert_eq!(output.exists(), is_old, "{run:?}");
        return (run, None, None);
    }
    let debug = if cfg!(windows) {
        output.with_extension("pdb")
    } else {
        PathBuf::from(format!("{}.debug", output.display()))
    };
    (run, fs::read(output).ok(), fs::read(debug).ok())
}

/// Every record is there, none is, and each alone is missing: what a program is made of is taken in the same order.
#[test]
#[ignore = "`cargo gate-self` runs it"]
fn an_executable_is_the_same_whatever_is_kept() {
    let programs = ["tour", "echo", "server"];
    let wrong = side_by_side(&programs, |_, &program| {
        let place = format!("self/kept/{program}");
        let output = SCRATCH.folder(&place, &[]).join("program.exe");
        let package = format!("examples/{program}");
        let nothing = Cache::of_nothing(&format!("{place}/nothing"));
        let expected = built(&nothing, &repository(), &package, &output);
        assert!(expected.1.is_some(), "{:?}", expected.0);
        assert!(!nothing.0.join("made/packages").exists());

        let cache = Cache::empty(&format!("{place}/all"));
        let again = |what: &str| {
            fs::remove_file(&output).unwrap();
            let is_same = built(&cache, &repository(), &package, &output) == expected;
            if is_same {
                String::new()
            } else {
                format!("{program}: {what}\n")
            }
        };
        let mut wrong = again("nothing is kept yet");
        wrong += &again("all is kept");
        let packages = cache.packages();
        assert!(!packages.is_empty());
        for package in packages {
            fs::remove_file(&package).unwrap();
            wrong += &again(&format!("{} is not kept", package.display()));
            assert!(package.exists(), "it is made anew");
        }
        wrong
    });
    assert_eq!(wrong.concat(), "");
}

/// A check asks for the trees of the library only where it has to look at the program, one that tells a form of it takes
/// those and nothing else, and a build of them is that of the texts.
#[test]
#[ignore = "`cargo gate-self` runs it"]
fn the_trees_of_the_library_are_taken_where_they_are_needed() {
    let root = SCRATCH.folder(
        "self/kept/trees",
        &[
            (
                "package.hon",
                b"Package(name: \"t.a\", dependencies: (std: Compiler))\n",
            ),
            (
                "src/main.hype",
                b"use std.out.Out\nfn main{Out}() { Out.print(\"${7_u8}\") }\n",
            ),
        ],
    );
    let cache = Cache(SCRATCH.folder("self/kept/trees_kept", &[]));
    let form = cache.run(&root, &["check", "--dump", "mir"]);
    assert_eq!(form.end, End::Status(0), "{form:?}");
    let trees = cache.trees();
    assert_eq!(trees.len(), 2, "those of `core` and those of `std`");
    assert!(!cache.0.join("made/packages").exists());
    assert_eq!(cache.run(&root, &["check", "--dump", "mir"]), form);

    assert_eq!(cache.run(&root, &["check"]), printed(""));
    assert!(!cache.packages().is_empty());
    let whole = fs::read(&trees[0]).unwrap();
    for wrong in [&whole[..whole.len() / 2], b""] {
        fs::write(&trees[0], wrong).unwrap();
        assert_eq!(cache.run(&root, &["check"]), printed(""));
        assert_eq!(
            fs::read(&trees[0]).unwrap(),
            wrong,
            "it is right as is known"
        );
        assert_eq!(cache.run(&root, &["check", "--dump", "mir"]), form);
        assert!(fs::read(&trees[0]).unwrap() == whole);
    }

    let output = root.join("program.exe");
    let nothing = Cache::of_nothing("self/kept/trees_nothing");
    let expected = built(&nothing, &root, ".", &output);
    assert!(expected.1.is_some(), "{:?}", expected.0);
    assert!(!nothing.0.join("made/trees").exists());
    fs::remove_file(&output).unwrap();
    let is_same = built(&cache, &root, ".", &output) == expected;
    assert!(is_same, "the trees give another program");
}

/// Changed copies of the cases with several packages, each built after another in one cache and to one place: what is
/// kept of one is not taken for the next.
#[test]
#[ignore = "`cargo gate-self` runs it"]
fn a_changed_package_is_built_as_with_nothing_kept() {
    const CHANGES: usize = 12;

    let nothing = Cache::of_nothing("self/kept/nothing");
    let mut written = Vec::new();
    for suite in [Suite::Check, Suite::Run] {
        for path in suite.corpus().cases() {
            let name = String::from(path.file_stem().unwrap().to_str().unwrap());
            let text = fs::read_to_string(&path).unwrap();
            let case = Fixture::parse(&name, &text);
            let manifests = case
                .files()
                .iter()
                .filter(|(path, _)| path.ends_with("package.hon"));
            if manifests.count() > 1 {
                written.push((format!("{}_{name}", suite.name()), text));
            }
        }
    }
    assert!(written.len() > 20, "{}", written.len());
    let results = side_by_side(&written, |_, (name, text)| {
        let case = Fixture::parse(name, text);
        let changeable = case.changeable();
        let cache = Cache::empty(&format!("self/kept/caches/{name}"));
        let outputs = SCRATCH.folder(&format!("self/kept/outputs/{name}"), &[]);
        let mut mutator = Mutator::of(name);
        let mut wrong = String::new();
        let mut built_count = 0;
        for nth in 0..=CHANGES {
            let file = changeable[nth % changeable.len()];
            let mut text = String::from(case.files()[file].1);
            match nth {
                0 => {}
                _ if nth % 3 == 0 => mutator.edit_line(&mut text),
                _ => mutator.replace_word(&mut text),
            }
            // Each is drawn, so one is the same whichever are tested.
            if nth != 0 && !is_tested(&format!("{name}_{nth}")) {
                continue;
            }
            let program =
                Program::of_fixture("self/kept/changed", name, &case.with_text(file, &text));
            let given = built(&cache, &program.above, name, &outputs.join("kept.exe"));
            // The name of its file is in an executable of Windows.
            let output = SCRATCH
                .folder(&format!("self/kept/anew/{name}"), &[])
                .join("kept.exe");
            let expected = built(&nothing, &program.above, name, &output);
            built_count += usize::from(expected.1.is_some());
            if given != expected {
                let said = first_difference(given.0, expected.0);
                wrong.extend([name, ", change ", &nth.to_string(), ": ", &said, "\n"]);
            }
        }
        (wrong, built_count)
    });
    let built_count: usize = results.iter().map(|(_, count)| count).sum();
    assert!(built_count > 20, "{built_count} are built");
    let wrong: String = results.into_iter().map(|(wrong, _)| wrong).collect();
    assert_eq!(wrong, "");
}

#[test]
#[ignore = "`cargo gate-self` runs it"]
fn a_program_is_written_again_only_where_it_is_another() {
    let root = workspace("self/kept/again");
    let cache = Cache::empty("self/kept/again/cache");
    let build = |of: &str| cache.run(&root, &["build", of]);
    let output = Program {
        above: root.clone(),
        name: String::from("app"),
    };
    let output = root
        .join("build")
        .join(*HOST)
        .join(output.executable(*HOST).file_name().unwrap());
    let written = || fs::metadata(&output).unwrap().modified().unwrap();
    assert_eq!(build("app"), printed(""));
    let bytes = fs::read(&output).unwrap();
    let first = written();
    assert_eq!(build("app"), printed(""));
    assert_eq!(written(), first);
    assert_eq!(cache.run(&root, &["run", "app"]), gave(1, "", ""));
    assert_eq!(written(), first);

    // One that is held to the compiler's rules is made, and is the same.
    assert_eq!(cache.run(&root, &["build", "--verify", "app"]), printed(""));
    assert_ne!(written(), first);
    assert_eq!(fs::read(&output).unwrap(), bytes);

    // Another file is there, or none.
    fs::write(&output, b"changed").unwrap();
    assert_eq!(build("app"), printed(""));
    assert_eq!(fs::read(&output).unwrap(), bytes);
    fs::remove_file(&output).unwrap();
    assert_eq!(build("app"), printed(""));
    assert_eq!(fs::read(&output).unwrap(), bytes);

    // What it depends on is another.
    let number = root.join("libs/lib/src/number.hype");
    let text = fs::read_to_string(&number).unwrap();
    fs::write(&number, text.replace("    1\n", "    7\n")).unwrap();
    assert_eq!(cache.run(&root, &["run", "app"]), gave(7, "", ""));
    fs::write(&number, &text).unwrap();
    assert_eq!(cache.run(&root, &["run", "app"]), gave(1, "", ""));

    // What is told is told each time.
    let main = root.join("app/src/main.hype");
    let app = fs::read_to_string(&main).unwrap();
    fs::write(&main, format!("use lib.number\n{app}")).unwrap();
    let told = cache.run(&root, &["check", "app"]);
    assert!(told.stderr.contains(": warning: "), "{}", told.stderr);
    for command in ["check", "build", "build"] {
        assert_eq!(cache.run(&root, &[command, "app"]), told);
    }
    fs::write(&main, app.replace("one()", "two()")).unwrap();
    let told = cache.run(&root, &["check", "app"]);
    assert!(told.stderr.contains(": error: "), "{}", told.stderr);
    for command in ["check", "build", "build"] {
        assert_eq!(cache.run(&root, &[command, "app"]), told);
    }
    fs::write(&main, app).unwrap();
    assert_eq!(cache.run(&root, &["check", "app"]), printed(""));
}

/// What a dependency embeds is known by its bytes, which the body that is kept does not hold: these are no text.
#[test]
#[ignore = "`cargo gate-self` runs it"]
fn a_file_that_is_embedded_is_of_its_package() {
    let root = SCRATCH.folder(
        "self/kept/assets",
        &[
            (
                "app/package.hon",
                b"Package(name: \"mona.app\", dependencies: (std: Compiler, look: Path(\"../look\")))\n",
            ),
            (
                "app/src/main.hype",
                b"use look.look\nuse std.out.Out\n\
                  fn main{Out}() { Out.print(\"${look.raw()[3]} ${look.raw_of(1_u8)[3]} ${look.RAW[3]}\") }\n",
            ),
            ("look/package.hon", b"Package(name: \"mona.look\")\n"),
            (
                "look/src/look.hype",
                b"use core.embed.embed_bytes\n\
                  export comptime RAW: &[u8] = embed_bytes<\"raw.bin\">()\n\
                  export fn raw() -> &[u8] { embed_bytes<\"raw.bin\">() }\n\
                  export fn raw_of<T>(_of: T) -> &[u8] { embed_bytes<\"raw.bin\">() }\n",
            ),
            ("look/assets/raw.bin", b"\xff\xfe\xfd\x07"),
        ],
    );
    let output = root.join("app.exe");
    let cache = Cache::empty("self/kept/assets_kept");
    let nothing = Cache::of_nothing("self/kept/assets_nothing");
    let given = |cache: &Cache| {
        let built = built(cache, &root, "app", &output);
        assert_eq!(built.0, printed(""));
        let run = ended(&mut Command::new(&output), &root);
        (run, built.1)
    };
    for byte in [7, 9, 7] {
        fs::write(root.join("look/assets/raw.bin"), [0xff, 0xfe, 0xfd, byte]).unwrap();
        let expected = given(&nothing);
        assert_eq!(expected.0, printed(&format!("{byte} {byte} {byte}\n")));
        // The second takes what the first kept.
        assert!(given(&cache) == expected, "{byte}");
        assert!(given(&cache) == expected, "{byte}");
    }
    // One fewer, by which the calls are wrong in the package that is kept.
    fs::rename(
        root.join("look/assets/raw.bin"),
        root.join("look/assets/other.bin"),
    )
    .unwrap();
    let run = cache.run(&root, &["check", "app"]);
    assert_eq!(run, nothing.run(&root, &["check", "app"]));
    assert_eq!(run.stderr.matches("\"raw.bin\" is no file").count(), 3);
}

/// By `--verify` each body is checked, so that a build which takes those that are kept is held to one that does not.
#[test]
#[ignore = "`cargo gate-self` runs it"]
fn a_build_that_is_verified_takes_no_body() {
    let root = SCRATCH.folder(
        "self/kept/verified",
        &[
            ("lib/package.hon", b"Package(name: \"t.lib\")"),
            (
                "lib/src/lib.hype",
                b"fn two() -> u8 { 2 }\nexport fn one() -> u8 { comptime TWO: u8 = two()\n TWO }",
            ),
            (
                "app/package.hon",
                b"Package(name: \"t.app\", dependencies: (lib: Path(\"../lib\")))",
            ),
            (
                "app/src/main.hype",
                b"use lib.lib.one\nfn main() { let _ = one() }",
            ),
            ("none/package.hon", b"Package(name: \"t.none\")"),
            ("none/src/main.hype", b"fn main() { }"),
        ],
    );
    let known = |name: &str| {
        let cache = Cache::empty(&format!("self/kept/verified/{name}"));
        // The first build checks the whole of `core`.
        assert_eq!(cache.run(&root, &["build", "none"]), printed(""));
        cache
    };
    let made = |cache: &Cache, args: &[&str]| {
        let run = cache.run(&root, &[&["build", "app", "--metrics"], args].concat());
        assert_eq!(run.end, End::Status(0), "{run:?}");
        let told = Told::take_from(&mut run.stderr.into_bytes());
        let programs = told.iter().find(|told| told.of == "programs").unwrap();
        ["proven", "instances"].map(|name| programs.number(name).unwrap())
    };
    // Those that the compiler holds.
    let verified = known("again");
    let [proven, checked] = made(&verified, &["--verify"]);
    assert_eq!(proven, 1);
    assert_eq!(made(&verified, &["--verify"]), [2, checked]);

    let taken = known("taken");
    let [proven, checked] = made(&taken, &[]);
    assert_eq!(proven, 1);
    // The value in `one` is in its body, so nothing asks for `TWO` or `two`.
    let output = root.join("taken.exe");
    assert_eq!(
        made(&taken, &["--output", output.to_str().unwrap()]),
        [2, checked - 2]
    );
}

/// `b` and `c` each put in force what waits for the other's by the functions of `a`, and no package has both, so one executable is
/// laid out for each. What `c` keeps as it waits is more than `b` does.
const MEMBERS: &str = r#"//- workspace.hon
Workspace(
    members: (here: ".", a: "a", b: "b", c: "c")
)
//- package.hon
Package(name: "mona.here")
//- src/main.hype
fn main() { }
//- a/package.hon
Package(name: "mona.a", has_unsafe: true)
//- a/src/a.hype
@intrinsic
unsafe fn start_run(job: &mut async fn())

@intrinsic
unsafe fn resume(job: &mut async fn(), task: *mut u8) -> bool

@intrinsic
async unsafe fn end_turn()

/// How many turns a job takes.
export fn turns(job: &mut async fn()) -> u32 {
    unsafe { start_run(job) }
    mut task = 0_u8
    mut count = 1_u32
    while !unsafe { resume(job, &mut task) } { count += 1 }
    count
}
export async fn waits() { unsafe { end_turn().await() } }

export effect Source { export async fn next(self: &Self) }
export effect Two { export async fn go(self: &Self) }
export struct QuietSource { }
impl Source for QuietSource { async fn next(self: &Self) { waits().await() } }
export struct QuietTwo { }
impl Two for QuietTwo { async fn go(self: &Self) { waits().await() } }
export async fn again{dyn Source}() { Source.next().await() }
export async fn twice{dyn Two}() { Two.go().await() }
export fn quiet_source() -> QuietSource { QuietSource() }
export fn quiet_two() -> QuietTwo { QuietTwo() }
//- b/package.hon
Package(name: "mona.b", dependencies: (a: Workspace))
//- b/src/b.hype
use a.a.{Source, Two, again, quiet_source, turns, twice}

struct B { }
impl Two for B {
    async fn go(self: &Self) { with Source = quiet_source() { again{Source}().await() } }
}

test "b waits" fn() {
    assert(turns(async || with Two = B() { twice{Two}().await() }) == 2)
}
//- c/package.hon
Package(name: "mona.c", dependencies: (a: Workspace))
//- c/src/c.hype
use a.a.{Source, Two, again, quiet_two, turns, twice, waits}

struct C { }
impl Source for C {
    async fn next(self: &Self) {
        mut kept = Array<u64, 40>.filled(7)
        kept[39] = 8
        waits().await()
        with Two = quiet_two() { twice{Two}().await() }
        assert(kept[0] + kept[39] == 15)
    }
}

test "c waits" fn() {
    assert(turns(async || with Source = C() { again{Source}().await() }) == 3)
}
"#;

/// The packages of a workspace are asked for together, and what is kept is of each: only what an edit reaches is checked again.
#[test]
#[ignore = "`cargo gate-self` runs it"]
fn a_workspace_has_checked_what_an_edit_reaches() {
    let root = Program::of_case("self/kept/members", "here", MEMBERS).folder();
    let cache = Cache::empty("self/kept/members/cache");
    let texts = ["a/src/a.hype", "b/src/b.hype", "c/src/c.hype"].map(|path| {
        let text = fs::read_to_string(root.join(path)).unwrap();
        (root.join(path), text)
    });
    let write = |nth: usize, more: &str| {
        let (path, text) = &texts[nth];
        fs::write(path, format!("{text}{more}")).unwrap();
    };
    // How many packages were known to be right, `None` where all that is asked for is, and what is told.
    let check = || {
        let run = cache.run(&root, &["check", "--metrics"]);
        let mut told = run.stderr.into_bytes();
        let metrics = Told::take_from(&mut told);
        let programs = metrics.iter().find(|told| told.of == "programs").unwrap();
        let number = |name: &str| programs.number(name).unwrap();
        let known = (number("packages") > 0).then(|| number("proven"));
        (known, String::from_utf8(told).unwrap())
    };
    let silent = |known: Option<u64>| (known, String::new());
    assert_eq!(check(), silent(Some(2)));
    assert_eq!(check(), silent(None));
    // `core`, `std`, and the members that do not depend on what is another.
    write(2, "fn more() { }\n");
    assert_eq!(check(), silent(Some(5)));
    write(0, "fn more() { }\n");
    assert_eq!(check(), silent(Some(3)));
    write(0, "");
    assert_eq!(check(), silent(None));

    // What is told of one is told each time, and the others are known. Beside an error no other gets to be.
    write(
        1,
        "@deprecated(\"no\")\nfn old() { }\nfn more() { old() }\n",
    );
    let warned = check();
    assert_eq!(warned.0, Some(5));
    assert_eq!(warned.1.matches(": warning: ").count(), 1, "{}", warned.1);
    assert_eq!(check(), warned);
    write(1, "fn more() -> u8 { true }\n");
    write(2, "");
    let wrong = check();
    assert_eq!(wrong.0, Some(5));
    assert_eq!(wrong.1.matches(": error: ").count(), 1, "{}", wrong.1);
    write(2, "fn other() { }\n");
    assert_eq!(check(), (Some(4), wrong.1.clone()));
    assert_eq!(check(), (Some(4), wrong.1));
    write(1, "");
    assert_eq!(check(), silent(Some(5)));

    // Each executable has the frames of its own package, also where the other package is known.
    let test = |args: &[&str]| cache.run(&root, &[&["test"][..], args].concat());
    let ends = |b: &str, c: &str, summary: &str| {
        printed(&format!(
            "test mona.b/b: b waits ... {b}\ntest mona.c/c: c waits ... {c}\n\n{summary}\n"
        ))
    };
    let (ran, taken) = ("ok", "ok (cached)");
    assert_eq!(test(&[]), ends(ran, ran, "2 tests passed"));
    let all_taken = ends(taken, taken, "2 tests passed, 2 of them cached");
    assert_eq!(test(&[]), all_taken);
    write(1, "fn more() { }\n");
    let one_taken = ends(ran, taken, "2 tests passed, 1 of them cached");
    assert_eq!(test(&[]), one_taken);
    remove_folder(&root.join("build"));
    assert_eq!(test(&["--rerun"]), ends(ran, ran, "2 tests passed"));
    // Of one alone the name says so.
    assert_eq!(
        test(&["b"]),
        printed("test b: b waits ... ok (cached)\n\n1 test passed, 1 of them cached\n")
    );
}

/// Tests that end the same way each time, but for the last two: one uses an effect, and one fails.
const TESTED: &str = r#"//- package.hon
Package(
    name: "mona.tested",
    dependencies: (lib: Path("lib")),
)
//- src/main.hype
use lib.number.one
use std.out.Out
use std.random.Random

test "a sum" fn() { assert(1_u8 + 1 == 2) }

test "a number" fn{Random}() { Random.bits().drop() }

test "of a dependency" fn() { assert(one() == 1) }

test "a line" fn{Out}() { Out.print("a") }

test "wrong" fn() { assert(one() == 2) }
//- lib/package.hon
Package(name: "mona.lib")
//- lib/src/number.hype
export fn one() -> i32 { 1 }
"#;

#[test]
#[ignore = "`cargo gate-self` runs it"]
fn a_test_that_passed_is_run_again_only_where_it_may_end_another_way() {
    let folder = Program::of_case("self/kept/tests", "tested", TESTED).folder();
    let cache = Cache::empty("self/kept/tests/cache");
    // The names of the tests that are run, of those that are not, and of those that fail; and the last line.
    let ran = |args: &[&str]| {
        let run = cache.run(&folder, &[&["test"][..], args].concat());
        let end_of = |end: &str| {
            let names = run.stdout.lines().filter_map(|line| {
                let line = line.strip_prefix("test main: ")?;
                let line = line.split(" with --seed ").next()?;
                line.strip_suffix(end)?.strip_suffix(" ... ")
            });
            names.collect::<Vec<_>>().join(", ")
        };
        let ends = ["ok", "ok (cached)", "failed"].map(end_of);
        let summary = String::from(run.stdout.lines().last().unwrap_or(&run.stderr));
        (ends, summary)
    };
    let expected = |ends: [&str; 3], summary: &str| (ends.map(String::from), String::from(summary));

    assert_eq!(
        ran(&["--only", "number"]),
        expected(["a number", "", ""], "1 test passed, 4 not run")
    );
    // Those that passed add up, over runs of some of them.
    let once = ["a sum, of a dependency, a line", "a number", "wrong"];
    assert_eq!(ran(&[]), expected(once, "1 of 5 tests failed, 1 cached"));
    let again = ["a line", "a sum, a number, of a dependency", "wrong"];
    assert_eq!(ran(&[]), expected(again, "1 of 5 tests failed, 3 cached"));
    let all = ["a sum, a number, of a dependency, a line", "", "wrong"];
    assert_eq!(ran(&["--rerun"]), expected(all, "1 of 5 tests failed"));
    assert_eq!(ran(&[]), expected(again, "1 of 5 tests failed, 3 cached"));

    // Nothing is built for what does not run, and what is built is not built again.
    let build = folder.join("build");
    remove_folder(&build);
    assert_eq!(
        ran(&["--only", "sum"]),
        expected(
            ["", "a sum", ""],
            "1 test passed, 1 of them cached, 4 not run"
        )
    );
    assert!(!build.exists());
    assert_eq!(ran(&[]), expected(again, "1 of 5 tests failed, 3 cached"));
    let program = build
        .join(*HOST)
        .join(executable_name("mona.tested.test", *HOST));
    let written = || fs::metadata(&program).unwrap().modified().unwrap();
    let first = written();
    assert_eq!(ran(&[]), expected(again, "1 of 5 tests failed, 3 cached"));
    assert_eq!(written(), first);

    // Other numbers, and other text: of the package, or of what it depends on.
    assert_eq!(ran(&["--seed", "7"]), expected(all, "1 of 5 tests failed"));
    assert_eq!(ran(&["--times", "2"]), expected(all, "1 of 5 tests failed"));
    assert_eq!(ran(&[]), expected(again, "1 of 5 tests failed, 3 cached"));
    let number = folder.join("lib/src/number.hype");
    fs::write(&number, "export fn one() -> i32 { 2 }\n").unwrap();
    let other = ["a sum, a number, a line, wrong", "", "of a dependency"];
    assert_eq!(ran(&[]), expected(other, "1 of 5 tests failed"));
    assert_eq!(
        ran(&["--only", "nothing"]),
        expected(["", "", ""], "error: no test's name holds `nothing`\n")
    );

    // A warning is told each time, and the tests are taken all the same.
    let main = folder.join("src/main.hype");
    let text = fs::read_to_string(&main).unwrap();
    fs::write(&main, format!("use std.clock.Clock\n{text}")).unwrap();
    assert_eq!(ran(&[]), expected(other, "1 of 5 tests failed"));
    let run = cache.run(&folder, &["test"]);
    assert!(run.stderr.contains(": warning: "), "{}", run.stderr);
    assert!(
        run.stdout.ends_with("1 of 5 tests failed, 3 cached\n"),
        "{}",
        run.stdout
    );
}

/// The first waits until `go` is there, so what comes after it runs as late as is wanted.
#[cfg(unix)]
const WAITING: &str = r#"//- package.hon
Package(
    name: "mona.waiting"
)
//- src/main.hype
use std.fs.Fs

test "waits" fn{Fs}() {
    Fs.make_folder("started").drop()
    while Fs.info("go") is Err(_) { }
}

test "a sum" fn() { assert(1_u8 + 1 == 3) }
"#;

/// A run starts each test by the path of its executable, where another build may put its own meanwhile. Windows lets nobody
/// replace one that runs.
#[cfg(unix)]
#[test]
#[ignore = "`cargo gate-self` runs it"]
fn a_test_of_a_replaced_executable_is_not_taken_to_pass() {
    let folder = Program::of_case("self/kept/replaced", "waiting", WAITING).folder();
    let cache = Cache::empty("self/kept/replaced/cache");
    let main = folder.join("src/main.hype");
    let wrong = fs::read_to_string(&main).unwrap();
    let sum = || cache.run(&folder, &["test", "--only", "a sum"]);
    let first = thread::scope(|scope| {
        let first = scope.spawn(|| cache.run(&folder, &["test", "--jobs", "1"]));
        while !folder.join("started").exists() {
            assert!(!first.is_finished());
            thread::yield_now();
        }
        fs::write(&main, wrong.replace("== 3", "== 2")).unwrap();
        let second = sum();
        fs::write(folder.join("go"), "").unwrap();
        assert_eq!(second.end, End::Status(0), "{second:?}");
        first.join().unwrap()
    });
    let replaced = format!(
        "build/{}/mona.waiting.test: error: another build replaced it while its tests ran: what passed is not kept\n",
        *HOST
    );
    let ran = "test main: waits ... ok\ntest main: a sum ... ok\n\n2 tests passed\n";
    assert_eq!(first, gave(0, ran, &replaced));
    fs::write(&main, wrong).unwrap();
    assert_eq!(sum().end, End::Status(1));
}

/// A server goes on to take a dependency for right whose record is gone, and no other in its place. `cache` has the records of `std`
/// and of the one that `main` names.
fn what_one_server_read_is_not_read_again(root: &Path, cache: &Cache, main: &str) {
    let path = root.join("app/src/main.hype");
    let mut server = Server::with(&cache.0, "{}");
    let mut ask = |version: usize, message: &str| {
        server.send(message);
        server.send(&asked("references", &uri(&path), 1, 12));
        while !server.next().contains(r#""id":1"#) {}
        // It keeps what it found before it takes another message.
        server.send(&changed(
            &uri(&path),
            version,
            &format!("{main}// {version}\n"),
        ));
        server.send(&asked("references", &uri(&path), 1, 12));
        while !server.next().contains(r#""id":1"#) {}
    };
    ask(2, &opened(root, "app/src/main.hype", main));
    let records = cache.packages();
    assert_eq!(records.len(), 2);
    let kept: Vec<Vec<u8>> = records.iter().map(|it| fs::read(it).unwrap()).collect();
    for record in &records {
        fs::remove_file(record).unwrap();
    }
    let main_uri = uri(&path);
    ask(4, &changed(&main_uri, 3, &format!("{main}// 3\n")));
    assert_eq!(cache.packages(), [""; 0].map(PathBuf::from));

    let lib = root.join("lib/src/lib.hype");
    let text = fs::read_to_string(&lib).unwrap();
    fs::write(&lib, format!("{text}fn three() {{ }}\n")).unwrap();
    ask(5, &written(&uri(&lib)));
    let packages = cache.packages();
    assert_eq!(packages.len(), 1);
    assert!(!records.contains(&packages[0]));
    server.end();
    fs::write(&lib, text).unwrap();
    fs::remove_file(&packages[0]).unwrap();
    for (record, bytes) in records.iter().zip(kept) {
        fs::write(record, bytes).unwrap();
    }
}

/// One that is right stays so for a server while another member changes, and its record is not asked for again.
#[test]
#[ignore = "`cargo gate-self` runs it"]
fn a_server_goes_on_to_take_an_open_package_for_right() {
    let root = real(&workspace("self/kept/open"));
    let cache = Cache::empty("self/kept/open/cache");
    let tool = root.join("tool/src/main.hype");
    let text = fs::read_to_string(&tool).unwrap();
    let mut server = Server::with(&cache.0, "{}");
    let mut ask = |message: &str| {
        server.send(message);
        // It keeps what it found before it takes another message.
        for _ in 0..2 {
            server.send(&asked("references", &uri(&tool), 0, 16));
            while !server.next().contains(r#""id":1"#) {}
        }
    };
    ask(&opened(&root, "tool/src/main.hype", &text));
    // By this one it knows what the first left.
    let edited = |version: usize| changed(&uri(&tool), version, &format!("{text}// {version}\n"));
    ask(&edited(2));
    let first = cache.packages();
    assert!(first.len() > 1, "{first:?}");
    for record in &first {
        fs::remove_file(record).unwrap();
    }
    ask(&edited(3));
    let second = cache.packages();
    assert_eq!(second.len(), 1, "{second:?}");
    assert!(!first.contains(&second[0]));
    server.end();
}

/// An editor leaves of a dependency what `hype check` does, and takes it, and what it is told is the same. It goes on past a
/// syntax error, and a package with one is not right.
#[test]
#[ignore = "`cargo gate-self` runs it"]
fn an_editor_keeps_which_dependencies_are_right_and_takes_it() {
    let right = "export fn one() { }\nfn two() { one() }\n";
    for (name, library, is_right) in [
        ("right", right, true),
        ("unread", &*format!("{right}fn three( {{\n"), false),
    ] {
        // What it is told of itself keeps `app` from being kept, and only the library is.
        let main = "use lib.lib.one\nfn main() { one() }\nfn warned() { old() }\n@deprecated(\"no\")\nfn old() { }\n";
        let files: [(&str, &[u8]); 4] = [
            ("lib/package.hon", b"Package(name: \"t.lib\")\n"),
            ("lib/src/lib.hype", library.as_bytes()),
            (
                "app/package.hon",
                b"Package(name: \"t.app\", dependencies: (std: Compiler, lib: Path(\"../lib\")))\n",
            ),
            ("app/src/main.hype", main.as_bytes()),
        ];
        let root = real(&SCRATCH.folder(&format!("self/kept/editor/{name}"), &files));
        let cache = Cache::empty(&format!("self/kept/editor_{name}"));
        let ask = || {
            let mut server = Server::with(&cache.0, "{}");
            server.send(&opened(&root, "app/src/main.hype", main));
            let main = uri(&root.join("app/src/main.hype"));
            server.send(&asked("references", &main, 1, 12));
            let answer = std::iter::from_fn(|| server.next_or_end())
                .find(|said| said.contains(r#""id":1"#))
                .unwrap();
            server.end();
            answer
        };
        let first = ask();
        // Those of `main`, and in the library the declaration and the call that nothing reaches.
        assert_eq!(first.matches("lib.hype").count(), 2, "{first}");
        let kept = cache.0.join("made/packages");
        let kept = if kept.exists() {
            cache.packages()
        } else {
            Vec::new()
        };
        // And `std`.
        assert_eq!(kept.len(), 1 + usize::from(is_right), "{name}");
        assert_eq!(ask(), first);
        if is_right {
            what_one_server_read_is_not_read_again(&root, &cache, main);
        }

        let other = Cache::empty(&format!("self/kept/checked_{name}"));
        let checked = other.run(&root, &["check", "app"]);
        assert_eq!(checked.end == End::Status(0), is_right, "{checked:?}");
        if !is_right {
            // It stops at the syntax error, before it comes to `std`.
            assert!(!other.0.join("made/packages").exists());
            continue;
        }
        for of_editor in kept {
            let of_check = other
                .0
                .join("made/packages")
                .join(of_editor.file_name().unwrap());
            assert_eq!(fs::read(of_editor).unwrap(), fs::read(of_check).unwrap());
        }
    }
}

/// An editor that has another text of a file of the library open keeps nothing by it that a later check takes: that has the
/// library that the compiler holds.
#[test]
#[ignore = "`cargo gate-self` runs it"]
fn what_is_right_by_an_edited_library_is_not_kept_as_right() {
    let main = "use core.cmp\nfn main() { let _ = cmp.brand_new() }\n";
    let files: [(&str, &[u8]); 2] = [
        (
            "package.hon",
            b"Package(name: \"t.app\", dependencies: (std: Compiler))\n",
        ),
        ("src/main.hype", main.as_bytes()),
    ];
    let root = real(&SCRATCH.folder("self/kept/edited", &files));
    let cache = Cache::empty("self/kept/edited_cache");
    let wrong = cache.run(&root, &["check"]);
    assert!(wrong.stderr.contains("`brand_new`"), "{wrong:?}");

    let mut server = Server::with(&cache.0, "{}");
    server.send(&opened(&root, "src/main.hype", main));
    let main = uri(&root.join("src/main.hype"));
    assert!(server.next().contains("brand_new"));
    // By now the files of the library are there, for an editor to open.
    let library = cache.0.join("repositories");
    let of_compiler = fs::read_dir(&library).unwrap().next().unwrap().unwrap();
    let path = real(&of_compiler.path().join("core/src/cmp.hype"));
    let text = fs::read_to_string(&path).unwrap();
    let edited = format!("{text}\nexport fn brand_new() -> u8 {{ 1 }}\n");
    server.send(&opened_as(&uri(&path), &edited));
    assert_eq!(server.next(), told(&main, Some(1), &[]));
    // Which is answered once all is checked.
    server.send(&asked("references", &main, 1, 26));
    let is_answer = |said: &String| said.contains(r#""id":1"#);
    let answer = std::iter::from_fn(|| server.next_or_end()).find(is_answer);
    assert!(answer.unwrap().contains("cmp.hype"));
    server.end();

    assert_eq!(cache.run(&root, &["check"]), wrong);
}
