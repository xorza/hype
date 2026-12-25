//! Calls between the program and C made at random: each of a function of its own, with structs and scalars of its own
//! passed both ways, whose every field the other side reads.

use std::fmt::Write as _;

use crate::random::Random;

const STRUCTS: usize = 30;
const FUNCTIONS: usize = 60;
const FIELDS_MAX: u64 = 5;
const PARAMS_MAX: u64 = 9;
const ARRAY_MAX: u64 = 4;
/// The most scalars a struct has.
const LEAVES_MAX: usize = 40;

/// What the three languages name alike, but for the names of the types.
const PRELUDE_OF_C: &str = "\
#include <stdbool.h>
#include <stdint.h>
#include <string.h>

static uint64_t mix(uint64_t n) { n *= 0x9e3779b97f4a7c15u; return n ^ (n >> 29); }
static uint64_t add(uint64_t h, uint64_t n) { return mix((h ^ n) + 1); }
static uint64_t nth(uint64_t n, uint64_t k) { return mix(n + k); }
static uint64_t f16_bits(_Float16 x) { uint16_t n; memcpy(&n, &x, 2); return n; }
static uint64_t f32_bits(float x) { uint32_t n; memcpy(&n, &x, 4); return n; }
static uint64_t f64_bits(double x) { uint64_t n; memcpy(&n, &x, 8); return n; }
";
/// An `f16` is not stable there. In a struct it is a `u16`, and where Windows passes one by itself the low bits of an
/// `f32`, as Clang does.
const PRELUDE_OF_RUST: &str = "\
#![crate_type = \"cdylib\"]
#![allow(warnings)]

fn mix(n: u64) -> u64 { let n = n.wrapping_mul(0x9e3779b97f4a7c15); n ^ (n >> 29) }
fn add(h: u64, n: u64) -> u64 { mix((h ^ n).wrapping_add(1)) }
fn nth(n: u64, k: u64) -> u64 { mix(n.wrapping_add(k)) }
/// The bits of the `f16` that is half of a number of up to 11 bits.
fn half(n: u64) -> u16 {
    if n == 0 { return 0 }
    let exponent = 63 - n.leading_zeros() as u64;
    ((exponent + 14 << 10) + (n << 10 - exponent & 0x3ff)) as u16
}
fn f32_bits(x: f32) -> u64 { x.to_bits() as u64 }
fn f64_bits(x: f64) -> u64 { x.to_bits() }
";
const PRELUDE_OF_HYPE: &str = "\
use core.float.{f32_bits, f64_bits}
use core.half.f16_bits
use core.marker.Copy
use std.out.Out

fn mix(n: u64) -> u64 {
    let n = n.wrapping_mul(0x9e37_79b9_7f4a_7c15)
    n ^ (n >> 29)
}

fn add(h: u64, n: u64) -> u64 { mix((h ^ n).wrapping_add(1)) }
fn nth(n: u64, k: u64) -> u64 { mix(n.wrapping_add(k)) }

