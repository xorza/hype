//! The compiler in Hype against this one, which builds it: on every suite, on the packages of
//! the repository and on changed copies of the cases. `cargo gate-self` runs these, a lane of its
//! own. Checking the library is most of what a run costs, so no case has it checked that need not.

use std::env::consts::{ARCH, OS};
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::slice;
use std::sync::LazyLock;

use collections::Table;
use corpus::{
    Fixture, Mode, Mutator, Outcome, Suite, hype_files, is_manifest_path, repository, side_by_side,
};
use source::SourceFile;
use syntax::Ast;

use crate::{
    Run, SCRATCH, TARGETS, bootstrap, children_beside, copy_tree, ended, executable_name, fixture,
    library_beside, package, printed, repository_beside, transcript, workspace,
};

/// Where the compiler in Hype lies in the repository, and in a copy of it.
pub(crate) const PACKAGE: &str = "compiler/hype/driver";

/// The compiler in Hype, built once a process.
pub(crate) static COMPILER: LazyLock<PathBuf> = LazyLock::new(|| {
    let above = repository_beside("self/repository");
    let built = bootstrap(&above, &["build", PACKAGE]);
    assert_eq!(transcript(built), "--- status 0\n");
    let host = format!("{ARCH}-{OS}");
    above
        .join(PACKAGE)
        .join("build")
        .join(&host)
        .join(executable_name("hype", &host))
});

/// What the compiler in Hype gives for `args`, run from `folder`.
pub(crate) fn hype(folder: &Path, args: &[&str]) -> Run {
    ended(Command::new(&*COMPILER).args(args), folder)
}

/// A run of `check` both compilers are asked for.
#[derive(Debug)]
struct Check {
    folder: PathBuf,
    package: String,
    dump: &'static str,
    target: &'static str,
    expects: Expects,
}

/// What is known of a check before it runs.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Expects {
    /// Nothing is wrong. An error leaves the dump out, and two runs without one are the same.
    Dump,
    Anything,
}

impl Check {
    /// What is different in the two runs, or nothing.
    fn difference(&self) -> String {
        let Self {
            folder,
            package,
            dump,
            target,
            expects,
        } = self;
        let args = ["check", "--dump", dump, "--target", target, package];
        let mut expected = bootstrap(folder, &args);
        let mut run = hype(folder, &args);
        let place = folder.join(package);
        if *expects == Expects::Dump && expected.status != Some(0) {
            return format!("{}: {}", place.display(), expected.stderr);
        }
        drop_system_words(&mut run, &mut expected);
        if run == expected {
            return String::new();
        }
        format!(
            "{} for {target}, {dump}:\n{}",
            place.display(),
            first_difference(run, expected)
        )
    }
}

/// Leaves the path alone of what the system refused: each language's library tells it in its own
/// words.
fn drop_system_words(run: &mut Run, expected: &mut Run) {
    if expected.stderr.contains(" (os error ") {
        for told in [&mut run.stderr, &mut expected.stderr] {
            let path = told
                .split_once(": error: ")
                .map_or(0, |(path, _)| path.len());
            told.truncate(path);
        }
    }
}

/// A build of a package both compilers are asked for: the one in Hype to leave its debug info out,
/// as the one in Rust writes none.
#[derive(Debug)]
struct Build {
    folder: PathBuf,
    package: String,
    target: &'static str,
}

impl Build {
    /// What is different in the two runs and in the executables they write, or nothing.
    fn difference(&self, nth: usize) -> String {
        let Self {
            folder,
            package,
            target,
        } = self;
        let [given, expected] = ["hype", "bootstrap"].map(|by| {
            let written = SCRATCH.folder(&format!("self/built/{nth}/{by}"), &[]);
            let output = written.join("program.exe");
            let output = output.to_str().unwrap();
            let args = ["build", "--target", target, "--output", output, package];
            let run = if by == "hype" {
                hype(folder, &[&args[..], &["--strip"]].concat())
            } else {
                bootstrap(folder, &args)
            };
            let executable = fs::read(written.join("program.exe")).ok();
            fs::remove_dir_all(written).unwrap();
            (run, executable)
        });
        let place = folder.join(package);
        let place = format!("{} for {target}", place.display());
        if given.0 != expected.0 {
            return format!("{place}:\n{}", first_difference(given.0, expected.0));
        }
        // A build that failed writes nothing, and one that did not writes a program.
        assert_eq!(expected.0.status == Some(0), expected.1.is_some());
        if given.1 == expected.1 {
            String::new()
        } else {
            format!("{place}: the executables differ\n")
        }
    }
}

