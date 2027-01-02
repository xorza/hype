//! A test for each folder of `tests/`, for the bootstrap, and for the compiler in Hype against it. Checking the library is
//! most of what a run costs, so no case has it checked that need not.

use std::fmt::Write as _;
use std::fs;
use std::iter;
use std::path::Path;
use std::process::Command;
use std::time::Duration;

use harness::{
    Corpus, Fixture, Mode, Mutator, Outcome, Suite, remove_folder, repository, side_by_side,
    with_root, without_root,
};

use crate::SCRATCH;
use crate::asked::{Compiler, NOWHERE, of_both};
use crate::beside::{self, copy_tree, repository_beside};
use crate::bootstrap::PEER;
use crate::compared::{Check, Expects, Files, cases, first_difference, hold};
use crate::compiler::{COMPILER, hype};
use crate::host::{HOST, TARGETS, debug_file, executable, mark};
use crate::program::Program;
use crate::random_program::RandomPrograms;
use crate::run::{End, Run, WELL, ended, fed, gave, printed, transcript, without_library_lines};
use crate::settled::cases_of;
use crate::sweep::Sweep;
use crate::texts::{Text, facts, trees};

of_both! {
    syntax,
    check,
    run,
    target,
    build,
    a_case_on_the_standard_input_is_the_one_on_the_disk,
    what_is_no_case_is_refused,
    what_other_suites_only_check_runs,
}

/// `HYPE_BLESS=1` writes what the bootstrap gives, which both compilers are held to.
fn mode(asked: Compiler) -> Mode {
    match asked {
        Compiler::InC | Compiler::Peer => Mode::from_env(),
        Compiler::InHype => Mode::Compare,
    }
}

/// What is wrong with `cases`, each by its name and its text: where that starts with `err_unparsed` one of its files has a
/// syntax error, and nowhere else, as such an error hides all that the case is there for.
fn wrong_syntax(cases: &[(String, String)]) -> String {
    let cases = cases.iter().map(|(name, text)| Fixture::parse(name, text));
    let cases: Vec<Fixture<'_>> = cases.collect();
    let files = cases.iter().flat_map(Fixture::sources);
    let files: Vec<Text<'_>> = files
        .map(|(_, (path, text))| Text::of_file(path, text))
        .collect();
    let mut facts = facts(Compiler::Peer, &files).into_iter().zip(&files);
    let mut wrong = String::new();
    for case in &cases {
        let mut of_case = facts.by_ref().take(case.sources().count());
        let unparsed = of_case.find(|(facts, _)| !facts.parses);
        of_case.for_each(drop);
        let name = case.case();
        match unparsed {
            Some((_, file)) if !name.starts_with("err_unparsed") => {
                let told = trees(Compiler::Peer, &[*file]).remove(0);
                let error = told.lines().next().unwrap();
                writeln!(wrong, "  {name} is not named `err_unparsed…`: {error}").unwrap();
            }
            None if name.starts_with("err_unparsed") => {
                writeln!(wrong, "  {name} has no syntax error").unwrap();
            }
            _ => {}
        }
    }
    wrong
}

/// Called before a case is run, so nothing is written where one is wrong.
fn hold_to_syntax(corpus: &Corpus) {
    let cases = corpus.cases().into_iter().map(|path| {
        let name = path.file_stem().unwrap().to_str().unwrap();
        (String::from(name), fs::read_to_string(&path).unwrap())
    });
    let wrong = wrong_syntax(&cases.collect::<Vec<_>>());
    assert!(wrong.is_empty(), "\n{wrong}");
}

#[test]
fn a_syntax_error_is_in_a_case_that_is_named_so() {
    let case = |name: &str, main: &str, other: &str| {
        let text = format!(
            "//- package.hon\nPackage(name: \"corpus.a\")\n//- src/main.hype\n{main}\n//- src/other.hype\n{other}\n"
        );
        (String::from(name), text)
    };
    let [right, broken] = ["fn f() { missing() }", "fn f( { }"];
    let cases = [
        case("err_missing", right, right),
        case("err_unparsed", broken, right),
        case("err_unparsed_other", right, broken),
        case("err_first", broken, right),
        case("err_unparsed_no_more", right, right),
        case("last", right, broken),
        case("err_after_it", right, right),
    ];
    let expected = "  err_first is not named `err_unparsed…`: src/main.hype:1:7: error: expected a name, found `{`
  err_unparsed_no_more has no syntax error
  last is not named `err_unparsed…`: src/other.hype:1:7: error: expected a name, found `{`
";
    assert_eq!(wrong_syntax(&cases), expected);
}

