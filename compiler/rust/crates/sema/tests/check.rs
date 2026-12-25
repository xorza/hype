//! The checker's tests, through what `check` sees of it: the errors as they print, each
//! body with its types, and the blocks it is lowered to.

use std::path::Path;
use std::sync::LazyLock;
use std::thread;

use corpus::{
    Fixture, FixturePackage, Half, Mode, Mutator, Outcome, Suite, hype_files, repository,
    side_by_side,
};
use sema::{Machine, PackageId, PackagePlace, Program, Role};
use source::SourceFile;
use syntax::{Ast, Tokens};
use target::Target;

/// A program checked, and the bodies it checked as text.
struct Checked {
    program: Program,
    package: PackageId,
    hir: String,
}

/// The program of a case's text, checked.
fn checked(text: &str) -> Checked {
    checked_fixture(&Fixture::parse("case", text))
}

/// The program of a case, checked with the repository's `core`, as the driver has it, where no
/// package of the case is that.
fn checked_fixture(fixture: &Fixture<'_>) -> Checked {
    let is_core = |package: &FixturePackage<'_>| package.manifest.contains("\"hype.core\"");
    let core = if fixture.packages().iter().any(is_core) {
        &[][..]
    } else {
        &CORE
    };
    checked_with_core(fixture, core)
}

/// The files of `library/core`, each by its path there, the manifest first.
static CORE: LazyLock<Vec<(String, String)>> = LazyLock::new(|| {
    let mut files = vec![String::from("package.hype")];
    files.extend(
        hype_files()
            .iter()
            .filter_map(|path| path.strip_prefix("library/core/src/"))
            .map(|path| format!("src/{path}")),
    );
    let folder = repository().join("library/core");
    let read = |path: String| {
        let text = std::fs::read_to_string(folder.join(&path)).unwrap();
        (path, text)
    };
    files.into_iter().map(read).collect()
});

/// The program of a case, checked with the package of the files `core`, where there are any: a
/// manifest names a dependency by the last part of its path.
fn checked_with_core(fixture: &Fixture<'_>, core: &[(String, String)]) -> Checked {
    let file = |name: String, text: &str| SourceFile::new(name, String::from(text)).unwrap();
    let mut program = Program::new(Target::from_name("aarch64-linux").unwrap());
    let fixtures = fixture.packages();
    let mut packages = Vec::new();
    for package in &fixtures {
        let id = program.add_package(
            file(package.manifest_path(), &package.manifest),
            if package.folder.is_empty() {
                PackagePlace::ALONE
            } else {
                PackagePlace {
                    workspace: None,
                    role: Role::Dependency,
                }
            },
        );
        for module in &package.modules {
            let path: Vec<&str> = module.path.split('.').collect();
            program.add_module(id, &path, file(package.module_path(module), module.text));
        }
        packages.push(id);
    }
    if let Some(((path, manifest), modules)) = core.split_first() {
        let place = PackagePlace {
            workspace: None,
            role: Role::Dependency,
        };
        let core = program.add_package(file(format!("hype.core/{path}"), manifest), place);
        for (path, text) in modules {
            let module = path.strip_prefix("src/").unwrap();
            let module = module.strip_suffix(".hype").unwrap();
            let names: Vec<&str> = module.split('/').collect();
            program.add_known_module(core, &names, file(format!("hype.core/{path}"), text));
        }
    }
    for &from in &packages {
        let Ok(manifest) = program.package(from).manifest() else {
            continue;
        };
        // One that names no folder of the case, as a mutation makes, is missing.
        let edges: Vec<_> = manifest
            .dependencies()
            .iter()
            .filter_map(|dependency| {
                let folder = dependency.path.rsplit('/').next().unwrap();
                let at = fixtures.iter().position(|it| it.folder == folder)?;
                (packages[at] != from).then_some((dependency.name, packages[at]))
            })
            .collect();
        for (name, to) in edges {
            program.add_dependency(from, name, to);
        }
    }
    let mut hir = String::new();
    program.check_with_hir(&mut hir);
    Checked {
        program,
        package: packages[0],
        hir,
    }
}