/// The first line that two runs do not share, with the few before it: a dump is long.
pub(crate) fn first_difference(run: Run, expected: Run) -> String {
    const LINES_BEFORE: usize = 3;
    let (run, expected) = (transcript(run), transcript(expected));
    let given: Vec<&str> = run.lines().collect();
    let wanted: Vec<&str> = expected.lines().collect();
    let same = given.iter().zip(&wanted).take_while(|(a, b)| a == b);
    let at = same.count();
    let before = given[at.saturating_sub(LINES_BEFORE)..at].join("\n");
    let line = |lines: &[&str]| String::from(lines.get(at).copied().unwrap_or("the end"));
    format!(
        "{before}\nline {}, given:\n{}\nexpected:\n{}\n",
        at + 1,
        line(&given),
        line(&wanted)
    )
}

fn hold(checks: &[Check]) {
    assert!(!checks.is_empty());
    let wrong = side_by_side(checks, |_, check| check.difference()).concat();
    assert!(wrong.is_empty(), "{wrong}");
}

/// A case of a suite, written as a package.
#[derive(Debug)]
struct Case {
    folder: PathBuf,
    /// Whether its manifest names the standard library.
    has_library: bool,
}

/// The cases of a suite, each a package in a folder of its name, all beside the library in the
/// folder of the suite in `group`.
fn cases(group: &str, suite: Suite) -> Vec<Case> {
    let group = format!("{group}/{}", suite.name());
    library_beside(&group);
    let cases = suite.corpus().cases();
    let written = cases.iter().map(|path| {
        let text = fs::read_to_string(path).unwrap();
        let file = path.file_name().unwrap().to_str().unwrap();
        let (name, above) = package(&group, file, &text);
        let folder = above.join(name);
        let manifest = fs::read_to_string(folder.join("package.hype")).unwrap();
        Case {
            has_library: manifest.contains("library/std"),
            folder,
        }
    });
    written.collect()
}

/// The checks of a suite whose cases may be wrong, each alone, for the first target.
fn checks_apart(suite: Suite, dump: &'static str) -> Vec<Check> {
    let cases = cases("self", suite).into_iter();
    let checks = cases.map(|case| Check {
        folder: case.folder,
        package: String::from("."),
        dump,
        target: TARGETS[0].0,
        expects: Expects::Anything,
    });
    checks.collect()
}

/// The checks of a suite whose cases have nothing wrong, for the first target: of the programs
/// with the library as one workspace, which has it checked once, and of every other case alone.
/// What each lists as `allow_unsafe` is the workspace's to say.
fn checks_together(suite: Suite) -> Vec<Check> {
    let (together, alone): (Vec<_>, Vec<_>) = cases("self", suite)
        .into_iter()
        .partition(|case| case.has_library);
    let root = together[0].folder.parent().unwrap();
    let members: Vec<String> = together
        .iter()
        .map(|case| case.folder.file_name().unwrap().to_str().unwrap())
        .map(|name| format!("    \"{name}\",\n"))
        .collect();
    for case in &together {
        let path = case.folder.join("package.hype");
        let manifest = fs::read_to_string(&path).unwrap();
        let of_member: Vec<&str> = manifest
            .split_inclusive('\n')
            .filter(|line| !line.starts_with("allow_unsafe = "))
            .collect();
        fs::write(path, of_member.concat()).unwrap();
    }
    let text = format!(
        "members = [\n{}]\nallow_unsafe = [\"hype.std\"]\n",
        members.concat()
    );
    fs::write(root.join("workspace.hype"), text).unwrap();
    let folders = alone.iter().map(|case| case.folder.as_path());
    let checks = folders.chain([root]).map(|folder| Check {
        folder: folder.to_path_buf(),
        package: String::from("."),
        dump: "mir",
        target: TARGETS[0].0,
        expects: Expects::Dump,
    });
    checks.collect()
}