/// The source files and the manifests alone.
fn syntax(asked: Compiler) {
    for suite in [Suite::Syntax, Suite::Hon] {
        let corpus = suite.corpus();
        corpus.check(mode(asked), cases_of(&[asked]), |case, text| {
            let tree = if asked == Compiler::InHype {
                let run = asked.run(&corpus.folder, &["syntax", case]);
                assert_eq!((run.end, &*run.stderr), (End::Status(0), ""), "{case}");
                run.stdout
            } else {
                trees(asked, &[Text::of_file(case, text)]).remove(0)
            };
            let is_wrong = tree.starts_with(&format!("{case}:"));
            vec![Outcome {
                extension: if is_wrong { "err" } else { "ast" },
                text: tree,
            }]
        });
    }
}

/// The errors and the bodies of the packages that both compilers check.
fn check(asked: Compiler) {
    // Where an error is in the library, `hype` is held to the other one.
    let compilers = if asked == Compiler::InHype {
        &Compiler::BOTH[..]
    } else {
        &[asked]
    };
    for (suite, form) in [(Suite::Check, "hir"), (Suite::Mir, "mir")] {
        let group = asked.place(&format!("{}_{form}", suite.name()));
        let corpus = suite.corpus();
        hold_to_syntax(&corpus);
        corpus.check(mode(asked), cases_of(compilers), |case, text| {
            let program = Program::of_case(&group, case, text);
            let run = program.checked(asked, form);
            // An expectation leaves out where in the library something is.
            if asked == Compiler::InHype
                && without_library_lines(&run.stderr) != without_root(&run.stderr)
            {
                assert_eq!(run, program.checked(Compiler::Peer, form), "{case}");
            }
            checked_outcomes(run, form)
        });
    }
}

/// What a check gives: its bodies in `form` are there where no error is.
fn checked_outcomes(run: Run, form: &'static str) -> Vec<Outcome> {
    assert!(!run.is_unread(), "{}", run.stderr);
    // What a compiler ends with that broke down is no expectation.
    let is_whole = matches!(run.end, End::Status(0 | 1));
    assert!(is_whole, "{}\n{}", run.end, run.stderr);
    let mut outcomes = Vec::new();
    if run.end == End::Status(0) {
        outcomes.push(Outcome {
            extension: form,
            text: run.stdout,
        });
    }
    if !run.stderr.is_empty() {
        outcomes.push(Outcome {
            extension: "err",
            text: without_library_lines(&run.stderr),
        });
    }
    outcomes
}

#[track_caller]
fn check_programs(asked: Compiler, suite: Suite, run: impl Fn(&Program) -> Run + Sync) {
    let folder = asked.place(suite.name());
    let corpus = suite.corpus();
    hold_to_syntax(&corpus);
    corpus.check(mode(asked), cases_of(&[asked]), |case, text| {
        let program = Program::of_case(&folder, case, text);
        vec![Outcome {
            extension: "out",
            text: transcript(run(&program)),
        }]
    });
}

/// Every way to have a program's result gives the same: its executable, even when that needs a platform library, and for the
/// compiler in C the interpreter, which refuses what a real machine alone has as the case's `.interpret` says.
fn run(asked: Compiler) {
    let corpus = Suite::Run.corpus();
    corpus.check(mode(asked), cases_of(&[asked]), |case, text| {
        let program = Program::of_case(&asked.place("run"), case, text);
        let path = corpus.folder.join(case);
        let other = if asked == Compiler::InHype {
            built_by_the_one_in_hype(&program);
            None
        } else {
            Some(interpreted_and_built(asked, &program, &path, text))
        };
        executable(&program.executable(*HOST), mark(*HOST));
        let ran = transcript(ended(&mut program.native(), &program.above));
        if let Some(Interpreted { given, expected }) = other {
            let expected = expected.as_ref().unwrap_or(&ran);
            assert!(
                given == *expected,
                "interpreted:\n{given}expected:\n{expected}"
            );
        }
        // Most of what is written for a case, and made again by a build.
        remove_folder(&program.folder().join("build"));
        vec![Outcome {
            extension: "out",
            text: ran,
        }]
    });
}

