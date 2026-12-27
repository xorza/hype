//! A test for each folder of `tests/`, for the bootstrap, and for the compiler in Hype against it. Checking the library is
//! most of what a run costs, so no case has it checked that need not.

use std::fmt::Write as _;
use std::fs;
use std::iter;
use std::path::Path;
use std::process::Command;
use std::slice;
use std::sync::Mutex;

use harness::{
    Mode, Mutator, Outcome, Suite, hype_files, is_manifest_path, repository, side_by_side,
};

use crate::SCRATCH;
use crate::asked::Compiler;
use crate::beside::{
    self, copy_tree, leave_out, leave_out_members, library_beside, repository_beside,
};
use crate::bootstrap::{BOOTSTRAP, bootstrap};
use crate::compared::{Build, Case, Check, Expects, cases, cases_of_both, first_difference, hold};
use crate::compiler::{COMPILER, PACKAGE, hype};
use crate::host::{HOST, TARGETS, executable, executable_name, mark};
use crate::program::Program;
use crate::random_program::RandomPrograms;
use crate::run::{End, Run, WELL, ended, printed, transcript};
use crate::texts::{OF_BOTH, OF_HYPE, Text, facts, trees};

/// The source files and the manifests alone. `HYPE_BLESS=1` writes from here what each compiler is held to.
#[test]
fn syntax() {
    for suite in [Suite::Syntax, Suite::Manifest] {
        suite.corpus().check(Mode::from_env(), |case, text| {
            let text = Text {
                path: case,
                text,
                is_manifest: suite == Suite::Manifest,
            };
            let parses = facts(&[text])[0].parses;
            vec![Outcome {
                extension: if parses { "ast" } else { "err" },
                text: trees(&[text]).remove(0),
            }]
        });
    }
}

/// The errors and the bodies of the packages that both compilers check.
#[test]
fn check() {
    for (suite, form) in [(Suite::Check, "hir"), (Suite::Mir, "mir")] {
        let group = format!("{}_{form}", suite.name());
        let corpus = suite.corpus().of(OF_BOTH);
        corpus.check(Mode::from_env(), |case, text| {
            Program::of_case(&group, case, text).checked(&BOOTSTRAP, form)
        });
    }
}

/// Holds each case of a suite to what `bootstrap` gives for it, run with `args` before the
/// package's name.
fn check_programs(suite: Suite, args: &[&str]) {
    // A folder a command, as two tests may run a case at one time.
    let folder = format!("{}_{}", suite.name(), args[0]);
    library_beside(&folder);
    suite
        .corpus()
        .of(OF_BOTH)
        .check(Mode::from_env(), |case, text| {
            let Program { above, name } = Program::of_case(&folder, case, text);
            let args: Vec<&str> = args.iter().copied().chain([name.as_str()]).collect();
            vec![Outcome {
                extension: "out",
                text: transcript(bootstrap(&above, &args)),
            }]
        });
}

/// The programs both the interpreter and an executable run, to one result: here in the
/// interpreter, which answers the calls of this machine's system.
#[test]
fn run() {
    check_programs(Suite::Run, &["interpret", "--target", *HOST]);
}

/// The programs that meet a bound or a function that the interpreter alone has, for one
/// target: the number of a system call in one is aarch64's.
#[test]
fn interpret() {
    check_programs(
        Suite::Interpret,
        &["interpret", "--target", "aarch64-linux"],
    );
}

