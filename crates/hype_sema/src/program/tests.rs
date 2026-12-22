use alloc::format;
use alloc::string::ToString;

use hype_source::Span;

use super::*;
use crate::mir::{Callee, Terminator};
use crate::program::adt_region::Variance;
use crate::program::error::{ManifestError, ManifestValue};
use crate::program::manifest::{Dependency, UnsafeCode};
use crate::value::int;
use crate::value::panic_kind::PanicKind;
use crate::value::scalar::{Repr, Scalar};

fn file(name: &str, text: &str) -> SourceFile {
    SourceFile::new(String::from(name), String::from(text)).unwrap()
}

/// A program of one package with this manifest.
fn package(manifest: &str) -> (Program, PackageId) {
    let mut program = Program::new(Target::from_name("aarch64-linux").unwrap());
    let package = program.add_package(file("package.hype", manifest), "program");
    (program, package)
}

/// `manifest` and a line that names its package, after it: what the manifest holds
/// stands where it is written.
fn named(manifest: &str) -> String {
    format!("{manifest}\nname = \"mona.game\"\n")
}

fn unsafe_code(manifest: &str) -> UnsafeCode {
    let (program, package) = package(&named(manifest));
    assert_eq!(program.errors, []);
    program.package(package).manifest().unwrap().unsafe_code()
}

#[test]
fn a_manifest_states_whether_unsafe_code_is_allowed() {
    assert_eq!(unsafe_code(""), UnsafeCode::Refused);
    assert_eq!(unsafe_code("// Nothing set.\n\n"), UnsafeCode::Refused);
    assert_eq!(unsafe_code("unsafe = true"), UnsafeCode::Allowed);
    assert_eq!(unsafe_code("unsafe = false\n"), UnsafeCode::Refused);
}

#[test]
fn a_manifest_names_its_package() {
    for (manifest, expected) in [
        ("name = \"mona.game\"", "game"),
        (
            "version = \"0.3.0\"\nname = \"hype.std\"\nunsafe = true\n",
            "std",
        ),
        // A version is a string, whatever it holds.
        ("name = \"a.b\"\nversion = \"\"", "b"),
        ("name = \"a.b\"\nversion = \"one\\n\"", "b"),
    ] {
        let (program, package) = package(manifest);
        assert_eq!(program.errors, [], "{manifest}");
        let manifest = program.package(package).manifest().unwrap();
        assert_eq!(manifest.name().package(), expected);
    }
}

/// The errors of a manifest that is wrong, its file the program's first.
fn manifest_errors(manifest: &str) -> Vec<ManifestError> {
    let (program, package) = package(manifest);
    assert_eq!(program.package(package).manifest(), Err(Reported(())));
    let file = program.files().ids().next().unwrap();
    program
        .errors
        .iter()
        .map(|error| {
            let &SemaError::Manifest { file: at, error } = error else {
                panic!("{error:?} is no error of a manifest");
            };
            assert_eq!(at, file);
            error
        })
        .collect()
}

#[test]
fn each_wrong_line_of_a_manifest_is_an_error() {
    // `title` is bytes 0..5.
    assert_eq!(
        manifest_errors(&named("title = \"game\"")),
        [ManifestError::UnknownKey {
            at: Span::new(0, 5)
        }]
    );
    // The second `unsafe` is bytes 14..20; which value it has does not matter.
    assert_eq!(
        manifest_errors(&named("unsafe = true\nunsafe = true\n")),
        [ManifestError::DuplicateKey {
            at: Span::new(14, 20)
        }]
    );
    // `1` is byte 9, `(a: true)` bytes 9..18.
    assert_eq!(
        manifest_errors(&named("unsafe = 1")),
        [ManifestError::Expected {
            value: ManifestValue::Bool,
            at: Span::new(9, 10)
        }]
    );
    assert_eq!(
        manifest_errors(&named("unsafe = (a: true)")),
        [ManifestError::Expected {
            value: ManifestValue::Bool,
            at: Span::new(9, 18)
        }]
    );
    // Every line is read: `a` at 0..1, the second `unsafe` at 20..26, `b` at 35..36.
    assert_eq!(
        manifest_errors(&named("a = 1\nunsafe = true\nunsafe = false\nb = 2\n")),
        [
            ManifestError::UnknownKey {
                at: Span::new(0, 1)
            },
            ManifestError::DuplicateKey {
                at: Span::new(20, 26)
            },
            ManifestError::UnknownKey {
                at: Span::new(35, 36)
            },
        ]
    );
    // A key wrong the first time is not set by it.
    assert_eq!(
        manifest_errors(&named("unsafe = 1\nunsafe = true")),
        [ManifestError::Expected {
            value: ManifestValue::Bool,
            at: Span::new(9, 10)
        }]
    );
    // A version is a string of text alone: `1` is byte 10, `true` bytes 10..14, the
    // string with a substitution bytes 10..16. The second `version` is bytes 16..23.
    for (manifest, end) in [
        ("version = 1", 11),
        ("version = true", 14),
        ("version = \"${a}\"", 16),
    ] {
        assert_eq!(
            manifest_errors(&named(manifest)),
            [ManifestError::Expected {
                value: ManifestValue::Str,
                at: Span::new(10, end)
            }],
            "{manifest}"
        );
    }
    assert_eq!(
        manifest_errors(&named("version = \"1\"\nversion = \"1\"")),
        [ManifestError::DuplicateKey {
            at: Span::new(14, 21)
        }]
    );
}