struct Interpreted {
    given: String,
    /// `None` where it is what the executable gives.
    expected: Option<String>,
}

/// Builds the program for this machine and has the interpreter run it, by one check where both are for one target.
fn interpreted_and_built(
    asked: Compiler,
    program: &Program,
    case: &Path,
    text: &str,
) -> Interpreted {
    let refused = case.with_extension("interpret");
    let expected = refused
        .exists()
        .then(|| fs::read_to_string(refused).unwrap());
    // The number of a system call is the target's.
    let target = if expected.is_some() {
        "x86_64-linux"
    } else {
        *HOST
    };
    let mut interpret = asked.runner(target);
    if target == *HOST {
        interpret.arg("--build");
    } else {
        program.build(asked);
    }
    let run = ended(interpret.arg(&program.name), &program.above);
    program.write_anew(&asked.place("run"), text);
    Interpreted {
        given: transcript(run),
        expected,
    }
}

/// The cases of `run/` whose instructions differ most between the targets: what C's rule has a function give back,
/// vectors, and numbers at their bounds.
const FOR_EVERY_TARGET: [&str; 3] = ["called_by_system", "integer_edges", "simd_instructions"];

/// Builds the program for this machine, twice, and for one other target, which its name picks, or for all where it is one of
/// [`FOR_EVERY_TARGET`]. The first holds each register that it reads to what was put there, and checks every body of `std` that the program
/// reaches; the second takes these as an earlier build left them, and writes the same bytes.
fn built_by_the_one_in_hype(program: &Program) {
    let Program { above, name } = program;
    assert_eq!(
        program.build_for(Compiler::InHype, *HOST),
        printed(""),
        "{name}"
    );
    let checked = program.executable(*HOST);
    let folder = program.folder().join("build/taken");
    let taken = folder.join(checked.file_name().unwrap());
    let run = hype(above, &["build", "--output", taken.to_str().unwrap(), name]);
    assert_eq!(run, printed(""), "{name}");
    let is_same = fs::read(&checked).unwrap() == fs::read(&taken).unwrap()
        && debug_file(&checked, *HOST) == debug_file(&taken, *HOST);
    assert!(
        is_same,
        "{name} is another program with bodies that are kept"
    );

    let others: Vec<&str> = TARGETS
        .into_iter()
        .map(|(target, _)| target)
        .filter(|target| target != &*HOST)
        .collect();
    let others = if FOR_EVERY_TARGET.contains(&&**name) {
        &*others
    } else {
        &others[Mutator::of(name).below(others.len())..][..1]
    };
    for target in others {
        let run = program.build_for(Compiler::InHype, target);
        assert_eq!(run, printed(""), "{name} for {target}");
        executable(&program.executable(target), mark(target));
    }
}

#[test]
fn the_cases_for_every_target_are_there() {
    let cases = Suite::Run.corpus().cases();
    for name in FOR_EVERY_TARGET {
        assert!(
            cases.iter().any(|case| case.file_stem().unwrap() == name),
            "{name}"
        );
    }
}

/// The programs that meet a bound or a function that the interpreter alone has, for one
/// target: the number of a system call in one is aarch64's.
#[test]
fn interpret() {
    check_programs(Compiler::InC, Suite::Interpret, |program| {
        ended(
            &mut program.run_by(Compiler::InC, "aarch64-linux"),
            &program.above,
        )
    });
}