fn check(what: &Str, is_right: bool) uses Out {
    if !is_right { Out.print(\"${what} is wrong\") }
}
";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Language {
    C,
    Rust,
    Hype,
}

#[derive(Debug, Clone, Copy)]
enum Scalar {
    Int { is_signed: bool, bits: u32 },
    Bool,
    Float { bits: u32 },
}

#[derive(Debug, Clone, Copy)]
enum Ty {
    Scalar(Scalar),
    /// By its position among the structs.
    Struct(usize),
}

#[derive(Debug, Clone, Copy)]
struct Field {
    ty: Ty,
    /// As many of the type, in an array.
    count: Option<u64>,
}

/// The same program and library, which is written in C and in Rust.
#[derive(Debug)]
pub(crate) struct RandomCalls {
    pub(crate) program: String,
    pub(crate) in_c: String,
    pub(crate) in_rust: String,
}

impl Scalar {
    fn name(self, language: Language) -> String {
        match (self, language) {
            (Self::Int { is_signed, bits }, Language::C) => {
                format!("{}int{bits}_t", if is_signed { "" } else { "u" })
            }
            (Self::Int { is_signed, bits }, _) => {
                format!("{}{bits}", if is_signed { "i" } else { "u" })
            }
            (Self::Bool, _) => "bool".to_owned(),
            (Self::Float { bits: 16 }, Language::C) => "_Float16".to_owned(),
            (Self::Float { bits: 16 }, Language::Rust) => "u16".to_owned(),
            (Self::Float { bits: 32 }, Language::C) => "float".to_owned(),
            (Self::Float { .. }, Language::C) => "double".to_owned(),
            (Self::Float { bits }, _) => format!("f{bits}"),
        }
    }

    /// The scalar that the number `n` gives.
    fn of_number(self, language: Language, n: &str) -> String {
        let name = self.name(language);
        match (self, language) {
            (Self::Int { .. }, Language::C) => format!("({name}){n}"),
            (Self::Int { .. }, Language::Rust) => format!("{n} as {name}"),
            (Self::Int { .. }, Language::Hype) => format!("{name}.wrapping_from({n})"),
            (Self::Bool, _) => format!("({n} >> 7) % 2 == 1"),
            (Self::Float { bits: 16 }, Language::C) => format!("({name})({n} % 2048) / 2"),
            (Self::Float { bits: 16 }, Language::Rust) => format!("half({n} % 2048)"),
            (Self::Float { bits: 16 }, Language::Hype) => {
                format!("{name}.from(u16.wrapping_from({n} % 2048)) / 2.0")
            }
            (Self::Float { .. }, Language::C) => format!("({name})({n} % 9999) / 8"),
            (Self::Float { .. }, Language::Rust) => {
                format!("({n} % 9999) as {name} / 8.0")
            }
            (Self::Float { .. }, Language::Hype) => {
                format!("{name}.from(u16.wrapping_from({n} % 9999)) / 8.0")
            }
        }
    }

    /// The number of the scalar `x`, another for each.
    fn number(self, language: Language, x: &str) -> String {
        match (self, language) {
            (Self::Float { bits: 16 }, Language::Rust) => format!("{x} as u64"),
            (
                Self::Float {
                    bits: bits @ (16 | 32),
                },
                Language::Hype,
            ) => {
                format!("u64.from(f{bits}_bits({x}))")
            }
            (Self::Float { bits }, _) => format!("f{bits}_bits({x})"),
            (_, Language::C) => format!("(uint64_t){x}"),
            (_, Language::Rust) => format!("{x} as u64"),
            (Self::Bool, Language::Hype) => format!("if {x} {{ 1 }} else {{ 0 }}"),
            (_, Language::Hype) => format!("u64.wrapping_from({x})"),
        }
    }
}

impl Ty {
    fn name(self, language: Language) -> String {
        match (self, language) {
            (Self::Scalar(scalar), _) => scalar.name(language),
            (Self::Struct(nth), Language::C) => format!("struct S{nth}"),
            (Self::Struct(nth), _) => format!("S{nth}"),
        }
    }

    /// Whether it is by itself what Rust has no type for.
    const fn is_half_of_rust(self, language: Language) -> bool {
        matches!(
            (self, language),
            (Self::Scalar(Scalar::Float { bits: 16 }), Language::Rust)
        )
    }

    /// Its name where it is passed by itself.
    fn passed_name(self, language: Language) -> String {
        if self.is_half_of_rust(language) {
            return "f32".to_owned();
        }
        self.name(language)
    }
}

/// The types of a seed, and the numbers they are made from.
#[derive(Debug)]
struct Maker {
    random: Random,
    structs: Vec<Vec<Field>>,
}

impl Maker {
    fn count(&mut self, end: u64) -> usize {
        usize::try_from(self.random.below(end)).unwrap()
    }

    const fn float(&mut self) -> Scalar {
        Scalar::Float {
            bits: 16 << self.random.below(3),
        }
    }

    const fn scalar(&mut self) -> Scalar {
        match self.random.below(8) {
            0 => Scalar::Bool,
            1 | 2 => self.float(),
            _ => Scalar::Int {
                is_signed: self.random.is_one_of(2),
                bits: 8 << self.random.below(4),
            },
        }
    }

    /// Some are of floats alone, of one type or of both, and some of small integers: they are passed by rules of
    /// their own, and end where no register does.
    fn add_struct(&mut self) {
        let kind = self.random.below(6);
        let float = self.float();
        let mut fields = Vec::new();
        for _ in 0..=self.random.below(FIELDS_MAX) {
            let ty = match kind {
                0 => Ty::Scalar(float),
                1 => Ty::Scalar(self.float()),
                2 => Ty::Scalar(Scalar::Int {
                    is_signed: self.random.is_one_of(2),
                    bits: 8 << self.random.below(2),
                }),
                _ if !self.structs.is_empty() && self.random.is_one_of(4) => {
                    let end = u64::try_from(self.structs.len()).unwrap();
                    Ty::Struct(self.count(end))
                }
                _ => Ty::Scalar(self.scalar()),
            };
            let count = self
                .random
                .is_one_of(5)
                .then(|| 1 + self.random.below(ARRAY_MAX));
            fields.push(Field { ty, count });
            if self.leaves_of(&fields, "").len() > LEAVES_MAX {
                fields.pop();
            }
        }
        if fields.is_empty() {
            fields.push(Field {
                ty: Ty::Scalar(float),
                count: None,
            });
        }
        self.structs.push(fields);
    }

    fn ty(&mut self) -> Ty {
        if self.random.is_one_of(3) {
            Ty::Scalar(self.scalar())
        } else {
            Ty::Struct(self.count(u64::try_from(self.structs.len()).unwrap()))
        }
    }

    /// The path of each scalar of a value at `path`.
    fn leaves(&self, ty: Ty, path: &str) -> Vec<(String, Scalar)> {
        match ty {
            Ty::Scalar(scalar) => vec![(path.to_owned(), scalar)],
            Ty::Struct(nth) => self.leaves_of(&self.structs[nth], path),
        }
    }

    fn leaves_of(&self, fields: &[Field], path: &str) -> Vec<(String, Scalar)> {
        let mut leaves = Vec::new();
        for (nth, field) in fields.iter().enumerate() {
            let path = format!("{path}.f{nth}");
            match field.count {
                None => leaves.extend(self.leaves(field.ty, &path)),
                Some(count) => {
                    for nth in 0..count {
                        leaves.extend(self.leaves(field.ty, &format!("{path}[{nth}]")));
                    }
                }
            }
        }
        leaves
    }

    /// A value made of the numbers from `n` plus `next` on, one for each scalar.
    fn value(&self, language: Language, ty: Ty, n: &str, next: &mut u64) -> String {
        let nth = match ty {
            Ty::Scalar(scalar) => {
                *next += 1;
                return scalar.of_number(language, &format!("nth({n}, {next})"));
            }
            Ty::Struct(nth) => nth,
        };
        let mut fields = Vec::new();
        for (nth, field) in self.structs[nth].iter().enumerate() {
            let value = match field.count {
                None => self.value(language, field.ty, n, next),
                Some(count) => {
                    let values: Vec<_> = (0..count)
                        .map(|_| self.value(language, field.ty, n, next))
                        .collect();
                    let values = values.join(", ");
                    if language == Language::C {
                        format!("{{ {values} }}")
                    } else {
                        format!("[{values}]")
                    }
                }
            };
            fields.push(if language == Language::C {
                format!(".f{nth} = {value}")
            } else {
                format!("f{nth}: {value}")
            });
        }
        let fields = fields.join(", ");
        match language {
            Language::C => format!("(struct S{nth}){{ {fields} }}"),
            Language::Rust => format!("S{nth} {{ {fields} }}"),
            Language::Hype => format!("S{nth}({fields})"),
        }
    }

    /// A value as [`Maker::value`] makes one, as it is passed by itself.
    fn passed(&self, language: Language, ty: Ty, n: &str, next: &mut u64) -> String {
        let value = self.value(language, ty, n, next);
        if ty.is_half_of_rust(language) {
            return format!("f32::from_bits({value} as u32)");
        }
        value
    }

    /// The number of every scalar of the values that are passed, at their paths.
    fn sum(&self, language: Language, values: &[(String, Ty)]) -> String {
        let mut sum = "7".to_owned();
        for (path, ty) in values {
            let path = if ty.is_half_of_rust(language) {
                &format!("({path}.to_bits() as u16)")
            } else {
                path
            };
            for (path, scalar) in self.leaves(*ty, path) {
                sum = format!("add({sum}, {})", scalar.number(language, &path));
            }
        }
        sum
    }

    /// The structs as each language declares them.
    fn declare(&self, language: Language, text: &mut String) {
        for (nth, fields) in self.structs.iter().enumerate() {
            let head = match language {
                Language::C => format!("struct S{nth}"),
                Language::Rust => format!("#[repr(C)] #[derive(Clone, Copy)] pub struct S{nth}"),
                Language::Hype => format!("@derive(Copy)\n@layout(c)\nstruct S{nth}"),
            };
            let fields = fields.iter().enumerate().map(|(nth, field)| {
                let ty = field.ty.name(language);
                match (language, field.count) {
                    (Language::C, None) => format!("{ty} f{nth};"),
                    (Language::C, Some(count)) => format!("{ty} f{nth}[{count}];"),
                    (_, None) => format!("f{nth}: {ty},"),
                    (Language::Rust, Some(count)) => format!("f{nth}: [{ty}; {count}],"),
                    (Language::Hype, Some(count)) => format!("f{nth}: Array[{ty}, {count}],"),
                }
            });
            let fields: Vec<_> = fields.collect();
            let end = if language == Language::C { ";" } else { "" };
            writeln!(text, "{head} {{ {} }}{end}", fields.join(" ")).unwrap();
        }
    }
}

/// What a function of the library and one of the program take and return: what they give is made from the numbers of all
/// they are given. The library has one more, which calls the program's.
#[derive(Debug)]
struct Signature {
    name: String,
    params: Vec<(String, Ty)>,
    ret: Ty,
}

impl Signature {
    /// The parameters, as a declaration has them or their types alone.
    fn params(&self, language: Language, is_named: bool) -> String {
        let params = self.params.iter().map(|(name, ty)| {
            let ty = ty.passed_name(language);
            match language {
                _ if !is_named => ty,
                Language::C => format!("{ty} {name}"),
                Language::Rust => format!("mut {name}: {ty}"),
                Language::Hype => format!("{name}: {ty}"),
            }
        });
        params.collect::<Vec<_>>().join(", ")
    }

    fn args(&self) -> String {
        let names: Vec<_> = self.params.iter().map(|(name, _)| name.as_str()).collect();
        names.join(", ")
    }

    /// The arguments, each a variable of its name.
    fn declare_args(&self, maker: &Maker, language: Language, seed: u64) -> String {
        let mut next = 0;
        let mut text = String::new();
        for (name, ty) in &self.params {
            let value = maker.passed(language, *ty, &seed.to_string(), &mut next);
            let ty = ty.passed_name(language);
            match language {
                Language::C => writeln!(text, "    {ty} {name} = {value};").unwrap(),
                Language::Rust => writeln!(text, "    let {name}: {ty} = {value};").unwrap(),
                Language::Hype => writeln!(text, "    let {name}: {ty} = {value}").unwrap(),
            }
        }
        text
    }

    /// The functions of one side: of the library, or of the program.
    fn written(&self, maker: &Maker, language: Language, seed: u64) -> String {
        let Self { name, ret, .. } = self;
        let params = self.params(language, true);
        let types = self.params(language, false);
        let args = self.args();
        let made = self.declare_args(maker, language, seed);
        let sum = maker.sum(language, &self.params);
        let of = |name: &str| maker.sum(language, &[(name.to_owned(), *ret)]);
        let is_right = format!("{} == {}", of("r"), of("e"));
        let result = maker.passed(language, *ret, "h", &mut 0);
        let ret = ret.passed_name(language);
        // What a function is given is its own to write to, and the caller's stays as it was.
        let written_to = |write: fn(&str) -> String| -> String {
            self.params.iter().map(|(name, _)| write(name)).collect()
        };
        match language {
            Language::C => {
                let spoiled =
                    written_to(|name| format!("    *(volatile uint8_t *)&{name} ^= 0xff;\n"));
                format!(
                    "\
{ret} foo_{name}({params}) {{
    uint64_t h = {sum};
{spoiled}    return {result};
}}

int32_t foo_calls_{name}({ret} (*f)({types})) {{
{made}    uint64_t h = {sum};
    {ret} e = {result};
    {ret} r = f({args});
    if ({sum} != h) return 1;
    return {is_right} ? 0 : 2;
}}
"
                )
            }
            Language::Rust => {
                let spoiled = written_to(|name| {
                    format!(
                        "    unsafe {{ (&raw mut {name}).cast::<u8>().write_volatile(0xff) }};\n"
                    )
                });
                format!(
                    "\
#[no_mangle]
pub extern \"C\" fn foo_{name}({params}) -> {ret} {{
    let h = {sum};
{spoiled}    {result}
}}

#[no_mangle]
pub extern \"C\" fn foo_calls_{name}(f: extern \"C\" fn({types}) -> {ret}) -> i32 {{
{made}    let h = {sum};
    let e: {ret} = {result};
    let r = f({args});
    if {sum} != h {{ return 1; }}
    if {is_right} {{ 0 }} else {{ 2 }}
}}
"
                )
            }
            Language::Hype => {
                let mut calls = String::new();
                for function in ["foo", "own", "at"] {
                    write!(
                        calls,
                        "\
    let r = unsafe {{ {function}_{name}({args}) }}
    check(\"{function}_{name}\", {is_right})
"
                    )
                    .unwrap();
                }
                format!(
                    "\
unsafe extern \"PATH\" fn foo_{name}({params}) -> {ret}
unsafe extern \"PATH\" fn foo_calls_{name}(f: extern fn({types}) -> {ret}) -> i32

extern fn own_{name}({params}) -> {ret} {{
    let h = {sum}
    {result}
}}

fn run_{name}() uses Out {{
{made}    let h = {sum}
    let e = {result}
    let at_{name}: extern fn({types}) -> {ret} = foo_{name}
{calls}    check(\"what {name} is given\", {sum} == h)
    check(\"foo_calls_{name}\", unsafe {{ foo_calls_{name}(own_{name}) }} == 0)
}}
"
                )
            }
        }
    }
}