/// What the backend is given of each program, which the compiler in Hype alone has.
#[test]
#[ignore = "`cargo gate-self` runs it"]
fn ir() {
    library_beside("ir");
    Suite::Ir.corpus().check(Mode::from_env(), |case, text| {
        let (name, above) = package("ir", case, text);
        let args = ["check", "--dump", "ir", "--target", TARGETS[0].0, &name];
        let run = hype(&above, &args);
        assert_eq!(run.status, Some(0), "{}", run.stderr);
        vec![Outcome {
            extension: "ir",
            text: run.stdout,
        }]
    });
}

/// Those of the library, of the compiler in Hype and of the examples.
#[test]
#[ignore = "`cargo gate-self` runs it"]
fn the_packages_of_the_repository_pass_their_tests() {
    let above = repository_beside("self-tests");
    let run = hype(&above, &["test"]);
    assert_eq!(run.status, Some(0), "{}{}", run.stdout, run.stderr);
}

/// The parser in Rust is held to `tests/syntax` and `tests/manifest` by its own tests, and the one
/// in Hype to what it prints: of those, of every other Hype file of the repository, and of
/// changes of the suite's cases, most of which do not parse.
#[test]
#[ignore = "`cargo gate-self` runs it"]
fn a_file_is_parsed_as_the_one_in_rust_parses_it() {
    /// How many files one run is given: a process each would cost more than the parsing, and a
    /// command line has a length.
    const FILES_PER_RUN: usize = 32;
    const MUTANTS_PER_CASE: usize = 16;
    const SEED: u64 = 0x9e37_79b9_7f4a_7c15;

    let root = repository();
    let (manifests, sources): (Vec<_>, Vec<_>) = hype_files()
        .into_iter()
        .partition(|path| is_manifest_path(path) || path.starts_with("tests/manifest/"));

    let mut mutator = Mutator::new(SEED);
    let mut mutants = Vec::new();
    for path in sources
        .iter()
        .filter(|path| path.starts_with("tests/syntax/"))
    {
        let mut text = fs::read_to_string(root.join(path)).unwrap();
        for _ in 0..MUTANTS_PER_CASE {
            mutator.mutate(&mut text);
            mutants.push((format!("{}.hype", mutants.len()), text.clone()));
        }
    }
    let written: Vec<(&str, &[u8])> = mutants
        .iter()
        .map(|(path, text)| (path.as_str(), text.as_bytes()))
        .collect();
    let mutant_folder = SCRATCH.folder("self/syntax", &written);
    let mutants: Vec<String> = mutants.into_iter().map(|(path, _)| path).collect();

    let runs: Vec<(&Path, bool, &[String])> = [
        (root.as_path(), true, &manifests),
        (root.as_path(), false, &sources),
        (mutant_folder.as_path(), false, &mutants),
    ]
    .into_iter()
    .flat_map(|(folder, is_manifest, paths)| {
        assert!(!paths.is_empty());
        let runs = paths.chunks(FILES_PER_RUN);
        runs.map(move |paths| (folder, is_manifest, paths))
    })
    .collect();
    let given = |folder: &Path, is_manifest: bool, paths: &[String]| {
        let flag = is_manifest.then_some("--manifest");
        let mut command = Command::new(&*COMPILER);
        ended(command.arg("syntax").args(flag).args(paths), folder)
    };
    let wrong = side_by_side(&runs, |_, &(folder, is_manifest, paths)| {
        let expected: Vec<String> = paths
            .iter()
            .map(|path| {
                let text = fs::read_to_string(folder.join(path)).unwrap();
                described(path, &text, is_manifest)
            })
            .collect();
        if given(folder, is_manifest, paths) == printed(&expected.concat()) {
            return String::new();
        }
        let alone: String = paths
            .iter()
            .zip(expected)
            .filter_map(|(path, expected)| {
                let run = given(folder, is_manifest, slice::from_ref(path));
                let expected = printed(&expected);
                (run != expected).then(|| {
                    let place = folder.join(path);
                    format!(
                        "{}:\n{}\n",
                        place.display(),
                        first_difference(run, expected)
                    )
                })
            })
            .collect();
        assert!(!alone.is_empty(), "wrong together alone: {paths:?}");
        alone
    });
    let wrong = wrong.concat();
    assert!(wrong.is_empty(), "{wrong}");
}