#[test]
fn a_manifest_is_held_to_its_packages_name() {
    // With none, the error is about the file.
    for manifest in [
        "",
        "// Nothing set.\n",
        "unsafe = true\nversion = \"1.0.0\"\n",
    ] {
        assert_eq!(
            manifest_errors(manifest),
            [ManifestError::NoName],
            "{manifest}"
        );
    }
    // No owner and package: the value is bytes 7..end. Nothing, one part, three, a
    // capital, and an escape, which is no letter of a name.
    for (manifest, end) in [
        ("name = \"\"", 9),
        ("name = \"game\"", 13),
        ("name = \"mona.game.extra\"", 24),
        ("name = \"Mona.game\"", 18),
        ("name = \"mona.g\\x61me\"", 21),
    ] {
        assert_eq!(
            manifest_errors(manifest),
            [ManifestError::NameForm {
                at: Span::new(7, end)
            }],
            "{manifest}"
        );
    }
    // No string of text alone.
    for (manifest, end) in [
        ("name = 1", 8),
        ("name = mona.game", 16),
        ("name = \"${a}.b\"", 15),
    ] {
        assert_eq!(
            manifest_errors(manifest),
            [ManifestError::Expected {
                value: ManifestValue::Str,
                at: Span::new(7, end)
            }],
            "{manifest}"
        );
    }
    // One that is wrong does not name the package, and the next one does: the manifest
    // is wrong all the same. A second after one that is right is bytes 15..19.
    assert_eq!(
        manifest_errors("name = \"game\"\nname = \"mona.game\""),
        [ManifestError::NameForm {
            at: Span::new(7, 13)
        }]
    );
    assert_eq!(
        manifest_errors("name = \"a.b\"\nname = \"a.b\""),
        [ManifestError::DuplicateKey {
            at: Span::new(13, 17)
        }]
    );
}

/// The dependencies a manifest names, each as its name, its path and the span of its
/// name.
fn dependencies(manifest: &str) -> Vec<(String, String, Span)> {
    let (program, package) = package(&named(manifest));
    assert_eq!(program.errors, [], "{manifest}");
    let manifest = program.package(package).manifest().unwrap();
    let dependencies = manifest.dependencies().iter();
    let each = |dependency: &Dependency| {
        let name = String::from(&program.symbols[dependency.name]);
        (name, dependency.path.clone(), dependency.at)
    };
    dependencies.map(each).collect()
}

#[test]
fn a_manifest_names_its_dependencies_in_their_order() {
    let entry = |name: &str, path: &str, start, end| {
        (
            String::from(name),
            String::from(path),
            Span::new(start, end),
        )
    };
    assert_eq!(dependencies(""), []);
    assert_eq!(dependencies("dependencies = ()"), []);
    // `std` is bytes 16..19, after `dependencies = (`.
    assert_eq!(
        dependencies("dependencies = (std: (path: \"../std\"))"),
        [entry("std", "../std", 16, 19)]
    );
    // `json` starts at 16 + `std: (path: "/lib/std"), `, 25 bytes: 41..45.
    assert_eq!(
        dependencies("dependencies = (std: (path: \"/lib/std\"), json: (path: \"\"))"),
        [entry("std", "/lib/std", 16, 19), entry("json", "", 41, 45)]
    );
}

