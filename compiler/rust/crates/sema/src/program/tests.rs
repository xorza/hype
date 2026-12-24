use alloc::format;
use alloc::string::ToString;

use source::Span;

use super::*;
use crate::mir::{Callee, Terminator};
use crate::program::adt_region::Variance;
use crate::value::int;
use crate::value::layout::Layout;
use crate::value::panic_kind::PanicKind;
use crate::value::scalar::{Repr, Scalar};
use crate::value::spare::Spare;
use crate::value::tag::{HiddenTag, Tag};
use syntax::Mutability;

fn file(name: &str, text: &str) -> SourceFile {
    SourceFile::new(String::from(name), String::from(text)).unwrap()
}

/// A program of one package with this manifest.
fn package(manifest: &str) -> (Program, PackageId) {
    let mut program = Program::new(Target::from_name("aarch64-linux").unwrap());
    let package = program.add_package(file("package.hype", manifest), PackagePlace::ALONE);
    (program, package)
}

/// `manifest` and a line that names its package, after it: what the manifest holds
/// stands where it is written.
fn named(manifest: &str) -> String {
    format!("{manifest}\nname = \"mona.game\"\n")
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
         32 at most, and no device of Windows, as `aux`\nname = \"game\"\n       ^^^^^^\n"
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
    // The reference's 16 bytes at an 8, `net_id`, `hp` and `pos` at a 4, and `dirty`.
    assert_eq!(
        of(1),
        (
            layout(40, 8),
            Vec::from([
                field("net_id", "u32", 16),
                field("dirty", "bool", 32),
                field("hp", "i32", 20),
                field("pos", "Vec2", 24),
                field("name", "&Str", 0),
            ])
        )
    );
    assert_eq!(of(2), (layout(0, 1), Vec::new()));
}