impl Checked {
    /// The errors and the warnings as they print.
    fn errors(&self) -> String {
        let mut out = String::new();
        for diagnostic in self.program.diagnostics() {
            diagnostic.render(self.program.files(), &mut out);
        }
        out
    }
}

/// The errors of a fixture, as they print.
fn errors(fixture: &str) -> String {
    checked(fixture).errors()
}

/// The first line of each error of a fixture.
fn messages(fixture: &str) -> Vec<String> {
    let errors = errors(fixture);
    let lines = errors.lines().filter(|line| line.contains(": error: "));
    lines.map(String::from).collect()
}

/// The bodies of a fixture that has no error.
fn hir(fixture: &str) -> String {
    let checked = checked(fixture);
    assert_eq!(checked.errors(), "", "{fixture}");
    checked.hir
}

/// The name of the case in the file `file`.
fn case_name(file: &str) -> &str {
    file.strip_suffix(".hype").unwrap()
}

/// The cases this compiler leaves no file of out.
const OF_BOTH: Half = Half::OfBoth(Tokens::leaves_out);

#[test]
fn check() {
    let corpus = Suite::Check.corpus().of(OF_BOTH);
    corpus.check(Mode::from_env(), |name, text| {
        let checked = checked_fixture(&Fixture::parse(case_name(name), text));
        let errors = checked.errors();
        let mut outcomes = Vec::new();
        if checked.program.is_sound() {
            outcomes.push(Outcome {
                extension: "hir",
                text: checked.hir,
            });
        }
        if !errors.is_empty() {
            outcomes.push(Outcome {
                extension: "err",
                text: errors,
            });
        }
        outcomes
    });
}

/// What the lowering makes of each body: the blocks it runs in.
#[test]
fn mir() {
    let corpus = Suite::Mir.corpus().of(OF_BOTH);
    corpus.check(Mode::from_env(), |name, text| {
        let checked = checked_fixture(&Fixture::parse(case_name(name), text));
        assert_eq!(checked.errors(), "", "{text}");
        let mut text = String::new();
        checked.program.dump_mir(&mut text);
        vec![Outcome {
            extension: "mir",
            text,
        }]
    });
}

/// A method called through its type is the call the dot is short for, `self` its first
/// argument: the two bodies are one.
#[test]
fn a_method_called_through_its_type_is_the_call_of_its_dot() {
    let checked = checked(
        "struct Pack { weight: u32 }
struct Player { hp: i32, pack: Pack }
impl Player {
    fn heal(self: &mut Self, by: i32) { self.hp += by }
    fn hp(self: &Self) -> i32 { self.hp }
    fn retire(self: Self) -> Pack { self.pack }
}
fn through_its_type(mut p: Player, w: &mut Player) -> Pack {
    Player.heal(&mut p, 5)
    Player.heal(w, Player.hp(w))
    Player.retire(p.move())
}
fn through_a_value(mut p: Player, w: &mut Player) -> Pack {
    p.heal(5)
    w.heal(w.hp())
    p.retire()
}",
    );
    assert_eq!(checked.errors(), "");
    let mut mir = String::new();
    checked.program.dump_mir(&mut mir);
    let body = |name: &str| {
        let (_, body) = mir.split_once(&format!("main.{name}\n")).unwrap();
        // The next function's path starts a line, where a call's stands inside one.
        let end = body.find("\nmain.").map_or(body.len(), |end| end + 1);
        String::from(&body[..end])
    };
    let through_its_type = body("through_its_type");
    assert!(through_its_type.contains("call main.Player.heal("));
    assert_eq!(through_its_type, body("through_a_value"));
}

/// How many mutants parsed, and so reached the checker, and how many of them ran.
#[derive(Debug, Clone, Copy, Default)]
struct Reached {
    checked: usize,
    ran: usize,
}