#[test]
fn each_wrong_dependency_is_an_error() {
    let expected = |value, start, end| ManifestError::Expected {
        value,
        at: Span::new(start, end),
    };
    // The value is bytes 15..20; each case's wrong part is reported, and the first alone.
    for (manifest, error) in [
        (
            "dependencies = \"std\"",
            expected(ManifestValue::Dependencies, 15, 20),
        ),
        (
            "dependencies = (1, 2)",
            expected(ManifestValue::Dependencies, 16, 17),
        ),
        (
            "dependencies = (a: 1)",
            expected(ManifestValue::Source, 19, 20),
        ),
        (
            "dependencies = (a: (b: \"x\"))",
            expected(ManifestValue::Source, 19, 27),
        ),
        (
            "dependencies = (a: (path: \"x\", path: \"y\"))",
            expected(ManifestValue::Source, 19, 41),
        ),
        (
            "dependencies = (a: (path: 1))",
            expected(ManifestValue::Str, 26, 27),
        ),
        (
            "dependencies = (a: (path: \"x\"), a: (path: \"y\"))",
            ManifestError::DuplicateDependency {
                at: Span::new(32, 33),
            },
        ),
    ] {
        assert_eq!(manifest_errors(&named(manifest)), [error], "{manifest}");
    }
}

#[test]
fn what_a_manifest_fetches_and_pins_is_not_read_yet() {
    // A git source is bytes 19..41, `pins` bytes 0..4 of the next line, 43 bytes on.
    let manifest = named("dependencies = (a: (git: \"https://x.org\"))\npins = ()");
    let (program, id) = package(&manifest);
    let file = program.files().ids().next().unwrap();
    let at = |start, end| Location {
        file,
        span: Span::new(start, end),
    };
    assert_eq!(
        program.errors,
        [
            SemaError::Unsupported { at: at(19, 41) },
            SemaError::Unsupported { at: at(43, 47) },
        ]
    );
    assert_eq!(program.package(id).manifest(), Err(Reported(())));
}

#[test]
fn a_manifest_with_a_syntax_error_is_no_manifest() {
    // The tree holds the error, so the program adds none: a line that is no entry may be
    // the one that names the package.
    for manifest in [
        "unsafe true",
        "unsafe =",
        "= true",
        "unsafe = true false",
        "name \"a.b\"",
    ] {
        assert_eq!(manifest_errors(manifest), [], "{manifest}");
        let (program, _) = package(manifest);
        let file = program.files().ids().next().unwrap();
        assert_eq!(program.ast(file).errors().len(), 1, "{manifest}");
    }
}

#[test]
fn an_error_prints_at_its_place() {
    let printed = |manifest: &str| {
        let (program, _) = package(manifest);
        let mut out = String::new();
        for error in &program.errors {
            error.diagnostic(&program).render(program.files(), &mut out);
        }
        out
    };
    assert_eq!(
        printed("unsafe = true\ntitle = 1\n"),
        "package.hype:2:1: error: a manifest has no key of this name\ntitle = 1\n^^^^^\n\
         package.hype: error: a manifest states its package's name, as \
         `name = \"mona.game\"`\n"
    );
    assert_eq!(
        printed("name = \"game\"\n"),
        "package.hype:1:8: error: a package's name is an owner and a package, as \
         `\"mona.game\"`: each a lowercase letter, then lowercase letters, digits and `_`, \
         32 at most\nname = \"game\"\n       ^^^^^^\n"
    );
    assert_eq!(
        printed("name = \"a.b\"\nversion = 1\n"),
        "package.hype:2:11: error: expected a string with no substitution\nversion = 1\n          ^\n"
    );
}

/// `DESIGN.md`'s two derived types, on a 64-bit target: which fields each has, of which types,
/// and where they lie.
#[test]
fn a_derived_struct_has_the_fields_its_members_give() {
    let (mut program, package) = package(&named(""));
    let main = "
struct Vec2 { x: f32, y: f32 }
struct Player { hp: i32, pos: Vec2, name: &Str }
struct List[T] { items: *mut T, len: usize }
struct Columns[T] {
    comptime for f in T.fields {
        f.name: List[f.type],
    }
}
struct Networked[T] {
    net_id: u32,
    dirty: bool,
    comptime for f in T.fields { f.name: f.type, }
}
struct Of { columns: Columns[Player], networked: Networked[Player], none: Columns[i32] }
";
    program.add_module(package, &["main"], file("src/main.hype", main));
    program.check();
    assert_eq!(program.diagnostics(), []);
    let of = program.defs.ids().find(|&def| program.name(def) == "Of");
    let of = program.types.intern(TyKind::Adt {
        def: of.unwrap(),
        args: Program::NO_ARGS,
    });
    let of = |nth| {
        let ty = program.field_ty(of, nth);
        let fields = (0..program.field_count(ty)).map(|field| {
            (
                program.field_name(ty, field),
                program.ty_name(program.field_ty(ty, field)).to_string(),
                program.field_slot(ty, field).offset,
            )
        });
        (program.layout(ty), fields.collect::<Vec<_>>())
    };
    let layout = |size, align| Some(Layout { size, align });
    let field = |name, ty: &str, offset| (name, String::from(ty), offset);
    // Three of a pointer and a length, 16 bytes each.
    assert_eq!(
        of(0),
        (
            layout(48, 8),
            Vec::from([
                field("hp", "List[i32]", 0),
                field("pos", "List[Vec2]", 16),
                field("name", "List[&Str]", 32),
            ])
        )
    );
    // `hp` at the next 4 after 5, `pos` after it, and the reference at the next 8 after 20.
    assert_eq!(
        of(1),
        (
            layout(40, 8),
            Vec::from([
                field("net_id", "u32", 0),
                field("dirty", "bool", 4),
                field("hp", "i32", 8),
                field("pos", "Vec2", 12),
                field("name", "&Str", 24),
            ])
        )
    );
    assert_eq!(of(2), (layout(0, 1), Vec::new()));
}