/// Cases of the suites that look at the forms of a program alone are programs too, whose asserts hold, or say that they are none.
fn what_other_suites_only_check_runs(asked: Compiler) {
    let programs = [
        (Suite::Mir, &["loops", "branches", "defer", "structs"][..]),
        (Suite::Check, &["statements"]),
    ];
    let others = [
        (
            Suite::Check,
            &["empty", "control", "operators", "tuples"][..],
        ),
        (Suite::Mir, &["straight"]),
    ];
    let each = |(suite, names): (Suite, &[&'static str])| {
        let names = names.iter();
        names.map(|name| (suite, *name)).collect::<Vec<_>>()
    };
    let program = |(suite, name): (Suite, &str)| {
        let path = suite.corpus().folder.join(format!("{name}.hype"));
        let group = asked.place(&format!("lowered_{}", suite.name()));
        Program::of_case(&group, name, &fs::read_to_string(path).unwrap())
    };
    side_by_side(&programs.map(each).concat(), |_, &case| {
        let program = program(case);
        for (target, mut run) in program.everywhere(asked) {
            assert_eq!(
                ended(&mut run, &program.above),
                printed(""),
                "{case:?} {target}"
            );
        }
    });
    side_by_side(&others.map(each).concat(), |_, &case| {
        let program = program(case);
        let run = asked.run(&program.folder(), &["build"]);
        let says = "src/main.hype: error: no `fn main`\n";
        assert_eq!((run.end, &*run.stderr), (End::Status(1), says), "{case:?}");
    });
}

/// The files of a case are the same package on the standard input as on the disk, right or wrong.
fn a_case_on_the_standard_input_is_the_one_on_the_disk(asked: Compiler) {
    const PACKAGE: &str = "//- package.hon\nPackage(name: \"corpus.a\")\n";
    const MAIN: &str = "//- src/main.hype\nfn main() -> u8 { 7 }\n";
    let main_of = |given: &str| format!("{PACKAGE}{given}{MAIN}");
    let main_with = |field: &str, given: &str| {
        let package = PACKAGE.replace(")\n", &format!(", {field})\n"));
        format!("{package}{given}{MAIN}")
    };
    let made = [
        main_of(""),
        // No module, no `src`, and no manifest of a dependency, or of another folder of the disk.
        format!("{PACKAGE}//- src/other.hype\n"),
        String::from(PACKAGE),
        main_with("dependencies: (b: Path(\"b\"))", ""),
        main_with("dependencies: (b: Path(\"src\"))", ""),
        main_with("dependencies: (b: Path(\"{repo}/tests\"))", ""),
        main_with(
            "dependencies: (b: Path(\"./src/../b/.\"))",
            "//- b/package.hon\nPackage(name: \"corpus.b\")\n\
             //- b/src/x/y.hype\n\
             //- b/src/x/z.hype\n",
        ),
        main_with(
            "dependencies: (b: Path(\"b\"))",
            "//- b/package.hon\nPackage(name: \"corpus.b\", dependencies: (a: Path(\"..\")))\n\
             //- b/src/x.hype\n",
        ),
        main_of("//- workspace.hon\nWorkspace(members: (here: \".\", gone: \"gone\"))\n"),
        main_of(
            "//- workspace.hon\nWorkspace(members: (b: \"b\", here: \".\"))\n\
             //- b/package.hon\nPackage(name: \"corpus.b\")\n\
             //- b/src/x.hype\n",
        ),
        main_of("//- src/not-a-name.hype\n//- src/.hidden.hype\nx\n//- src/other.txt\nx\n"),
    ];
    let mut cases: Vec<(String, String)> = made
        .into_iter()
        .enumerate()
        .map(|(nth, text)| (format!("made_{nth}"), text))
        .collect();
    let made_count = cases.len();
    for path in Suite::Run.corpus().cases() {
        let text = fs::read_to_string(&path).unwrap();
        if text.matches("package.hon\n").count() > 1 {
            let name = path.file_stem().unwrap().to_str().unwrap();
            cases.push((String::from(name), text));
        }
    }
    assert!(cases.len() > made_count);
    let group = asked.place("given");
    let ends = side_by_side(&cases, |_, (name, text)| {
        let case = Fixture::parse(name, text);
        let folder = Program::of_fixture(&group, name, &case).folder();
        let given = Program::given("", &case);
        let args = ["check", "--dump", "mir", "--target", *HOST];
        let check = || {
            let mut check = asked.command();
            check.args(args);
            check
        };
        let of_disk = ended(&mut check(), &folder);
        let of_given = fed(check().arg("--stdin"), &NOWHERE, given.as_bytes());
        assert_eq!(of_given, of_disk, "{name}");
        if asked != Compiler::InHype {
            let of_given = asked.interpret_given(*HOST, &given, Duration::from_mins(1));
            let of_disk = ended(asked.runner(*HOST).arg("."), &folder);
            assert_eq!(of_given, of_disk, "{name}");
        }
        of_given.end
    });
    let is_right = ends.iter().map(|end| *end == End::Status(0));
    assert_eq!(
        is_right.take(made_count).collect::<Vec<_>>(),
        [
            true, true, false, false, false, false, true, false, false, true, false
        ]
    );
    assert!(fs::read_dir(&*NOWHERE).unwrap().next().is_none());
}

/// A text that is no case is told from one with nothing wrong.
fn what_is_no_case_is_refused(asked: Compiler) {
    let unmarked = "a line `//- ` with a path in the current folder is to start each file";
    for (text, says) in [
        (&b""[..], unmarked),
        (b"fn main() { }\n", unmarked),
        (b"\n//- package.hon\n", unmarked),
        (b"//- /package.hon\n", unmarked),
        (b"//- ../package.hon\n", unmarked),
        (b"//- C:package.hon\n", unmarked),
        (b"//- src/main.hype/\n", unmarked),
        (b"//- \n", unmarked),
        (b"//- package.hon\n\xff\n", "not UTF-8"),
    ] {
        let told = format!("<stdin>: error: {says}\n");
        let mut check = asked.command();
        let run = fed(check.args(["check", "--stdin"]), &NOWHERE, text);
        assert_eq!(run, gave(1, "", &told), "{}", text.escape_ascii());
        if asked != Compiler::InHype {
            let run = fed(asked.runner(*HOST).arg("--stdin"), &NOWHERE, text);
            assert_eq!(run, gave(2, "", &told), "{}", text.escape_ascii());
        }
    }
}

/// The programs whose result is their target's: each is built for every target and, where it builds, run in the interpreter
/// for it, with a part of the `.out` each. Where this machine is the target, the executable runs to what the interpreter gives, but
/// where that refuses to: it alone knows the types of the functions it answers. `hype` has none, so for it the parts are what the case says.
fn target(asked: Compiler) {
    let corpus = Suite::Target.corpus();
    corpus.check(mode(asked), cases_of(&[asked]), |case, text| {
        let program = Program::of_case(&asked.place("target"), case, text);
        let Program { above, name } = &program;
        let said = corpus.folder.join(case).with_extension("out");
        let said = fs::read_to_string(said).unwrap_or_default();
        let mut out = String::new();
        let mut is_built_once = false;
        for (target, _) in TARGETS {
            let built = program.build_for(asked, target);
            let is_built = built.end == End::Status(0);
            writeln!(out, "=== {target}: build").unwrap();
            out.push_str(&transcript(built));
            if !is_built {
                continue;
            }
            is_built_once = true;
            let start = format!("=== {target}: interpret\n");
            let interpreted = if asked == Compiler::InHype {
                let part = said.split_once(&start).map_or("", |(_, part)| part);
                String::from(part.split_once("=== ").map_or(part, |(part, _)| part))
            } else {
                transcript(ended(&mut program.run_by(asked, target), above))
            };
            let is_refused = interpreted.contains("error: the interpreter ");
            if target == *HOST && !is_refused {
                let native = transcript(ended(&mut program.native(), above));
                assert!(
                    native == interpreted,
                    "{name}:\n{native}interpreted:\n{interpreted}"
                );
            }
            out.push_str(&start);
            out.push_str(&interpreted);
        }
        // One target may have no such library, and what none builds is a broken case.
        assert!(is_built_once, "{name} is built for no target:\n{out}");
        vec![Outcome {
            extension: "out",
            text: out,
        }]
    });
}

/// The programs that are no executable, whatever the target.
fn build(asked: Compiler) {
    check_programs(asked, Suite::Build, |program| {
        let builds = TARGETS.map(|(target, _)| (target, program.build_for(asked, target)));
        let [(first, expected), others @ ..] = &builds;
        for (target, built) in others {
            let name = &program.name;
            assert!(
                built == expected,
                "{name}, for {target}, and expected is what it gives for {first}:{}",
                first_difference(built.clone(), expected.clone())
            );
        }
        expected.clone()
    });
}

/// The packages of `examples` that need no network run as their comments say. In the interpreter
/// alone, which writes nothing into the folder: `tests/cases/run` holds an executable to the same.
#[test]
fn the_examples_run() {
    let examples = repository().join("examples");
    assert_eq!(
        Compiler::InC.run_program(&examples, &["tour"]),
        Run {
            end: End::Status(0),
            // 6, 3, 10, 5, 16, 8, 4, 2, 1. The room is 4 + 2 by 3 + 2, and 5 * 5 <= 30 < 6 * 6. The shapes
            // are a circle of 3.14, the room and a square of 25.
            stdout: String::from(
                "fib 0 is 0\nfib 1 is 1\nfib 2 is 1\nfib 3 is 2\nfib 4 is 3\nfib 5 is 5\nfib 6 is 8\n\
                 fib 7 is 13\nfib 8 is 21\nfib 9 is 34\nfib 10 is 55\n8 steps from 6 to 1\n\
                 the room is 6 by 5, and a square of 5 fits its area\n\
                 5by5 is no rectangle: not a number, at byte 4\n3 shapes of 58.14 in all\n",
            ),
            stderr: String::new(),
        }
    );
    assert_eq!(
        Compiler::InC.run_program(&examples, &["overflow"]),
        Run {
            end: End::Status(101),
            // 27 * 3 + 1 is 82, its half 41, 41 * 3 + 1 is 124, and 47 * 3 is 141.
            stdout: String::from("27\n82\n41\n124\n62\n31\n94\n47\n"),
            stderr: String::from("src/main.hype:16:17: panic: integer overflow\n"),
        }
    );
}

/// The checks of a suite whose cases may be wrong, each alone, for the first target.
fn checks_apart(suite: Suite, dump: &'static str) -> Vec<Check> {
    let cases = cases("self/together", &suite.corpus()).into_iter();
    let checks = cases.map(|case| Check {
        files: Files::On(case.folder),
        package: String::from("."),
        dump,
        target: TARGETS[0].0,
        expects: Expects::Read,
    });
    checks.collect()
}

/// The checks of a suite whose cases have nothing wrong, for the first target: of the packages that say no more than
/// their names and that they have `unsafe` code as one workspace, which has the library read once, and of every other
/// alone.
fn checks_together(suite: Suite) -> Vec<Check> {
    let (together, alone): (Vec<_>, Vec<_>) = cases("self/together", &suite.corpus())
        .into_iter()
        .partition(|case| case.is_plain);
    let root = together[0].folder.parent().unwrap();
    let members: Vec<String> = together
        .iter()
        .map(|case| case.folder.file_name().unwrap().to_str().unwrap())
        .map(|name| format!("    case_{name}: \"{name}\",\n"))
        .collect();
    let text = format!("Workspace(members: (\n{}))\n", members.concat());
    fs::write(root.join("workspace.hon"), text).unwrap();
    let folders = alone.iter().map(|case| case.folder.as_path());
    let checks = folders.chain([root]).map(|folder| Check {
        files: Files::On(folder.to_path_buf()),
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
    Suite::Ir.corpus().check(
        Mode::from_env(),
        cases_of(&[Compiler::InHype]),
        |case, text| {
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
        },
    );
}

/// Each shader, which the compiler in Hype alone writes, or why it is not written: as a program has it, and as the tests have it where
/// the case is named `checked…`.
#[test]
#[ignore = "`cargo gate-self` runs it"]
fn spirv() {
    Suite::Spirv.corpus().check(
        Mode::from_env(),
        cases_of(&[Compiler::InHype]),
        |case, text| {
            let Program { above, name } = Program::of_case("spirv", case, text);
            let [spirv, metal] = if case.starts_with("checked") {
                ["spirv-test", "metal-test"]
            } else {
                ["spirv", "metal"]
            };
            let run = hype(&above, &["check", "--dump", spirv, &name]);
            match run.end {
                End::Status(0) => {
                    let metal = hype(&above, &["check", "--dump", metal, &name]);
                    assert_eq!(metal.end, End::Status(0), "{case}: {}", metal.stderr);
                    vec![
                        Outcome {
                            extension: "spirv",
                            text: run.stdout,
                        },
                        Outcome {
                            extension: "metal",
                            text: metal.stdout,
                        },
                    ]
                }
                End::Status(1) => vec![Outcome {
                    extension: "err",
                    text: run.stderr,
                }],
                end => panic!("{case}: {end}\n{}", run.stderr),
            }
        },
    );
}

/// No workspace has them, as `library/tls/tests/inside.py` puts each together. Their tests need what the gate does not
/// ask for, so nothing else says here that one no longer builds.
#[test]
#[ignore = "`cargo gate-self` runs it"]
fn the_programs_beside_the_source_of_a_package_have_no_error() {
    let tests = repository().join("library/tls/tests");
    let manifest = fs::read_to_string(tests.join("inside/package.hon")).unwrap();
    let marks = "../../crypto/tests/timing/src/marks.hype";
    let programs: [&[&str]; 2] = [&["bogo/main.hype"], &["timing/main.hype", marks]];
    side_by_side(&programs, |_, modules| {
        let package = SCRATCH.folder(
            modules[0].split_once('/').unwrap().0,
            &[("package.hon", with_root(&manifest).as_bytes())],
        );
        let sources = package.join("src");
        copy_tree(&repository().join("library/tls/src"), &sources, 0);
        for module in *modules {
            let from = tests.join(module);
            fs::copy(&from, sources.join(from.file_name().unwrap())).unwrap();
        }
        assert_eq!(hype(&package, &["check"]), printed(""), "{modules:?}");
    });
}

/// The errors, the warnings and the bodies of each case, and of whole packages: some wrong, and the
/// library for each target.
#[test]
#[ignore = "`cargo gate-self` runs it"]
fn a_package_is_checked_as_the_bootstrap_checks_it() {
    let mut checks = Vec::new();
    let root = repository_beside("self/of-both");
    // Where the repository has them, as one names the library by its path.
    let packages = root.join("tests/cases/packages");
    copy_tree(&beside::packages(), &packages, 0);
    // Building core on its own exposes its typed bodies. Methods generated directly as MIR,
    // such as the built-in Show for an integer, have no source body to print there.
    checks.push(Check {
        files: Files::On(root.clone()),
        package: String::from("library/core"),
        dump: "hir",
        target: TARGETS[0].0,
        expects: Expects::Dump,
    });
    for (target, _) in TARGETS {
        for package in ["library/core", "library/std"] {
            checks.push(Check {
                files: Files::On(root.clone()),
                package: String::from(package),
                dump: "mir",
                target,
                expects: Expects::Dump,
            });
        }
    }
    for entry in fs::read_dir(&packages).unwrap() {
        checks.push(Check {
            files: Files::On(packages.clone()),
            package: entry.unwrap().file_name().into_string().unwrap(),
            dump: "hir",
            target: TARGETS[0].0,
            expects: Expects::Read,
        });
    }
    // A member alone, whose `core` the workspace has.
    checks.push(Check {
        files: Files::On(packages),
        package: String::from("own_core/app"),
        dump: "mir",
        target: TARGETS[0].0,
        expects: Expects::Dump,
    });
    checks.extend(checks_apart(Suite::Build, "mir"));
    for suite in [Suite::Run, Suite::Target, Suite::Interpret] {
        checks.extend(checks_together(suite));
    }
    hold(&checks);
}

/// The same seeds give the same results with every compiler. Hype also builds the async form.
#[test]
#[ignore = "`cargo gate-self` runs it"]
fn programs_made_at_random_do_the_same() {
    const PROGRAMS: u64 = 8;
    /// Checking the library is most of what a build of one seed costs.
    const SEEDS_PER_PROGRAM: u64 = 8;
    let Some(sweep) = Sweep::of(&Compiler::BOTH) else {
        return;
    };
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
        let expected = run(PEER.compiler(), &plain);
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
    sweep.keep();
}