/// What the compiler in Hype prints of a file, `text` at `path`, as the one in Rust has it.
fn described(path: &str, text: &str, is_manifest: bool) -> String {
    let ast = if is_manifest {
        Ast::parse_manifest(text)
    } else {
        Ast::parse(text)
    };
    let mut files = Table::new();
    let file = files.push(SourceFile::new(path.to_owned(), text.to_owned()).unwrap());
    let mut errors = ast.errors().to_vec();
    errors.sort_by_key(|error| (error.at.start(), error.at.end()));
    let mut out = String::new();
    for error in &errors {
        error.diagnostic(file).render(&files, &mut out);
    }
    if !errors.is_empty() {
        out.push('\n');
    }
    ast.dump(text, ast.root(), &mut out);
    out
}

/// The errors, the warnings and the bodies of each case, and of whole packages: some wrong, the
/// library for each target, and the workspace of the repository.
#[test]
#[ignore = "`cargo gate-self` runs it"]
fn a_package_is_checked_as_the_one_in_rust_checks_it() {
    let mut checks = Vec::new();
    let root = COMPILER.ancestors().nth(6).unwrap();
    // The blocks alone: they are made of the typed bodies, which `Suite::Check` compares.
    checks.push(Check {
        folder: root.to_path_buf(),
        package: String::from("."),
        dump: "mir",
        target: TARGETS[0].0,
        expects: Expects::Dump,
    });
    for (target, _) in TARGETS {
        checks.push(Check {
            folder: root.to_path_buf(),
            package: String::from("library/std"),
            dump: "mir",
            target,
            expects: Expects::Dump,
        });
    }
    let packages = SCRATCH.folder("self/packages", &[]);
    copy_tree(&crate::packages(), &packages, 0);
    for entry in fs::read_dir(&packages).unwrap() {
        checks.push(Check {
            folder: packages.clone(),
            package: entry.unwrap().file_name().into_string().unwrap(),
            dump: "hir",
            target: TARGETS[0].0,
            expects: Expects::Anything,
        });
    }
    for (suite, dump) in [
        (Suite::Check, "hir"),
        (Suite::Mir, "mir"),
        (Suite::Build, "mir"),
    ] {
        checks.extend(checks_apart(suite, dump));
    }
    for suite in [Suite::Run, Suite::Target, Suite::Interpret] {
        checks.extend(checks_together(suite));
    }
    hold(&checks);
}

/// Machine code and the executable around it: of the compiler itself and of each case whose
/// result is its target's, for every target, and of every other case for one target of each
/// architecture. The four pairs of those come in turn. Cost: what differs in one case for one
/// system alone is found only where the case has its turn.
#[test]
#[ignore = "`cargo gate-self` runs it"]
fn an_executable_is_the_bytes_the_one_in_rust_writes() {
    let targets = TARGETS.map(|(target, _)| target);
    let [arm_linux, arm_macos, intel_linux, intel_windows] = targets;
    let pairs = [
        [arm_linux, intel_linux],
        [arm_macos, intel_windows],
        [arm_linux, intel_windows],
        [arm_macos, intel_linux],
    ];
    // The longest first, so that none is left to run alone at the end.
    let root = COMPILER.ancestors().nth(6).unwrap();
    let mut builds = Vec::new();
    let mut add = |folder: &Path, package: &str, targets: &[&'static str]| {
        builds.extend(targets.iter().map(|&target| Build {
            folder: folder.to_path_buf(),
            package: String::from(package),
            target,
        }));
    };
    add(root, PACKAGE, &targets);
    add(&children_beside("self/children"), ".", &targets);
    for case in cases("self/executables", Suite::Target) {
        add(&case.folder, ".", &targets);
    }
    for suite in [Suite::Run, Suite::Build] {
        for (nth, case) in cases("self/executables", suite).iter().enumerate() {
            add(&case.folder, ".", &pairs[nth % pairs.len()]);
        }
    }
    let wrong = side_by_side(&builds, |nth, build| build.difference(nth)).concat();
    assert!(wrong.is_empty(), "{wrong}");
}