/// The programs whose result is their target's: each is built for every target and, where
/// it builds, run in the interpreter for it, with a part of the `.out` each. Where this
/// machine is the target, the executable runs to what the interpreter gives, but where the
/// interpreter refuses to: it alone knows the types of the functions it answers.
#[test]
fn target() {
    library_beside("target");
    let wrong = Mutex::new(String::new());
    let corpus = Suite::Target.corpus().of(OF_BOTH);
    corpus.check(Mode::from_env(), |case, text| {
        let program = Program::of_case("target", case, text);
        let Program { above, name } = &program;
        let mut out = String::new();
        for (target, _) in TARGETS {
            let built = bootstrap(above, &["build", "--target", target, name]);
            let is_built = built.end == End::Status(0);
            writeln!(out, "=== {target}: build").unwrap();
            out.push_str(&transcript(built));
            if !is_built {
                continue;
            }
            let interpreted = transcript(ended(&mut program.run_by(Compiler::InC, target), above));
            let is_refused = interpreted.contains("error: the interpreter ");
            if target == *HOST && !is_refused {
                let native = transcript(ended(&mut program.native(), above));
                if native != interpreted {
                    writeln!(
                        wrong.lock().unwrap(),
                        "{name}:\n{native}expected:\n{interpreted}"
                    )
                    .unwrap();
                }
            }
            writeln!(out, "=== {target}: interpret").unwrap();
            out.push_str(&interpreted);
        }
        vec![Outcome {
            extension: "out",
            text: out,
        }]
    });
    let wrong = wrong.into_inner().unwrap();
    assert!(wrong.is_empty(), "{wrong}");
}

/// The programs that are no executable, whatever the target.
#[test]
fn build() {
    for (target, _) in TARGETS {
        check_programs(Suite::Build, &["build", "--target", target]);
    }
}

/// The programs of `tests/cases/run` as executables: each is built for this machine and run, to the `.out`
/// the interpreter gives.
#[test]
fn run_native() {
    library_beside("run_native");
    let wrong = side_by_side(&Suite::Run.corpus().of(OF_BOTH).cases(), |_, case| {
        let text = fs::read_to_string(case).unwrap();
        let expected = fs::read_to_string(case.with_extension("out")).unwrap();
        let file_name = case.file_name().unwrap().to_str().unwrap();
        let program = Program::of_case("run_native", file_name, &text);
        program.build(Compiler::InC);
        executable(&program.executable(*HOST), mark(*HOST));
        let given = transcript(ended(&mut program.native(), &program.above));
        if given == expected {
            return String::new();
        }
        format!("{}:\n{given}expected:\n{expected}\n", program.name)
    });
    let wrong = wrong.concat();
    assert!(wrong.is_empty(), "{wrong}");
}

/// The packages of `examples` that need no network run as their comments say. In the interpreter
/// alone, which writes nothing into the folder: `tests/cases/run` holds an executable to the same.
#[test]
fn the_examples_run() {
    let examples = repository().join("examples");
    assert_eq!(
        bootstrap(&examples, &["interpret", "tour"]),
        Run {
            end: End::Status(0),
            // 6, 3, 10, 5, 16, 8, 4, 2, 1. The room is 4 + 2 by 3 + 2, and 5 * 5 <= 30 < 6 * 6. The shapes
            // are a circle of 3.14, the room and a square of 25.
            stdout: String::from(
                "fib 0 is 0\nfib 1 is 1\nfib 2 is 1\nfib 3 is 2\nfib 4 is 3\nfib 5 is 5\nfib 6 is 8\n\
                 fib 7 is 13\nfib 8 is 21\nfib 9 is 34\nfib 10 is 55\n8 steps from 6 to 1\n\
                 the room is 6 by 5, and a square of 5 fits its area\n\
                 5by5 is no rectangle: NotANumber(4)\n3 shapes of 58.14 in all\n",
            ),
            stderr: String::new(),
        }
    );
    assert_eq!(
        bootstrap(&examples, &["interpret", "overflow"]),
        Run {
            end: End::Status(101),
            // 27 * 3 + 1 is 82, its half 41, 41 * 3 + 1 is 124, and 47 * 3 is 141.
            stdout: String::from("27\n82\n41\n124\n62\n31\n94\n47\n"),
            stderr: String::from("src/main.hype:17:17: panic: integer overflow\n"),
        }
    );
}