/// The layout of the struct `name` of a program checked, and where each field starts.
#[test]
fn a_result_depends_on_what_design_md_s_rules_say() {
    use ResultSource::{Inner, Param};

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

fn pick(a: &Str, b: &Str) -> &Str from (a, b) { a }
fn with_input(s: &Str) -> Parser { Parser(input: s, pos: 0) }
fn count(s: &Str, n: i64) -> i64 { n }
fn constant() -> &Str { \"text\" }
fn by_value(n: i64, p: Parser) -> &Str { p.input }
fn mixed(n: i64, a: &mut i64, p: Parser, b: &&Str) -> &i64 from (b, a) { a }
fn named(a: &Str, b: &Str) -> &Str from b { b }
fn out_of(p: Parser, a: &Str, b: &Str) -> &Str from (b, p) { b }

impl Player {
    fn name(self: &Self) -> &Str { \"Ann\" }
    fn heal(self: &mut Self, by: i64) { }
}
impl Buf {
    fn first(self: &Self) -> &i64 { &self.first }
}
impl Parser {
    fn next(self: &mut Self) -> &Str from inner(self) { self.input }
    fn into_input(self: Self) -> &Str { self.input }
    fn set_input(self: &mut Self, s: &Str) { }
    fn pos(self: &Self) -> &usize { &self.pos }
    fn either(self: Self, s: &Str) -> &Str from (self, s) { s }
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
    let region_of = |variance| {
        Some(AdtRegion {
            hides: false,
            variance,
        })
    };

    assert_eq!(region("Player"), None);
    assert_eq!(region("Buf"), None);
    assert_eq!(region("Parser"), region_of(Variance::Covariant));
    // A `&mut` to what has no region leaves the struct's covariant.
    assert_eq!(region("Cursor"), region_of(Variance::Covariant));
    assert_eq!(region("Lexer"), region_of(Variance::Covariant));
    assert_eq!(region("Deep"), region_of(Variance::Covariant));
    assert_eq!(region("Shown"), region_of(Variance::Covariant));
    // A `&mut` to what has the struct's region could write a shorter one into it.
    assert_eq!(region("Node"), region_of(Variance::Invariant));

    // A function's result depends on the one parameter that holds a reference, by value too, and
    // on nothing where it holds none or no parameter does.
    assert_eq!(sources("with_input"), [Param(0)]);
    assert_eq!(sources("count"), []);
    assert_eq!(sources("constant"), []);
    assert_eq!(sources("by_value"), [Param(1)]);
    // `from` says which where several do, and of a parameter by value names all that it refers to.
    assert_eq!(sources("pick"), [Param(0), Param(1)]);
    assert_eq!(sources("mixed"), [Param(1), Param(3)]);
    assert_eq!(sources("named"), [Param(1)]);
    assert_eq!(sources("out_of"), [Param(0), Param(2)]);
    // A method's depends on `self`, whatever its struct holds.
    assert_eq!(sources("name"), [Param(0)]);
    assert_eq!(sources("heal"), []);
    assert_eq!(sources("first"), [Param(0)]);
    assert_eq!(sources("rest"), [Param(0)]);
    assert_eq!(sources("bytes"), [Param(0)]);
    assert_eq!(sources("deep"), [Param(0)]);
    assert_eq!(sources("pos"), [Param(0)]);
    assert_eq!(sources("lexed"), [Param(0)]);
    assert_eq!(sources("shown"), [Param(0)]);
    // `inner(self)` names what that refers to, as a `self` given by value does alone.
    assert_eq!(sources("next"), [Inner(0)]);
    assert_eq!(sources("into_input"), [Param(0)]);
    assert_eq!(sources("set_input"), []);
    assert_eq!(sources("either"), [Param(0), Param(1)]);
    assert_eq!(sources("into_rest"), [Param(0)]);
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
fn a_struct_lays_its_fields_out_by_their_alignment() {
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
    // `b`, whose 4 is the largest alignment, then `a` and `c`, 6 bytes padded to a 4.
    assert_eq!(of("Mixed"), (layout(8, 4), Vec::from([4, 0, 5])));
    // A `u33` is 8 bytes and an `i9` 2: `c`, `d`, `a` and `b`, then `e` of none, 15 bytes
    // padded to an 8.
    assert_eq!(of("Odd"), (layout(16, 8), Vec::from([12, 14, 0, 8, 15])));
    // `z`, then the 8 bytes of `Mixed` at its 4, then `a`, and `Empty`, which takes nothing.
    assert_eq!(of("Outer"), (layout(24, 8), Vec::from([16, 8, 17, 0])));
    // A field with an error leaves the struct, and what holds it, without a layout.
    assert_eq!(of("Wrong").0, None);
    assert_eq!(of("Holder").0, None);
    // A reference is 8 bytes at an 8 whatever it refers to, itself included.
    assert_eq!(of("Node"), (layout(24, 8), Vec::from([16, 0, 17, 8])));
    // A reference to a `Str` is two words, its address and its length, at an 8, and `lent`, a
    // reference to one, is one.
    assert_eq!(of("Texts"), (layout(32, 8), Vec::from([24, 0, 25, 16])));
    // An array is its values one after the other, at their alignment: two `i64`s in 16 bytes, and
    // three bytes after `a`. A reference to a slice is two words at an 8; an array of no values
    // takes nothing, at its `u32`'s 4.
    assert_eq!(
        of("Arrays"),
        (layout(40, 8), Vec::from([32, 33, 0, 16, 32]))
    );
    // A reference to a `dyn` is two words, its address and its table's, at an 8.
    assert_eq!(of("Shapes"), (layout(40, 8), Vec::from([32, 0, 33, 16])));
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
fn an_enum_is_its_largest_payload_then_its_tag() {
    let (mut program, package) = package(&named(""));
    // `count` variants, the first with the fields `payload`, the others with none.
    let numbered = |name: &str, count: usize, payload: &str| {
        let mut text = format!("enum {name} {{ V0{payload}");
        for nth in 1..count {
            write!(text, ", V{nth}").unwrap();
        }
        text.push_str(" }\n");
        text
    };
    let mut main = String::from(
        "
enum Two { A, B }
enum Wide { A(x: u8), B(y: u64, z: u16) }
struct Mixed { a: u8, b: u64, c: u8, d: u16, e: Array[u64, 0] }
@layout(c)
struct AsC { a: u8, b: u64, c: u8, d: u16 }
struct Holder { t: (b: bool, a: i32), c: u8, u: (a: u8, b: u32, c: u16) }
",
    );
    for (name, count, payload) in [
        ("One", 1, ""),
        ("OneHolds", 1, "(x: u32)"),
        ("Byte", 256, ""),
        ("ByteHolds", 256, "(x: u8)"),
        ("Short", 257, ""),
        ("ShortHolds", 257, "(x: u8)"),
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
        let Tag::Stated { ty: tag, offset } = program.tag(ty) else {
            panic!("`{name}` has a tag of its own");
        };
        ((tag.bits(), offset), program.layout(ty), offsets)
    };
    let none = Vec::new;

    // A tag of 8 bits numbers up to 256 variants, one variant included, and of 16 bits
    // the 257th.
    assert_eq!(
        of(&mut program, "One"),
        ((8, 0), layout(1, 1), [none()].into())
    );
    assert_eq!(
        of(&mut program, "Two"),
        ((8, 0), layout(1, 1), [none(), none()].into())
    );
    assert_eq!(
        of(&mut program, "Byte"),
        ((8, 0), layout(1, 1), [none(), none()].into())
    );
    assert_eq!(
        of(&mut program, "Short"),
        ((16, 0), layout(2, 2), [none(), none()].into())
    );
    // The tag's byte after the payload's 4, padded to the next 4.
    assert_eq!(
        of(&mut program, "OneHolds"),
        ((8, 4), layout(8, 4), [Vec::from([0])].into())
    );
    // The tag's byte after a `u8`, and its two bytes at the next 2.
    assert_eq!(
        of(&mut program, "ByteHolds"),
        ((8, 1), layout(2, 1), [Vec::from([0]), none()].into())
    );
    assert_eq!(
        of(&mut program, "ShortHolds"),
        ((16, 2), layout(4, 2), [Vec::from([0]), none()].into())
    );
    // `B` is the largest payload, a `u64` and a `u16`: 10 bytes, then the tag, padded to 16.
    assert_eq!(
        of(&mut program, "Wide"),
        (
            (8, 10),
            layout(16, 8),
            [Vec::from([0]), Vec::from([0, 8])].into()
        )
    );

    // From the largest alignment to the smallest, those of one as they are written: `b`, `d`, `a` and `c`,
    // 12 bytes padded to 16. Of no bytes, `e` is at its 8 after `b`.
    let mixed = struct_layout(&mut program, "Mixed");
    assert_eq!(mixed, (layout(16, 8), Vec::from([10, 0, 11, 8, 8])));
    // As C has them: 1, 7 of padding, 8, 1, 1 of padding, 2 and 4 more to the next 8.
    let as_c = struct_layout(&mut program, "AsC");
    assert_eq!(as_c, (layout(24, 8), Vec::from([0, 8, 16, 18])));

    // A tuple's fields are in the order of their names, and lie by the same rule: `a` at 0 and `b`
    // at 4, 8 bytes at a 4, and `c` after them.
    let (holder, offsets) = struct_layout(&mut program, "Holder");
    assert_eq!((holder, offsets), (layout(20, 4), Vec::from([0, 16, 8])));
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
    // `b`, then `c`, then `a`.
    let tuple = program.field_ty(holder, 2);
    let slots = [0, 1, 2].map(|field| program.field_slot(tuple, field).offset);
    assert_eq!(slots, [6, 0, 4]);
    let tuple = program.field_ty(holder, 0);
    assert_eq!(&program.symbols[program.field_symbol(tuple, 0)], "a");
    assert_eq!(&program.symbols[program.field_symbol(tuple, 1)], "b");
}

#[test]
fn a_tag_is_hidden_where_the_one_variant_with_bytes_never_holds_enough_numbers() {
    let (mut program, package) = package(&named(""));
    let main = "
enum Small { A, B, C }
enum Middle { X, Held(of: Pair, a: u16), Y(none: ()), Z }
enum Outer { A(of: Middle), B, C }
struct Pair { number: u32, flag: bool, other: bool }
enum Two { A(a: bool), B(b: bool) }
enum Full { A(a: u8), B }
enum Refs { A(a: &u8), B, C }
struct Holder { a: &u8, of: Outer, t: (a: u64, b: Small), list: Array[bool, 2], none: Array[bool, 0] }
";
    program.add_module(package, &["main"], file("src/main.hype", main));
    program.check();
    assert_eq!(program.diagnostics(), []);
    let mut ty = |name: &str| {
        let def = program.defs.ids().find(|&def| program.name(def) == name);
        program.types.intern(TyKind::Adt {
            def: def.unwrap(),
            args: Program::NO_ARGS,
        })
    };
    let holder = ty("Holder");
    let names = ["Small", "Middle", "Outer", "Two", "Full", "Refs"];
    let enums = names.map(ty);
    let tag = |name: &str| {
        let ty = enums[names.iter().position(|&each| each == name).unwrap()];
        (program.tag(ty), program.spare(ty), program.layout(ty))
    };
    let layout = |size, align| Some(Layout { size, align });
    let byte = Scalar::Int(IntType::U8);
    let spare = |offset, scalar, first, count| Spare {
        offset,
        scalar,
        first,
        count,
    };
    let hidden = |spare, holder, variant_count| {
        Tag::Hidden(HiddenTag {
            spare,
            holder,
            variant_count,
        })
    };

    let stated = |offset| Tag::Stated {
        ty: IntType::U8,
        offset,
    };

    // Three variants of a tag of 256 numbers leave 253.
    let left = spare(0, byte, 3, 253);
    assert_eq!(tag("Small"), (stated(0), Some(left), layout(1, 1)));
    // The first of the two `bool`s, 4 bytes into `Pair` at 0, tells three others by 2, 3 and 4.
    let taken = spare(4, Scalar::Bool, 2, 254);
    let left = spare(4, Scalar::Bool, 5, 251);
    let middle = (hidden(taken, 1, 4), Some(left), layout(12, 4));
    assert_eq!(tag("Middle"), middle);
    // And two more by 5 and 6, in the same byte.
    let rest = spare(4, Scalar::Bool, 7, 249);
    let outer = (hidden(left, 0, 3), Some(rest), layout(12, 4));
    assert_eq!(tag("Outer"), outer);
    // Two variants with bytes, one that holds every number of its byte, and one that has a number
    // less than there are others: the tag is after the payload.
    let own = |spare: Spare, layout| (stated(spare.offset), Some(spare), layout);
    let left = spare(1, byte, 2, 254);
    assert_eq!(tag("Two"), own(left, layout(2, 1)));
    assert_eq!(tag("Full"), own(left, layout(2, 1)));
    let left = spare(8, byte, 3, 253);
    assert_eq!(tag("Refs"), own(left, layout(16, 8)));
    // Of its fields' the one with the most: `list`'s, 36 bytes in: `a` ends at 8, the 16 of `t` at 24
    // and the 12 of `of` at 36.
    let most = program.spare(holder);
    assert_eq!(most, Some(spare(36, Scalar::Bool, 2, 254)));
    assert_eq!(program.layout(holder), layout(40, 8));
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
        .map(|&instance| {
            program
                .instance_path(program.instance(instance))
                .to_string()
        })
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
        let args = program.types.args.intern(&args);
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
    let add_second = |program: &mut Program, role| {
        let place = PackagePlace {
            workspace: None,
            role,
        };
        program.add_package(file("b/package.hype", "name = \"test.second\""), place)
    };
    let second = add_second(&mut program, Role::Dependency);
    program.add_module(second, &["main"], file("b/src/main.hype", ""));

    // A panic names a module's file by the module's path, whatever name it was read
    // under: here the third character of the second line.
    let deep = program.add_module(package, &["a", "b", "c"], file("C:\\x\\y.hype", "\n  x"));
    let line = |program: &Program, module: ModuleId, kind, start| {
        let at = Location {
            file: program.module(module).file(),
            span: Span::new(start, start),
        };
        program.panic_line(kind, at).to_string()
    };
    assert_eq!(
        line(&program, deep, PanicKind::Overflow, 3),
        "src/a/b/c.hype:2:3: panic: integer overflow"
    );
    assert_eq!(
        line(&program, main, PanicKind::DivisionByZero, 0),
        "src/main.hype:1:1: panic: division by zero"
    );
    // Its own package goes unsaid while it is the one package being built.
    add_second(&mut program, Role::Built);
    assert_eq!(
        line(&program, main, PanicKind::DivisionByZero, 0),
        "mona.game/src/main.hype:1:1: panic: division by zero"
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