/// The first line of what is told, as the usage below it names each compiler's own commands.
#[test]
#[ignore = "`cargo gate-self` runs it"]
fn a_command_line_is_refused_as_the_one_in_rust_refuses_it() {
    let lines: [&[&str]; 14] = [
        &[],
        &["nope"],
        &["--check"],
        &["check", "a", "b"],
        &["check", "-"],
        &["check", "--strip"],
        &["check", "--target"],
        &["check", "--target", "x"],
        &["check", "--dump", "x"],
        &["check", "--dump", "hir", "--dump", "mir"],
        &["build", "--check"],
        &["build", "--output", "a", "--output", "b"],
        &["help", "x"],
        &["help", "--x"],
    ];
    let folder = SCRATCH.folder("self/usage", &[]);
    for args in lines {
        let [given, expected] = [hype(&folder, args), bootstrap(&folder, args)].map(|run| {
            let (error, usage) = run.stderr.split_once("\n\n").unwrap();
            assert!(usage.starts_with("Usage: "), "{usage}");
            (String::from(error), run.stdout, run.status)
        });
        assert_eq!(given, expected, "{args:?}");
        assert_eq!(expected.2, Some(2), "{args:?}");
    }
}

/// What a manifest gets wrong, which no case of a suite holds.
#[test]
#[ignore = "`cargo gate-self` runs it"]
fn a_manifest_is_read_as_the_one_in_rust_reads_it() {
    let manifests = [
        "",
        "// Nothing set.\n",
        "unsafe = true\nversion = \"1.0.0\"\n",
        "name = \"\"",
        "name = \"game\"",
        "name = \"mona.game\"",
        "name = \"mona.game.extra\"",
        "name = \"Mona.game\"",
        "name = \"mona.g\\x61me\"",
        "name = 1",
        "name = mona.game",
        "name = \"${a}.b\"",
        "name = \"game\"\nname = \"mona.game\"",
        "name = \"a.b\"\nname = \"a.b\"",
        "name = \"a.b\"\nversion = \"\"",
        "name = \"a.b\"\nversion = \"one\\n\"",
        "name \"a.b\"",
        "unsafe = true\ntitle = 1\n",
    ];
    // Each of these is of a manifest that names its package, after them.
    let lines = [
        "title = \"game\"",
        "unsafe true",
        "unsafe =",
        "= true",
        "unsafe = true false",
        "unsafe = false",
        "unsafe = true\nunsafe = true",
        "unsafe = 1",
        "unsafe = (a: true)",
        "a = 1\nunsafe = true\nunsafe = false\nb = 2",
        "unsafe = 1\nunsafe = true",
        "version = 1",
        "version = \"${a}\"",
        "version = \"1\"\nversion = \"1\"",
        "executable = \"game\"",
        "executable = \"my-game\"",
        "executable = 1",
        "executable = \"a\"\nexecutable = \"b\"",
        "dependencies = ()",
        "dependencies = \"std\"",
        "dependencies = (1, 2)",
        "dependencies = (a: 1)",
        "dependencies = (a: (b: \"x\"))",
        "dependencies = (a: (path: \"x\", path: \"y\"))",
        "dependencies = (a: (path: 1))",
        "dependencies = (a: (path: \"x\"), a: (path: \"y\"))",
        "dependencies = (std: (path: \"../std\"), json: (path: \"\"))",
        "dependencies = (a: (git: \"https://x.org\"))\npins = ()",
        "allow_unsafe = true",
        "allow_unsafe = [1, \"std\", \"a.b\", \"a.b\"]",
        "allow_unsafe = [\"a.b\"]",
    ];
    let named = lines.map(|lines| format!("{lines}\nname = \"mona.game\"\n"));
    let manifests: Vec<&str> = manifests
        .into_iter()
        .chain(named.iter().map(String::as_str))
        .collect();
    let paths: Vec<[String; 2]> = (0..manifests.len())
        .map(|nth| ["package", "src/main"].map(|file| format!("{nth}/{file}.hype")))
        .collect();
    let files: Vec<(&str, &[u8])> = paths
        .iter()
        .zip(&manifests)
        .flat_map(|([manifest, main], text)| {
            [
                (manifest.as_str(), text.as_bytes()),
                (
                    main.as_str(),
                    &b"unsafe fn risky() { }\nfn main() { }\n"[..],
                ),
            ]
        })
        .collect();
    let folder = SCRATCH.folder("self/manifests", &files);
    let checks: Vec<Check> = (0..manifests.len())
        .map(|nth| Check {
            folder: folder.clone(),
            package: nth.to_string(),
            dump: "hir",
            target: TARGETS[0].0,
            expects: Expects::Anything,
        })
        .collect();
    hold(&checks);
}