/// The layout of the struct `name` of a program checked, and where each field starts.
#[test]
fn a_result_depends_on_what_design_md_s_rules_say() {
    use ResultSource::{Borrow, Inner};

    let (mut program, package) = package(&named(""));
    // `DESIGN.md`'s Lifetimes example, `Buf` standing in for a `Vec`: it owns what it
    // holds.
    let main = "
struct Player { hp: i64 }
struct Buf { first: i64 }
struct Parser { input: &Str, pos: usize }
struct Cursor { bytes: &mut i64 }
struct Lexer { parser: Parser }
struct Deep { cursor: Cursor }
struct Shown { cursor: &Cursor }
struct Node { next: &Node, back: &mut Node }

fn pick(a: &Str, b: &Str) -> &Str { a }
fn with_input(s: &Str) -> Parser { Parser(input: s, pos: 0) }
fn count(s: &Str, n: i64) -> i64 { n }
fn constant() -> &Str { \"text\" }
fn unowned(p: Parser, s: &Str) -> &Str { s }
fn mixed(n: i64, a: &mut i64, p: Parser, b: &&Str) -> &i64 { a }

impl Player {
    fn name(self: &Self) -> &Str { \"Ann\" }
    fn heal(self: &mut Self, by: i64) { }
}
impl Buf {
    fn first(self: &Self) -> &i64 { &self.first }
}
impl Parser {
    fn next(self: &mut Self) -> &Str { self.input }
    fn into_input(self: Self) -> &Str { self.input }
    fn set_input(self: &mut Self, s: &Str) { }
}
impl Cursor {
    fn rest(self: &mut Self) -> &mut i64 { &mut *self.bytes }
    fn bytes(self: &Self) -> &i64 { &*self.bytes }
    fn into_rest(self: Self) -> &mut i64 { self.bytes }
}
impl Lexer {
    fn lexed(self: &Self) -> &Str { self.parser.input }
}
impl Deep {
    fn deep(self: &Self) -> &i64 { &*self.cursor.bytes }
}
impl Shown {
    fn shown(self: &Self) -> &i64 { &*self.cursor.bytes }
}
";
    program.add_module(package, &["main"], file("src/main.hype", main));
    program.check();
    assert_eq!(program.errors, []);
    let def = |name: &str| {
        program
            .defs
            .ids()
            .find(|&def| program.name(def) == name)
            .unwrap()
    };
    let sources = |name| &program.result_sources[program.signature(def(name)).result_from];
    let region = |name| program.adt_regions.get(&def(name)).copied();
    let region_of = |holds_mut, variance| {
        Some(AdtRegion {
            holds_mut,
            hides: false,
            variance,
        })
    };

    assert_eq!(region("Player"), None);
    assert_eq!(region("Buf"), None);
    assert_eq!(region("Parser"), region_of(false, Variance::Covariant));
    // A `&mut` to what has no region leaves the struct's covariant.
    assert_eq!(region("Cursor"), region_of(true, Variance::Covariant));
    // A struct held by value gives what it holds; one behind a `&` has its `&mut` read
    // through a `&`.
    assert_eq!(region("Lexer"), region_of(false, Variance::Covariant));
    assert_eq!(region("Deep"), region_of(true, Variance::Covariant));
    assert_eq!(region("Shown"), region_of(false, Variance::Covariant));
    // A `&mut` to what has the struct's region could write a shorter one into it.
    assert_eq!(region("Node"), region_of(true, Variance::Invariant));

    // A function's result depends on every reference parameter, and on nothing where
    // it holds no reference or no parameter is one: a struct of references by value is
    // none.
    assert_eq!(sources("pick"), [Borrow(0), Borrow(1)]);
    assert_eq!(sources("with_input"), [Borrow(0)]);
    assert_eq!(sources("count"), []);
    assert_eq!(sources("constant"), []);
    assert_eq!(sources("unowned"), [Borrow(1)]);
    assert_eq!(sources("mixed"), [Borrow(1), Borrow(3)]);
    // A method of a struct that owns, or holds a `&mut`, depends on `self`.
    assert_eq!(sources("name"), [Borrow(0)]);
    assert_eq!(sources("heal"), []);
    assert_eq!(sources("first"), [Borrow(0)]);
    assert_eq!(sources("rest"), [Borrow(0)]);
    assert_eq!(sources("bytes"), [Borrow(0)]);
    assert_eq!(sources("deep"), [Borrow(0)]);
    // A view's, on what `self` refers to; and so a method that takes `self` by value,
    // whose borrow there is none of.
    assert_eq!(sources("next"), [Inner(0)]);
    assert_eq!(sources("into_input"), [Inner(0)]);
    assert_eq!(sources("set_input"), []);
    assert_eq!(sources("into_rest"), [Inner(0)]);
    assert_eq!(sources("lexed"), [Inner(0)]);
    assert_eq!(sources("shown"), [Inner(0)]);
}

fn struct_layout(program: &mut Program, name: &str) -> (Option<Layout>, Vec<u64>) {
    let def = program.defs.ids().find(|&def| program.name(def) == name);
    let ty = program.types.intern(TyKind::Adt {
        def: def.unwrap(),
        args: Program::NO_ARGS,
    });
    // A struct with no layout has no offsets either.
    let layout = program.layout(ty);
    let count = if layout.is_some() {
        program.field_count(ty)
    } else {
        0
    };
    let offsets = (0..count).map(|field| program.field_slot(ty, field).offset);
    (layout, offsets.collect())
}

#[test]
fn a_struct_lays_its_fields_out_in_the_order_declared() {
    let (mut program, package) = package(&named(""));
    let main = "
struct Outer { a: u8, inner: Mixed, e: Empty, z: i64 }
struct Empty { }
struct Mixed { a: u8, b: u32, c: u8 }
struct Odd { a: i9, b: bool, c: u33, d: f32, e: () }
struct Wrong { a: u8, b: Missing }
struct Holder { a: Wrong }
struct Node { a: u8, next: &Node, b: u8, back: &mut Outer }
struct Texts { a: u8, name: &Str, b: u8, lent: &&Str }
struct Arrays { a: u8, bytes: Array[u8, 3], words: Array[i64, 2], view: &[u16], none: Array[u32, 0] }
trait Shape { fn area(self: &Self) -> i64 }
struct Shapes { a: u8, shape: &dyn Shape, b: u8, changed: &mut dyn Shape }
";
    program.add_module(package, &["main"], file("src/main.hype", main));
    program.check();
    let layout = |size, align| Some(Layout { size, align });
    let mut of = |name| struct_layout(&mut program, name);

    assert_eq!(of("Empty"), (layout(0, 1), Vec::new()));
    // `b` at the next 4 after 1, `c` after it, and the 9 bytes padded to a 4.
    assert_eq!(of("Mixed"), (layout(12, 4), Vec::from([0, 4, 8])));
    // An `i9` is 2 bytes and a `u33` 8, at the next 8 after 3; the 20 bytes padded to
    // an 8.
    assert_eq!(of("Odd"), (layout(24, 8), Vec::from([0, 2, 8, 16, 20])));
    // `Mixed` at its 4; `Empty` takes nothing at 16, where `z` is too.
    assert_eq!(of("Outer"), (layout(24, 8), Vec::from([0, 4, 16, 16])));
    // A field with an error leaves the struct, and what holds it, without a layout.
    assert_eq!(of("Wrong").0, None);
    assert_eq!(of("Holder").0, None);
    // A reference is 8 bytes at an 8 whatever it refers to, itself included: `next` at
    // the next 8 after 1, `b` at 16, `back` at the next 8 after 17.
    assert_eq!(of("Node"), (layout(32, 8), Vec::from([0, 8, 16, 24])));
    // A reference to a `Str` is two words, its address and its length, at an 8: `name`
    // at the next 8 after 1, `b` 16 bytes on at 24, and `lent`, a reference to one, 8
    // bytes at the next 8 after 25.
    assert_eq!(of("Texts"), (layout(40, 8), Vec::from([0, 8, 24, 32])));
    // An array is its values one after the other, at their alignment: three bytes at 1,
    // two `i64`s in 16 bytes at the next 8 after 4. A reference to a slice is two words at
    // an 8, at 24; an array of no values takes nothing, at 40, and its `u32`'s 4 is the
    // struct's alignment no more than the 8 before it.
    assert_eq!(of("Arrays"), (layout(40, 8), Vec::from([0, 1, 8, 24, 40])));
    // A reference to a `dyn` is two words, its address and its table's, at an 8: `shape`
    // at the next 8 after 1, `b` 16 bytes on at 24, `changed` at the next 8 after 25.
    assert_eq!(of("Shapes"), (layout(48, 8), Vec::from([0, 8, 24, 32])));
    let arrays = program
        .defs
        .ids()
        .find(|&def| program.name(def) == "Arrays");
    let arrays = program.types.intern(TyKind::Adt {
        def: arrays.unwrap(),
        args: Program::NO_ARGS,
    });
    let words = program.field_slot(arrays, 2).ty;
    assert_eq!(program.field_slot(words, 1).offset, 8);
    assert_eq!(program.array_len(words), Some(2));
    let text = program.types.intern(TyKind::Str);
    let text_ref = program.types.intern(TyKind::Ref {
        mutability: Mutability::Shared,
        pointee: text,
    });
    let len = Scalar::Int(IntType::Usize);
    assert_eq!(program.repr(text_ref), Repr::Pair(Scalar::Pointer, len));
    assert_eq!(Repr::PAIR_SECOND, 8);
    let lent = program.types.intern(TyKind::Ref {
        mutability: Mutability::Shared,
        pointee: text_ref,
    });
    assert_eq!(program.repr(lent), Repr::Scalar(Scalar::Pointer));
}

#[test]
fn an_enum_is_its_tag_then_its_largest_payload_at_one_offset() {
    let (mut program, package) = package(&named(""));
    // `count` variants, the first with the fields `payload`, the others with none.
    let numbered = |name: &str, count: usize, payload: &str| {
        let mut text = format!("enum {name} {{ V0 {payload}");
        for nth in 1..count {
            write!(text, ", V{nth}").unwrap();
        }
        text.push_str(" }\n");
        text
    };
    let mut main = String::from(
        "
enum Two { A, B }
enum Wide { A { x: u8 }, B { y: u64, z: u16 } }
struct Holder { t: (b: bool, a: i32), c: u8 }
",
    );
    for (name, count, payload) in [
        ("One", 1, ""),
        ("OneHolds", 1, "{ x: u32 }"),
        ("Byte", 256, ""),
        ("ByteHolds", 256, "{ x: u8 }"),
        ("Short", 257, ""),
        ("ShortHolds", 257, "{ x: u8 }"),
    ] {
        main.push_str(&numbered(name, count, payload));
    }
    program.add_module(package, &["main"], file("src/main.hype", &main));
    program.check();
    assert_eq!(program.diagnostics(), []);
    let layout = |size, align| Some(Layout { size, align });
    let of = |program: &mut Program, name: &str| {
        let def = program.defs.ids().find(|&def| program.name(def) == name);
        let ty = program.types.intern(TyKind::Adt {
            def: def.unwrap(),
            args: Program::NO_ARGS,
        });
        let offsets: Vec<Vec<u64>> = (0..program.variants_of(ty).len())
            .map(|variant| {
                let variant = u32::try_from(variant).unwrap();
                let count = u32::try_from(program.variant_fields(ty, variant).len()).unwrap();
                (0..count)
                    .map(|field| program.variant_field_slot(ty, variant, field).offset)
                    .collect()
            })
            .take(2)
            .collect();
        (program.tag(ty).bits(), program.layout(ty), offsets)
    };
    let none = Vec::new;

    // A tag of 8 bits numbers up to 256 variants, one variant included, and of 16 bits
    // the 257th.
    assert_eq!(of(&mut program, "One"), (8, layout(1, 1), [none()].into()));
    assert_eq!(
        of(&mut program, "Two"),
        (8, layout(1, 1), [none(), none()].into())
    );
    assert_eq!(
        of(&mut program, "Byte"),
        (8, layout(1, 1), [none(), none()].into())
    );
    assert_eq!(
        of(&mut program, "Short"),
        (16, layout(2, 2), [none(), none()].into())
    );
    // The payload at the next 4 after the tag's byte: 4 + 4 bytes.
    assert_eq!(
        of(&mut program, "OneHolds"),
        (8, layout(8, 4), [Vec::from([4])].into())
    );
    // A `u8` after the tag's byte, and after its two bytes, padded to the tag's 2.
    assert_eq!(
        of(&mut program, "ByteHolds"),
        (8, layout(2, 1), [Vec::from([1]), none()].into())
    );
    assert_eq!(
        of(&mut program, "ShortHolds"),
        (16, layout(4, 2), [Vec::from([2]), none()].into())
    );
    // `B` is the largest payload, a `u64` and a `u16` padded to 16 bytes at an 8; every
    // payload starts at the next 8 after the tag, `A`'s `x` too.
    assert_eq!(
        of(&mut program, "Wide"),
        (
            8,
            layout(24, 8),
            [Vec::from([8]), Vec::from([8, 16])].into()
        )
    );

    // A tuple's fields lie in the order of their names: `a` at 0 and `b` at 4, 8 bytes
    // at a 4, and `c` after them.
    let (holder, offsets) = struct_layout(&mut program, "Holder");
    assert_eq!((holder, offsets), (layout(12, 4), Vec::from([0, 8])));
    let def = program
        .defs
        .ids()
        .find(|&def| program.name(def) == "Holder");
    let holder = program.types.intern(TyKind::Adt {
        def: def.unwrap(),
        args: Program::NO_ARGS,
    });
    let tuple = program.field_ty(holder, 0);
    let slots = [program.field_slot(tuple, 0), program.field_slot(tuple, 1)];
    assert_eq!(slots.map(|slot| slot.offset), [0, 4]);
    assert_eq!(&program.symbols[program.field_symbol(tuple, 0)], "a");
    assert_eq!(&program.symbols[program.field_symbol(tuple, 1)], "b");
}

/// A program of one module, `main`, checked within `limits`.
fn checked_within(main: &str, limits: Limits) -> Program {
    let (mut program, package) = package("name = \"test.program\"");
    program.add_module(package, &["main"], file("src/main.hype", main));
    program.check_into(limits);
    program
}

/// A program of one module, `main`, checked to at most `count_max` instances.
fn instanced(main: &str, count_max: usize) -> Program {
    let limits = Limits {
        instance_count_max: count_max,
        ..Limits::RUN
    };
    checked_within(main, limits)
}

fn rendered(program: &Program) -> String {
    let mut errors = String::new();
    for diagnostic in program.diagnostics() {
        diagnostic.render(program.files(), &mut errors);
    }
    errors
}

#[test]
fn a_comptime_value_is_computed_within_its_fuel() {
    // `_0 = 1_i32`, then `return`: two steps.
    let main = "comptime ONE = 1_i32";
    let fuel = |fuel| Limits {
        fuel,
        ..Limits::RUN
    };
    assert_eq!(checked_within(main, fuel(2)).diagnostics(), []);
    assert_eq!(
        rendered(&checked_within(main, fuel(1))),
        "src/main.hype:1:10: error: computing `ONE` takes more than 1 steps
comptime ONE = 1_i32
         ^^^
"
    );
}

#[test]
fn a_comptime_for_is_unrolled_within_its_turns() {
    // Two fields, and inside each turn the two again: 2 + 2 * 2 turns.
    let main = "struct Pair { a: i32, b: i32 }
fn both[T]() {
    comptime for f in T.fields {
        comptime for g in T.fields { }
    }
}
fn main() { both[Pair]() }";
    let turns = |turn_count_max| Limits {
        turn_count_max,
        ..Limits::RUN
    };
    assert_eq!(checked_within(main, turns(6)).diagnostics(), []);
    assert_eq!(
        rendered(&checked_within(main, turns(5))),
        "src/main.hype:4:27: error: the `comptime for` loops of one body take more than 5 turns
        comptime for g in T.fields { }
                          ^^^^^^^^
src/main.hype:7:13: note: found in the instance `both[Pair]`
fn main() { both[Pair]() }
            ^^^^^^^^^^^^
"
    );
}

const PAIRS: &str = "struct Pair[A, B] { first: A, second: B }
fn pair[A, B](first: A, second: B) -> Pair[A, B] {
    Pair(first: first.move(), second: second.move())
}
fn both[T](x: T, y: T) -> Pair[T, T] { pair(x.move(), y.move()) }
fn unused[T](x: T) -> T { x }
fn main() {
    let a = both(1_i64, 2)
    let b = both(3_i64, 4)
    let c = pair(true, 5_u8)
    let d = both(true, false)
}";

#[test]
fn a_program_makes_each_instance_its_bodies_reach_once() {
    let mut program = instanced(PAIRS, Program::INSTANCE_COUNT_MAX);
    assert_eq!(program.diagnostics(), []);
    // `main`, the one function of no parameters; then what it calls, in its order, the
    // second `both[i64]` the first's instance; then what those call, breadth first.
    // `unused`, which nothing calls, has none.
    let made: Vec<String> = program
        .mirs
        .keys()
        .map(|&instance| program.instance_path(instance).to_string())
        .collect();
    assert_eq!(
        made,
        [
            "main.main",
            "main.both[i64]",
            "main.pair[bool, u8]",
            "main.both[bool]",
            "main.pair[i64, i64]",
            "main.pair[bool, bool]",
        ]
    );
    assert_eq!(program.instances.len(), 6);
    // Each call is of its instance.
    for mir in program.mirs.values() {
        for block in &mir.blocks {
            if let Terminator::Call { callee, .. } = block.terminator {
                assert!(matches!(callee, Callee::Instance(_)));
            }
        }
    }

    // An instance's types are laid out as its arguments say: a `bool` and a `u8` in two
    // bytes, two `i64`s at 0 and 8.
    let pair = program
        .defs
        .ids()
        .find(|&def| program.name(def) == "Pair")
        .unwrap();
    let arg = |program: &mut Program, ty| Arg::Ty(program.types.intern(ty));
    let bool_ty = arg(&mut program, TyKind::Bool);
    let u8_ty = arg(&mut program, TyKind::Int(int::named("u8")));
    let i64_ty = arg(&mut program, TyKind::Int(int::named("i64")));
    for (args, layout, offsets) in [
        ([bool_ty, u8_ty], Layout { size: 2, align: 1 }, [0, 1]),
        ([i64_ty, i64_ty], Layout { size: 16, align: 8 }, [0, 8]),
    ] {
        let args = program.args.intern(&args);
        let ty = program.types.get(&TyKind::Adt { def: pair, args }).unwrap();
        assert_eq!(program.layout(ty), Some(layout));
        let found = [0, 1].map(|field| program.field_slot(ty, field).offset);
        assert_eq!(found, offsets);
    }
}

#[test]
fn instances_past_the_bound_are_reported_at_the_call_that_makes_the_next() {
    // `main` and the three instances it makes are four: `both[i64]` makes the fifth.
    let program = instanced(PAIRS, 4);
    assert_eq!(
        rendered(&program),
        "src/main.hype:5:40: error: this call makes an instance of a generic function past \
         the 4 a program may have
fn both[T](x: T, y: T) -> Pair[T, T] { pair(x.move(), y.move()) }
                                       ^^^^^^^^^^^^^^^^^^^^^^^^
"
    );
    // One more is the whole program.
    assert_eq!(instanced(PAIRS, 6).diagnostics(), []);
    assert_eq!(instanced(PAIRS, 5).diagnostics().len(), 1);
}

#[test]
fn a_module_is_parsed_as_it_is_added() {
    let (mut program, package) = package(&named(""));
    let main = program.add_module(package, &["main"], file("src/main.hype", "fn main() { }"));
    let map = program.add_module(
        package,
        &["world", "map"],
        file("src/world/map.hype", "fn load( { }"),
    );
    // The same name under another parent is another module.
    let other = program.add_module(package, &["map"], file("src/map.hype", ""));
    assert_ne!(map, other);

    let names: Vec<_> = program.files().iter().map(SourceFile::name).collect();
    assert_eq!(
        names,
        [
            "package.hype",
            "src/main.hype",
            "src/world/map.hype",
            "src/map.hype"
        ]
    );
    let main_ast = program.ast(program.module(main).file());
    assert!(matches!(
        main_ast.node(main_ast.root()),
        Node::File { items, .. } if items.len() == 1
    ));
    assert_eq!(main_ast.errors(), []);
    assert_eq!(program.ast(program.module(map).file()).errors().len(), 1);
    assert_eq!(program.errors, []);

    // Another package may have a module at the same path.
    let second = program.add_package(file("b/package.hype", "name = \"test.program\""), "b");
    program.add_module(second, &["main"], file("b/src/main.hype", ""));

    // A panic names a module's file by the module's path, whatever name it was read
    // under: here the third character of the second line.
    let deep = program.add_module(package, &["a", "b", "c"], file("C:\\x\\y.hype", "\n  x"));
    let line = |module: ModuleId, kind, start| {
        let at = Location {
            file: program.module(module).file(),
            span: Span::new(start, start),
        };
        program.panic_line(kind, at).to_string()
    };
    assert_eq!(
        line(deep, PanicKind::Overflow, 3),
        "src/a/b/c.hype:2:3: panic: integer overflow"
    );
    assert_eq!(
        line(main, PanicKind::DivisionByZero, 0),
        "src/main.hype:1:1: panic: division by zero"
    );
}

#[test]
#[should_panic(expected = "a package has one module at a path")]
fn two_modules_at_one_path_are_refused() {
    let (mut program, package) = package(&named(""));
    program.add_module(package, &["a", "b"], file("src/a/b.hype", ""));
    program.add_module(package, &["a", "b"], file("src/a/b.hype", ""));
}

#[test]
#[should_panic(expected = "a module has a name")]
fn a_module_without_a_name_is_refused() {
    let (mut program, package) = package(&named(""));
    program.add_module(package, &[], file("src/.hype", ""));
}