impl RandomCalls {
    pub(crate) fn of(seed: u64) -> Self {
        let mut maker = Maker {
            random: Random::new(seed),
            structs: Vec::new(),
        };
        for _ in 0..STRUCTS {
            maker.add_struct();
        }
        let signatures = (0..FUNCTIONS).map(|nth| Signature {
            name: format!("f{nth}"),
            params: (0..=maker.random.below(PARAMS_MAX))
                .map(|nth| (format!("a{nth}"), maker.ty()))
                .collect(),
            ret: maker.ty(),
        });
        let signatures: Vec<_> = signatures.collect();
        let written = |language| {
            let mut text = String::new();
            maker.declare(language, &mut text);
            for (signature, seed) in signatures.iter().zip((0..).step_by(1000)) {
                text.push('\n');
                text.push_str(&signature.written(&maker, language, seed));
            }
            text
        };
        let mut calls = String::new();
        for signature in &signatures {
            writeln!(calls, "    run_{}()", signature.name).unwrap();
        }
        Self {
            program: format!(
                "{PRELUDE_OF_HYPE}\n{}\nfn main() uses Out {{\n{calls}    Out.print(\"ended\")\n}}\n",
                written(Language::Hype)
            ),
            in_c: format!("{PRELUDE_OF_C}\n{}", written(Language::C)),
            in_rust: format!("{PRELUDE_OF_RUST}\n{}", written(Language::Rust)),
        }
    }
}