/// A mutant of a case is checked whatever it says, and one with nothing wrong is run: no
/// text makes a stage panic.
#[test]
fn any_program_that_parses_is_checked_and_run() {
    let mut cases = Vec::new();
    for suite in [Suite::Check, Suite::Mir] {
        cases.extend(suite.corpus().of(OF_BOTH).cases());
    }
    let reached = side_by_side(&cases, |nth, case| check_mutants(case, nth));
    let checked: usize = reached.iter().map(|reached| reached.checked).sum();
    let ran: usize = reached.iter().map(|reached| reached.ran).sum();
    // About a seventh of the mutants parse; far fewer would be a test of the parser alone.
    assert!(checked > 1000, "{checked}");
    // About one in twenty of those has nothing wrong and a `main`.
    assert!(ran > 50, "{ran}");
}

/// Checks the mutants of the case at `path`, the `nth` of all, and runs those with nothing
/// wrong. They are the same whichever thread takes the case. None has `core`, which would take
/// longer than all else: a case that needs its items declares them.
fn check_mutants(path: &Path, nth: usize) -> Reached {
    const MUTANTS_PER_FILE: usize = 150;
    /// More steps than a case takes, and few enough for a mutant that never ends.
    const FUEL: u64 = 10_000;
    /// Odd, so that no case's multiple of it is zero.
    const SEED: u64 = 0x9e37_79b9_7f4a_7c15;
    let nth = u64::try_from(nth).unwrap();
    let mut reached = Reached::default();
    let mut mutator = Mutator::new(SEED.wrapping_mul(nth + 1));
    let mut out = String::new();
    let case = std::fs::read_to_string(path).unwrap();
    let fixture = Fixture::parse("case", &case);
    for nth in 0..fixture.files().len() {
        for mutant in 0..MUTANTS_PER_FILE {
            // One change to one file: a second rarely leaves a text that parses.
            let mut text = String::from(fixture.files()[nth].1);
            if mutant % 2 == 0 {
                mutator.mutate(&mut text);
            } else {
                mutator.edit_line(&mut text);
            }
            let changed = fixture.with_text(nth, &text);
            let Checked {
                program, package, ..
            } = checked_with_core(&changed, &[]);
            let mut files = program.files().ids();
            reached.checked += usize::from(files.all(|file| program.ast(file).errors().is_empty()));
            out.clear();
            let diagnostics = program.diagnostics();
            for diagnostic in &diagnostics {
                diagnostic.render(program.files(), &mut out);
            }
            // Every body with nothing wrong was lowered as it was checked.
            program.dump_mir(&mut out);
            if let (true, Some(entry)) = (diagnostics.is_empty(), program.entry(package)) {
                // It ends somehow, or stops at the first external call.
                let outcome = Machine::new(FUEL, u32::MAX).call(&program, entry);
                let is_safe = changed
                    .files()
                    .iter()
                    .all(|(_, text)| !text.contains("unsafe"));
                if is_safe {
                    assert!(
                        !matches!(outcome, sema::Outcome::Undefined { .. }),
                        "{outcome:?}:\n{text}"
                    );
                }
                reached.ran += 1;
            }
        }
    }
    reached
}

#[test]
fn a_program_with_a_syntax_error_is_not_checked() {
    // `other` holds a type error, which is found once `main` parses.
    let other = "//- other\nfn g() -> i32 { true }\n";
    assert_eq!(
        messages(&format!("fn f( {{ }}\n{other}")),
        ["src/main.hype:1:7: error: expected a name, found `{`"]
    );
    assert_eq!(
        messages(&format!("fn f() {{ }}\n{other}")),
        ["src/other.hype:1:17: error: expected `i32`, found `bool`"]
    );
    // A manifest that does not parse stops the check as well.
    assert_eq!(
        messages(&format!(
            "//- package\nunsafe true\n//- main\nfn f() {{ }}\n{other}"
        )),
        ["package.hype:1:8: error: expected `=`, found `true`"]
    );
}