/// The checks of a suite whose cases may be wrong, each alone, for the first target.
fn checks_apart(suite: Suite, dump: &'static str) -> Vec<Check> {
    let cases = cases_of_both(suite).into_iter();
    let checks = cases.map(|case| Check {
        folder: case.folder,
        package: String::from("."),
        dump,
        target: TARGETS[0].0,
        expects: Expects::Read,
    });
    checks.collect()
}

/// The checks of a suite whose cases have nothing wrong, for the first target: of the programs
/// with the library as one workspace, which has it checked once, and of every other case alone.
/// What each lists as `allow_unsafe` is the workspace's to say.
fn checks_together(suite: Suite) -> Vec<Check> {
    let (together, alone): (Vec<_>, Vec<_>) = cases_of_both(suite)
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

/// The cases of `ir/` that hold what the builder makes for another architecture or system besides.
const ANOTHER_FORM: [(&str, &str, &str); 3] = [
    ("numbers.hype", "x86_64-linux", "x86_64-linux.ir"),
    ("vectors.hype", "x86_64-linux", "x86_64-linux.ir"),
    ("called_by_c.hype", "x86_64-windows", "x86_64-windows.ir"),
];

/// What the backend is given of each program, which the compiler in Hype alone has.
#[test]
#[ignore = "`cargo gate-self` runs it"]
fn ir() {
    library_beside("ir");
    Suite::Ir.corpus().check(Mode::from_env(), |case, text| {
        let Program { above, name } = Program::of_case("ir", case, text);
        let forms = ANOTHER_FORM.iter().filter(|(of, ..)| *of == case);
        let forms = forms.map(|&(_, target, extension)| (target, extension));
        iter::once((TARGETS[0].0, "ir"))
            .chain(forms)
            .map(|(target, extension)| {
                let run = hype(
                    &above,
                    &["check", "--dump", "ir", "--target", target, &name],
                );
                assert_eq!(run.end, End::Status(0), "{}", run.stderr);
                Outcome {
                    extension,
                    text: run.stdout,
                }
            })
            .collect()
    });
}

/// The cases with a file that the bootstrap leaves out: the errors and the bodies of each.
#[test]
#[ignore = "`cargo gate-self` runs it"]
fn a_case_of_this_compiler_alone_is_checked() {
    library_beside("alone");
    for (suite, form) in [(Suite::Check, "hir"), (Suite::Mir, "mir")] {
        let corpus = suite.corpus().of(OF_HYPE);
        corpus.check(Mode::from_env(), |name, text| {
            Program::of_case("alone", name, text).checked(&COMPILER, form)
        });
    }
    // Only so is what one gives written down: `a_program_gives_what_its_case_says` holds each to it.
    library_beside("alone-run");
    let corpus = Suite::Run.corpus().of(OF_HYPE);
    corpus.check(Mode::from_env(), |name, text| {
        let Program { above, name } = Program::of_case("alone-run", name, text);
        let output = format!("{name}.exe");
        let built = hype(&above, &["build", "--output", &output, &name]);
        assert_eq!(transcript(built), "--- status 0\n", "{name}");
        let given = ended(&mut Command::new(above.join(output)), &above);
        vec![Outcome {
            extension: "out",
            text: transcript(given),
        }]
    });
}

/// Those of the library, of the compiler in Hype and of the examples.
#[test]
#[ignore = "`cargo gate-self` runs it"]
fn the_packages_of_the_repository_pass_their_tests() {
    let above = repository_beside("self-tests");
    let run = hype(&above, &["test"]);
    assert_eq!(run.end, End::Status(0), "{}{}", run.stdout, run.stderr);
    assert!(!run.stderr.contains(": warning: "), "{}", run.stderr);
    // A test that no longer runs is no failure of its own.
    let mut left_out = members_with_tests();
    assert!(left_out.len() > 20, "{left_out:?}");
    left_out.retain(|name| !run.stdout.contains(&format!("test {name}/")));
    assert_eq!(left_out, [""; 0], "{}", run.stdout);
}

/// The names of the packages of the workspace that have a test.
fn members_with_tests() -> Vec<String> {
    let read = |path: &str| fs::read_to_string(repository().join(path)).unwrap();
    let workspace = read("workspace.hype");
    let (_, members) = workspace.split_once("members = [").unwrap();
    let (members, _) = members.split_once(']').unwrap();
    let files = hype_files();
    let has_test = |member: &str| {
        let sources = format!("{member}/src/");
        let mut files = files.iter().filter(|path| path.starts_with(&sources));
        files.any(|path| read(path).lines().any(|line| line.starts_with("test \"")))
    };
    let members = members.split('"').skip(1).step_by(2);
    let members = members.filter(|member| has_test(member));
    let name_of = |member: &str| {
        let manifest = read(&format!("{member}/package.hype"));
        let name = manifest.lines().find_map(|line| {
            let line = line.strip_prefix("name = \"")?;
            line.strip_suffix('"')
        });
        String::from(name.unwrap())
    };
    members.map(name_of).collect()
}

/// The parser in C is held to `tests/cases/syntax` and `tests/cases/manifest` alone, and the one in Hype to what it
/// prints: of those, of every other Hype file of the repository, and of
/// changes of the cases of both suites, most of which do not parse.
#[test]
#[ignore = "`cargo gate-self` runs it"]
fn a_file_is_parsed_as_the_bootstrap_parses_it() {
    /// How many files one run is given: a process each would cost more than the parsing, and a
    /// command line has a length.
    const FILES_PER_RUN: usize = 32;
    const MUTANTS_PER_CASE: usize = 16;

    let root = repository();
    let (manifests, sources): (Vec<_>, Vec<_>) = hype_files()
        .into_iter()
        .partition(|path| is_manifest_path(path));

    // Changes of the cases of a suite, one piled on the other, and the folder they lie in.
    let mutants_of = |suite: &str, paths: &[String]| {
        let mut mutants = Vec::new();
        for path in paths.iter().filter(|path| path.starts_with(suite)) {
            let mut text = fs::read_to_string(root.join(path)).unwrap();
            let mut mutator = Mutator::of(path);
            for _ in 0..MUTANTS_PER_CASE {
                mutator.mutate(&mut text);
                mutants.push((format!("{}.hype", mutants.len()), text.clone()));
            }
        }
        let written: Vec<(&str, &[u8])> = mutants
            .iter()
            .map(|(path, text)| (path.as_str(), text.as_bytes()))
            .collect();
        let folder = SCRATCH.folder(&format!("self/{suite}"), &written);
        let paths: Vec<String> = mutants.into_iter().map(|(path, _)| path).collect();
        (folder, paths)
    };
    let (source_folder, source_mutants) = mutants_of("tests/cases/syntax/", &sources);
    let (manifest_folder, manifest_mutants) = mutants_of("tests/cases/manifest/", &manifests);

    let runs: Vec<(&Path, bool, &[String])> = [
        (root.as_path(), true, &manifests),
        (root.as_path(), false, &sources),
        (source_folder.as_path(), false, &source_mutants),
        (manifest_folder.as_path(), true, &manifest_mutants),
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
        let read = |path: &String| fs::read_to_string(folder.join(path)).unwrap();
        let texts: Vec<String> = paths.iter().map(read).collect();
        let texts = paths.iter().zip(&texts).map(|(path, text)| Text {
            path,
            text,
            is_manifest,
        });
        let expected = trees(&texts.collect::<Vec<_>>());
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

/// The errors, the warnings and the bodies of each case, and of whole packages: some wrong, the
/// library for each target, and the workspace of the repository.
#[test]
#[ignore = "`cargo gate-self` runs it"]
fn a_package_is_checked_as_the_bootstrap_checks_it() {
    let mut checks = Vec::new();
    let root = repository_beside("self/of-both");
    // Where the repository has them, as one names the library by its path.
    let packages = root.join("tests/cases/packages");
    copy_tree(&beside::packages(), &packages, 0);
    leave_out(&root);
    leave_out_members(&root);
    // Building core on its own exposes its typed bodies. Methods generated directly as MIR,
    // such as the built-in Show for an integer, have no source body to print there.
    for (package, dump) in [(".", "mir"), ("library/core", "hir")] {
        checks.push(Check {
            folder: root.clone(),
            package: String::from(package),
            dump,
            target: TARGETS[0].0,
            expects: Expects::Dump,
        });
    }
    for (target, _) in TARGETS {
        for package in ["library/core", "library/std"] {
            checks.push(Check {
                folder: root.clone(),
                package: String::from(package),
                dump: "mir",
                target,
                expects: Expects::Dump,
            });
        }
    }
    for entry in fs::read_dir(&packages).unwrap() {
        checks.push(Check {
            folder: packages.clone(),
            package: entry.unwrap().file_name().into_string().unwrap(),
            dump: "hir",
            target: TARGETS[0].0,
            expects: Expects::Read,
        });
    }
    // A member alone, whose `core` the workspace has.
    checks.push(Check {
        folder: packages,
        package: String::from("own_core/app"),
        dump: "mir",
        target: TARGETS[0].0,
        expects: Expects::Dump,
    });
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

/// The cases of `run/` whose instructions differ most between the targets: what C's rule has a function give back,
/// vectors, and numbers at their bounds.
const FOR_EVERY_TARGET: [&str; 3] = ["called_by_system", "integer_edges", "simd_instructions"];

/// Machine code and the executable around it: of the compiler itself for every target, and of
/// each case that is no error, whose program gives what its `.out` says. A case of `run/` is built
/// for this machine and for one other target, which come in turn, and those of [`FOR_EVERY_TARGET`] for all. Cost: a build that fails
/// for one target alone is found only where the case has its turn, and what a program gives there is not
/// known here: each target is a machine of CI's.
#[test]
#[ignore = "`cargo gate-self` runs it"]
fn a_program_gives_what_its_case_says() {
    let targets = TARGETS.map(|(target, _)| target);
    let is_host = |target: &str| target == *HOST;
    let (here, others): (Vec<_>, Vec<_>) = targets.into_iter().partition(|&it| is_host(it));
    // The longest first, so that none is left to run alone at the end.
    let root = COMPILER.ancestors().nth(3).unwrap();
    let compilers = SCRATCH.folder("self/compilers", &[]);
    // Under the name of the second, as an executable for Windows states that of its PDB.
    let third = |target: &str| {
        let folder = compilers.join(target);
        fs::create_dir_all(&folder).unwrap();
        folder.join(executable_name("hype", target))
    };
    let output =
        |above: &Path, name: &str, target: &str| above.join(format!("{name}-{target}.exe"));
    let mut builds: Vec<Build> = targets
        .into_iter()
        .map(|target| Build {
            above: root.to_path_buf(),
            package: String::from(PACKAGE),
            target,
            output: third(target),
            built: String::from(WELL),
            ran: None,
        })
        .collect();
    let mut for_every_target = 0;
    for (nth, (case, expected)) in expected("self/executables", Suite::Run).enumerate() {
        let others = if FOR_EVERY_TARGET.contains(&case.name().as_str()) {
            for_every_target += 1;
            &*others
        } else {
            &others[nth % others.len()..][..1]
        };
        builds.extend(here.iter().chain(others).map(|&target| Build {
            above: case.above(),
            package: case.name(),
            target,
            output: output(&case.above(), &case.name(), target),
            built: String::from(WELL),
            ran: is_host(target).then(|| expected.clone()),
        }));
    }
    assert_eq!(for_every_target, FOR_EVERY_TARGET.len());
    for (case, expected) in expected("self/executables", Suite::Build) {
        builds.extend(targets.map(|target| Build {
            above: case.above(),
            package: case.name(),
            target,
            output: output(&case.above(), &case.name(), target),
            built: expected.clone(),
            ran: None,
        }));
    }
    for (case, expected) in expected("self/executables", Suite::Target) {
        for target in targets {
            let part = |command: &str| {
                let start = format!("=== {target}: {command}\n");
                let (_, from) = expected.split_once(&start)?;
                Some(from.split_once("=== ").map_or(from, |(part, _)| part))
            };
            // The interpreter alone knows the types of what it answers, and refuses some.
            let ran = part("interpret").filter(|ran| !ran.contains("error: the interpreter "));
            builds.push(Build {
                above: case.above(),
                package: case.name(),
                target,
                output: output(&case.above(), &case.name(), target),
                built: String::from(part("build").unwrap()),
                ran: ran.filter(|_| is_host(target)).map(String::from),
            });
        }
    }
    let wrong = side_by_side(&builds, |_, build| build.difference()).concat();
    assert!(wrong.is_empty(), "{wrong}");

    // The one built by itself builds itself again, and they are the same.
    let [second, third] = [COMPILER.clone(), third(*HOST)].map(|path| fs::read(path).unwrap());
    assert!(second == third, "the second and the third compiler differ");
}

/// The same seeds give the same results with every compiler. Hype also builds the async form.
#[test]
#[ignore = "`cargo gate-self` runs it"]
fn programs_made_at_random_do_the_same() {
    const PROGRAMS: u64 = 8;
    /// Checking the library is most of what a build of one seed costs.
    const SEEDS_PER_PROGRAM: u64 = 8;
    library_beside("self/random");
    let firsts: Vec<u64> = (0..PROGRAMS).map(|nth| nth * SEEDS_PER_PROGRAM).collect();
    let wrong = side_by_side(&firsts, |_, &first| {
        let programs = RandomPrograms::of(first..first + SEEDS_PER_PROGRAM);
        let package =
            |kind: &str, text: &str| Program::new("self/random", &format!("{kind}{first}"), text);
        let plain = package("plain", &programs.plain());
        let waiting = package("waiting", &programs.waiting());
        let run = |compiler: &Path, program: &Program| {
            let Program { above, name } = program;
            let output = program.folder().join("built.exe");
            let verify = (compiler == COMPILER.as_path()).then_some("--verify");
            let mut build = Command::new(compiler);
            build
                .args(["build", "--output"])
                .arg(&output)
                .args(verify)
                .arg(name);
            let built = ended(&mut build, above);
            if built.end != End::Status(0) {
                return transcript(built);
            }
            let result = ended(&mut Command::new(&output), above);
            fs::remove_file(output).unwrap();
            transcript(result)
        };
        let expected = run(&BOOTSTRAP, &plain);
        assert!(expected.ends_with(WELL), "{first}: {expected}");
        let count = usize::try_from(SEEDS_PER_PROGRAM).unwrap() * RandomPrograms::LINES_PER_SEED;
        assert_eq!(expected.lines().count(), count + 1, "{first}: {expected}");
        let mut wrong = String::new();
        for program in [&plain, &waiting] {
            let given = run(&COMPILER, program);
            if given != expected {
                let same = given.lines().zip(expected.lines());
                let same = same.take_while(|(a, b)| a == b).count();
                let seed = first + u64::try_from(same / RandomPrograms::LINES_PER_SEED).unwrap();
                write!(
                    wrong,
                    "{} from seed {seed} on:\n{given}expected:\n{expected}",
                    program.name
                )
                .unwrap();
            }
        }
        wrong
    });
    let wrong = wrong.concat();
    assert!(wrong.is_empty(), "{wrong}");
}

/// The cases of a suite, each with what its `.out` says.
pub(crate) fn expected(group: &str, suite: Suite) -> impl Iterator<Item = (Case, String)> {
    let corpus = suite.corpus();
    let paths = corpus.cases();
    let expected = paths
        .into_iter()
        .map(|path| fs::read_to_string(path.with_extension("out")).unwrap());
    cases(group, &corpus).into_iter().zip(expected)
}