/// What a workspace's file gets wrong, and what a member of it does.
#[test]
#[ignore = "`cargo gate-self` runs it"]
fn a_workspace_is_read_as_the_one_in_rust_reads_it() {
    const SHARED: &str = "members = [\"a\"]\ndependencies = (b: (path: \"b\"))\n";
    let files = [
        "",
        "members = []",
        "members = [\"a\"]",
        "members = [\"a\", \"b\"]",
        "members = \"a\"",
        "members = [1, \"a\", \"a\"]",
        "members = [\"\", \"/a\", \"a/\", \"./a\", \"../a\", \"a/../b\", \"a//b\", \"C:/a\", \"a\\\\b\"]",
        "members = [\"${a}\"]",
        "members [\"a\"]",
        "members = [\"a\"]\nmembers = []",
        "members = [\"a\"]\nname = \"mona.a\"",
        "members = [\"a\"]\npins = ()",
        "members = [\"a\"]\nallow_unsafe = [1, \"a\", \"a.b\", \"a.b\"]",
        "members = [\"a\"]\ndependencies = (b: workspace)",
        "members = [\"a\"]\ndependencies = 1",
        "title = 1\ndependencies = (fn: (path: \"b\"), b: 1)",
        "members = [\"gone\"]",
    ]
    .map(|file| (file, "dependencies = ()"));
    let members = [
        "dependencies = (b: workspace)",
        "dependencies = (b: (path: \"../b\"))",
        "dependencies = (b: elsewhere)",
        "dependencies = (c: workspace)",
        "dependencies = (c: (path: \"../b\"), b: workspace)",
        "pins = ()\nallow_unsafe = []",
    ]
    .map(|member| (SHARED, member));
    let alone = [("members = []", "dependencies = (b: workspace)")];
    let wrong = [("title = 1", "dependencies = (b: workspace)")];
    let cases: Vec<(&str, &str)> = [&files[..], &members, &alone, &wrong].concat();
    let mut checks = Vec::new();
    for (nth, (workspace, member)) in cases.iter().enumerate() {
        let member = format!("{member}\nname = \"mona.a\"\n");
        let folder = SCRATCH.folder(
            &format!("self/workspaces/{nth}"),
            &[
                ("workspace.hype", workspace.as_bytes()),
                ("a/package.hype", member.as_bytes()),
                ("a/src/main.hype", b"fn main() { 1 }\n"),
                ("b/package.hype", b"name = \"mona.b\"\nunsafe = true\n"),
                ("b/src/lib.hype", b"pub fn f() { 2 }\n"),
            ],
        );
        for package in [".", "a"] {
            checks.push(Check {
                folder: folder.clone(),
                package: String::from(package),
                dump: "hir",
                target: TARGETS[0].0,
                expects: Expects::Anything,
            });
        }
    }
    hold(&checks);
}

