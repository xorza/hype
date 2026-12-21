//! The checker's tests, through what `hype check` sees of it: the errors as they print, each
//! body with its types, and the blocks it is lowered to.

use std::path::Path;

use hype_corpus::{Corpus, Fixture, Mode, Mutator, Outcome};
use hype_sema::{Machine, PackageId, Program};
use hype_source::SourceFile;
use hype_syntax::Ast;

/// A program checked, and the bodies it checked as text.
struct Checked {
    program: Program,
    package: PackageId,
    hir: String,
}

/// The program of a fixture, checked: the file `package` is the manifest, which names the
/// package alone with none, and every other file is the module of that path, the first one `main`.
fn checked(fixture: &str) -> Checked {
    checked_files(Fixture::parse(fixture, "main").files())
}

/// The program of a fixture's files, each a name and a text, checked.
fn checked_files(files: &[(&str, &str)]) -> Checked {
    let file = |name: String, text: &str| SourceFile::new(name, String::from(text)).unwrap();
    let manifest = files.iter().find(|(name, _)| *name == "package");
    let manifest = manifest.map_or("name = \"corpus.case\"\n", |(_, text)| text);
    let mut program = Program::default();
    let package = program.add_package(file(String::from("package.hype"), manifest));
    for &(name, text) in files {
        if name != "package" {
            let path: Vec<&str> = name.split('.').collect();
            let name = format!("src/{}.hype", path.join("/"));
            program.add_module(package, &path, file(name, text));
        }
    }
    let mut hir = String::new();
    program.check_with_hir(&mut hir);
    Checked {
        program,
        package,
        hir,
    }
}

impl Checked {
    /// The errors as they print.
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

#[test]
fn check() {
    let folder = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/check");
    let corpus = Corpus {
        folder: &folder,
        case_extension: "hype",
        expectation_extensions: &["hir", "err"],
    };
    corpus.check(Mode::from_env(), |_, text| {
        let checked = checked(text);
        let errors = checked.errors();
        if errors.is_empty() {
            Outcome {
                extension: "hir",
                text: checked.hir,
            }
        } else {
            Outcome {
                extension: "err",
                text: errors,
            }
        }
    });
}

/// What the lowering makes of each body: the blocks it runs in.
#[test]
fn mir() {
    let folder = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/mir");
    let corpus = Corpus {
        folder: &folder,
        case_extension: "hype",
        expectation_extensions: &["mir"],
    };
    corpus.check(Mode::from_env(), |_, text| {
        let checked = checked(text);
        assert_eq!(checked.errors(), "", "{text}");
        let mut text = String::new();
        checked.program.dump_mir(&mut text);
        Outcome {
            extension: "mir",
            text,
        }
    });
}

/// A mutant of a case is checked whatever it says, and one with nothing wrong is run: no
/// text makes a stage panic.
#[test]
fn any_program_that_parses_is_checked_and_run() {
    const MUTANTS_PER_FILE: usize = 200;
    /// More steps than a case takes, and few enough for a mutant that never ends.
    const FUEL: u64 = 10_000;
    let mut mutator = Mutator::new(0x9e37_79b9_7f4a_7c15);
    // How many mutants parsed, and so reached the checker, and how many of them ran.
    let (mut checked, mut ran) = (0_usize, 0_usize);
    let mut out = String::new();
    for folder in ["tests/check", "tests/mir"] {
        let folder = Path::new(env!("CARGO_MANIFEST_DIR")).join(folder);
        let corpus = Corpus {
            folder: &folder,
            case_extension: "hype",
            expectation_extensions: &[],
        };
        for path in corpus.cases() {
            let case = std::fs::read_to_string(path).unwrap();
            let fixture = Fixture::parse(&case, "main");
            for nth in 0..fixture.files().len() {
                for _ in 0..MUTANTS_PER_FILE {
                    // One change to one file: a second rarely leaves a text that parses.
                    let mut text = String::from(fixture.files()[nth].1);
                    mutator.mutate(&mut text);
                    let mut files = fixture.files().to_vec();
                    files[nth].1 = &text;
                    let Checked {
                        program, package, ..
                    } = checked_files(&files);
                    let mut files = program.files().ids();
                    checked += usize::from(files.all(|file| program.ast(file).errors().is_empty()));
                    out.clear();
                    let diagnostics = program.diagnostics();
                    for diagnostic in &diagnostics {
                        diagnostic.render(program.files(), &mut out);
                    }
                    // Every body with nothing wrong was lowered as it was checked.
                    program.dump_mir(&mut out);
                    let runs = diagnostics.is_empty() && program.not_run_yet().is_none();
                    if let (true, Some(entry)) = (runs, program.entry(package)) {
                        // It ends somehow, or stops at the first external call.
                        let _outcome = Machine::new(FUEL, u32::MAX).call(&program, entry);
                        ran += 1;
                    }
                }
            }
        }
    }
    // About a seventh of the mutants parse; far fewer would be a test of the parser alone.
    assert!(checked > 1000, "{checked}");
    // About one in twenty of those has nothing wrong and a `main`.
    assert!(ran > 50, "{ran}");
}

#[test]
fn a_program_with_a_reference_is_checked_and_does_not_run_yet() {
    let refusal = |fixture: &str| {
        let checked = checked(fixture);
        assert_eq!(checked.errors(), "", "{fixture}");
        let refusal = checked.program.not_run_yet()?;
        let mut out = String::new();
        refusal.render(checked.program.files(), &mut out);
        Some(out)
    };
    assert_eq!(refusal("struct S { }\nfn main() { S().drop() }"), None);
    // A method that takes its value holds no reference.
    assert_eq!(
        refusal("struct S { }\nimpl S { fn f(self: Self) { } }\nfn main() { S().f() }"),
        None
    );
    let message = "error: the compiler checks a reference and does not run it yet";
    // An expression: the `&a` in column 12 of the second line.
    assert_eq!(
        refusal("fn main() { let a = 1_u8\n  let n = *&a }").unwrap(),
        format!("src/main.hype:2:12: {message}\n  let n = *&a }}\n           ^^\n")
    );
    // A binding nothing reads: the parameter `r`.
    assert_eq!(
        refusal("fn f(r: &u8) { }\nfn main() { }").unwrap(),
        format!("src/main.hype:1:6: {message}\nfn f(r: &u8) {{ }}\n     ^\n")
    );
    // A result alone: the function's name.
    assert_eq!(
        refusal("fn main() { }\nfn never() -> &u8 { loop { } }").unwrap(),
        format!("src/main.hype:2:4: {message}\nfn never() -> &u8 {{ loop {{ }} }}\n   ^^^^^\n")
    );
    // The first body that holds one, in the order declared: `g`, not `f` after it.
    assert_eq!(
        refusal("fn main() { }\nfn g(a: &u8) { }\nfn f(b: &u8) { }").unwrap(),
        format!("src/main.hype:2:6: {message}\nfn g(a: &u8) {{ }}\n     ^\n")
    );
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
    let mut program = Program::default();
    let file = |name: &str, text: &str| SourceFile::new(name.into(), text.into()).unwrap();
    let package = program.add_package(file("package.hype", "name = \"corpus.case\""));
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
        |depth| nest(depth, "(", "a", ")"),
        |depth| nest(depth, "-", "a", ""),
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
    let checker = std::thread::Builder::new().stack_size(STACK_BYTES);
    checker.spawn(check).unwrap().join().unwrap();
}