#[test]
fn a_manifest_that_is_wrong_refuses_nothing() {
    // The key's value is wrong, so whether unsafe code is allowed is not known.
    let package = "//- package\nname = \"corpus.case\"\nunsafe = 1\n//- main\n";
    let code = "unsafe extern fn f()\nfn g() { unsafe { f() } }\nfn h() -> i32 { true }\n";
    assert_eq!(
        messages(&format!("{package}{code}")),
        [
            "package.hype:2:10: error: expected `true` or `false`",
            "src/main.hype:3:17: error: expected `i32`, found `bool`",
        ]
    );
    let refused = "this package does not allow unsafe code: its manifest has no `unsafe = true`";
    assert_eq!(
        messages(code),
        [
            format!("src/main.hype:1:18: error: {refused}"),
            format!("src/main.hype:2:10: error: {refused}"),
            String::from("src/main.hype:3:17: error: expected `i32`, found `bool`"),
        ]
    );
    for allowed in ["unsafe = true\n", "unsafe = false\n"] {
        let package = format!("//- package\nname = \"corpus.case\"\n{allowed}");
        let count = messages(&format!("{package}//- main\n{code}")).len();
        assert_eq!(
            count,
            if allowed.contains("true") { 1 } else { 3 },
            "{allowed}"
        );
    }
}

#[test]
fn a_program_with_no_module_has_no_error() {
    assert_eq!(
        errors("//- package\nname = \"corpus.case\"\nunsafe = true\n"),
        ""
    );
    assert_eq!(hir(""), "");
}

#[test]
#[should_panic(expected = "a program is checked once")]
fn a_second_check_is_refused() {
    checked("fn f() { }").program.check();
}

#[test]
#[should_panic(expected = "a checked program takes no module")]
fn a_module_after_the_check_is_refused() {
    let mut program = Program::new(Target::from_name("aarch64-linux").unwrap());
    let file = |name: &str, text: &str| SourceFile::new(name.into(), text.into()).unwrap();
    let package = program.add_package(
        file("package.hype", "name = \"corpus.case\""),
        PackagePlace::ALONE,
    );
    program.check();
    program.add_module(package, &["main"], file("src/main.hype", ""));
}

/// The stack a check of the deepest tree the parser builds is given here, parsing it
/// included: a sixteenth of the driver's thread, and more than twice what the check takes at
/// the test profile.
const STACK_BYTES: usize = 512 * 1024;

#[test]
fn the_deepest_tree_is_checked_on_a_small_stack() {
    fn nest(depth: usize, open: &str, inner: &str, close: &str) -> String {
        format!("{}{inner}{}", open.repeat(depth), close.repeat(depth))
    }
    // Each form that nests or chains, by how many times it does.
    let forms: [fn(usize) -> String; 12] = [
        |depth| nest(depth, "0 + (", "a", ")"),
        |depth| nest(depth, "-!", "a", ""),
        |depth| nest(depth, "{ ", "a", " }"),
        |depth| nest(depth, "f(", "a", ")"),
        |depth| nest(depth, "if a > 0 { ", "a", " } else { 0 }"),
        |depth| nest(depth, "if a > 0 { 0 } else ", "{ a }", ""),
        |depth| nest(depth, "a + ", "a", ""),
        |depth| format!("a{}", " + a".repeat(depth)),
        |depth| format!("{{ {}\na }}", nest(depth, "loop { ", "return a", " }")),
        |depth| {
            format!(
                "{{ {}\na }}",
                nest(depth, "while a > 0 { ", "return a", " }")
            )
        },
        |depth| nest(depth, "S(s: ", "a", ").s"),
        |depth| {
            format!(
                "{{ mut s = S(s: a)\n{}s.s = a\na }}",
                nest(depth, "{ ", "", " }\n")
            )
        },
    ];
    let check = move || {
        for (nth, form) in forms.into_iter().enumerate() {
            let fixture = |depth: usize| {
                let body = form(depth);
                format!("struct S {{ s: i32 }}\nfn f(a: i32) -> i32 {{ {body} }}\n")
            };
            // As deep as the parser lets the form go.
            let parses = |depth: &usize| Ast::parse(&fixture(*depth)).errors().is_empty();
            let depth = (1..=256).rev().find(parses);
            let depth = depth.unwrap_or_else(|| panic!("form {nth} never parses"));
            assert!(depth >= 64, "form {nth}: {depth}");
            assert_eq!(errors(&fixture(depth)), "", "form {nth} at {depth}");
        }
    };
    let checker = thread::Builder::new().stack_size(STACK_BYTES);
    checker.spawn(check).unwrap().join().unwrap();
}