#[test]
#[ignore = "`cargo gate-self` runs it"]
fn a_command_in_a_workspace_does_what_the_one_in_rust_does() {
    let root = workspace("self/commands");
    let host = format!("{ARCH}-{OS}");
    let programs = || {
        ["app", "tool"].map(|name| {
            let folder = root.join(name).join("build").join(&host);
            let program = folder.join(executable_name(name, &host));
            let bytes = fs::read(&program).ok();
            if bytes.is_some() {
                fs::remove_file(program).unwrap();
            }
            bytes
        })
    };
    let same = |folder: &Path, args: &[&str]| {
        let mut expected = (bootstrap(folder, args), programs());
        let is_build = args[0] == "build";
        let strip: &[&str] = if is_build { &["--strip"] } else { &[] };
        let run = hype(folder, &[args, strip].concat());
        let mut given = (run, programs());
        drop_system_words(&mut given.0, &mut expected.0);
        // The bytes are not printed: there are many.
        assert_eq!(given.0, expected.0, "{args:?}");
        assert!(given.1 == expected.1, "{args:?}: the executables differ");
        expected.1.iter().flatten().count()
    };
    let above = root.parent().unwrap();
    assert_eq!(same(&root, &["build"]), 2);
    assert_eq!(same(above, &["build", "./workspace"]), 2);
    assert_eq!(same(&root, &["build", "app"]), 1);
    assert_eq!(same(&root.join("app"), &["build"]), 1);
    for args in [
        &["build", "--output", "program"][..],
        &["build", "libs/lib"],
        &["build", "workspace.hype"],
        &["check"],
        &["check", "alone"],
        &["check", "--dump", "mir", "app"],
    ] {
        assert_eq!(same(&root, args), 0, "{args:?}");
    }

    let write = |file: &str, text: &str| fs::write(root.join(file), text).unwrap();
    // Two packages of one name are no program, in which each function has a name of its own.
    let manifest = fs::read_to_string(root.join("libs/lib/package.hype")).unwrap();
    write(
        "libs/lib/package.hype",
        &manifest.replace("mona.lib", "mona.app"),
    );
    for args in [&["check"][..], &["build", "app"]] {
        assert_eq!(same(&root, args), 0, "{args:?}");
    }
    assert_eq!(hype(&root, &["build", "app"]).status, Some(1));
    write("libs/lib/package.hype", &manifest);
    write("app/src/main.hype", "fn main() { 1 }\n");
    write("libs/lib/src/number.hype", "pub fn one() -> u8 { true }\n");
    for args in [&["check"][..], &["build"], &["check", "app"]] {
        same(&root, args);
    }
    write("workspace.hype", "members = [\"libs/lib\"]\n");
    same(&root, &["build"]);
    write("workspace.hype", "members = [1, 2]\ntitle = 1\n= 3\n");
    for args in [&["check"][..], &["build"], &["check", "app"]] {
        same(&root, args);
    }
    write("workspace.hype", "members = [\"libs/lib\"]\n");
    write("libs/workspace.hype", "members = [\"lib\"]\n");
    same(&root, &["check"]);
    same(&root.join("libs"), &["check"]);
}

/// Changed copies of the cases that name no library, as a program is wrong in more ways than the
/// cases are.
#[test]
#[ignore = "`cargo gate-self` runs it"]
fn a_changed_package_is_checked_as_the_one_in_rust_checks_it() {
    const MUTANTS_PER_CASE: usize = 24;
    const SEED: u64 = 0x5bd1_e995_9d2c_5681;

    let mut mutator = Mutator::new(SEED);
    let mut checks = Vec::new();
    for (suite, dump) in [(Suite::Check, "hir"), (Suite::Mir, "mir")] {
        for path in suite.corpus().cases() {
            let text = fs::read_to_string(&path).unwrap();
            let name = path.file_stem().unwrap().to_str().unwrap();
            let case = Fixture::parse(name, &text);
            for nth in 0..MUTANTS_PER_CASE {
                let changed = nth % case.files().len();
                let mut text = String::from(case.files()[changed].1);
                if nth % 4 == 0 {
                    // Most of these do not parse.
                    mutator.mutate(&mut text);
                } else {
                    // Most of these parse, and few are right.
                    mutator.replace_word(&mut text);
                }
                let mutant = format!("{name}_{nth}");
                let above = fixture("self/mutants", &mutant, &case.with_text(changed, &text));
                checks.push(Check {
                    folder: above.join(mutant),
                    package: String::from("."),
                    dump,
                    target: TARGETS[0].0,
                    expects: Expects::Anything,
                });
            }
        }
    }
    hold(&checks);
}
