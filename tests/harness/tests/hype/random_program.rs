//! Programs made at random, each of a fixed seed, so a run holds the compilers to the same ones: what
//! goes wrong in one is found by what it prints, as
//! [Csmith](https://github.com/csmith-project/csmith) finds it.

use std::fmt::Write as _;
use std::ops::Range;

use crate::random::Random;

/// The functions of a program are in layers, and each calls those of the layer below alone, so a run
/// ends soon.
const LAYERS: usize = 3;
const FUNCTIONS_PER_LAYER: usize = 6;
const CALLS_PER_FUNCTION: usize = 4;
const STATEMENTS_MAX: u64 = 7;
/// How deep blocks and expressions go into each other.
const DEPTH_MAX: u32 = 3;

/// What each module declares beside its functions, some of it put in the place of its calls and some
/// not.
const PRELUDE: &str = "\
use core.marker.Copy
use std.out.Out

@derive(Copy)
struct Pair { x: i64, y: i64 }

@derive(Copy)
struct Held { at: &Pair, is_on: bool, n: i64 }

@derive(Copy)
enum Kind { Dot, Line(n: i64), Own(of: Pair), Far(at: &Pair) }

fn sum(p: &Pair) -> i64 { p.x.wrapping_mul(3).wrapping_add(p.y) }

@cold
fn read(p: &Pair, is_on: bool) -> i64 { if is_on { p.x ^ p.y } else { p.y } }

fn maybe(p: Option[&Pair], n: i64) -> i64 {
    let p = p else { return n }
    p.x.wrapping_sub(p.y).wrapping_add(n)
}

fn pick(a: &Pair, b: &Pair, is_first: bool) -> &Pair from (a, b) { if is_first { a } else { b } }

fn change(p: &mut Pair, n: i64) {
    p.y = p.x.wrapping_add(n)
    p.x = n
}

@cold
fn swap(p: &mut Pair) {
    let x = p.x
    p.x = p.y
    p.y = x
}

fn held(h: Held) -> i64 { read(h.at, h.is_on).wrapping_add(h.n) }

fn size(k: Kind) -> i64 {
    match k {
        .Dot => 1,
        .Line(n) => n,
        .Own(p) => sum(&p),
        .Far(p) => read(p, true),
    }
}
";

/// What stands before a `fn` that may wait, after a call of one and at the end of its head, till a
/// program is written as one that waits or as one that does not.
const ASYNC: &str = "<async>";
const AWAIT: &str = "<await>";
const USES: &str = "<uses>";

/// A program of a module a seed, each of which prints a number for each call of a function of its last
/// layer.
#[derive(Debug)]
pub(crate) struct RandomPrograms {
    modules: Vec<(String, String)>,
}

impl RandomPrograms {
    pub(crate) const LINES_PER_SEED: usize = FUNCTIONS_PER_LAYER * CALLS_PER_FUNCTION;

    pub(crate) fn of(seeds: Range<u64>) -> Self {
        let modules = seeds.map(|seed| (format!("seed{seed}"), Self::module(seed)));
        Self {
            modules: modules.collect(),
        }
    }

    fn module(seed: u64) -> String {
        let mut maker = Maker {
            random: Random::new(seed),
            text: String::from(PRELUDE),
            vars: Vec::new(),
            count: 0,
            layer: 0,
            loops: 0,
        };
        for layer in 0..LAYERS {
            for nth in 0..FUNCTIONS_PER_LAYER {
                maker.function(layer, nth);
            }
        }
        maker.run();
        maker.text
    }

    /// As a program that never waits.
    pub(crate) fn plain(&self) -> String {
        self.written(&Form::PLAIN)
    }

    /// As one whose every function waits, and gives the same.
    pub(crate) fn waiting(&self) -> String {
        self.written(&Form::WAITING)
    }

    /// The program's modules, from its `main` on.
    fn written(&self, form: &Form) -> String {
        let mut main = format!("{}use std.out.Out\n", form.names_of_main);
        let mut calls = String::new();
        let mut modules = String::new();
        for (name, text) in &self.modules {
            writeln!(main, "use {name}").unwrap();
            writeln!(calls, "    {name}.run(){AWAIT}").unwrap();
            write!(
                modules,
                "//- src/{name}.hype\n{}{text}{}",
                form.names, form.turn
            )
            .unwrap();
        }
        let text =
            format!("{main}\n{ASYNC}fn main()\n        uses Out{USES} {{\n{calls}}}\n{modules}");
        let text = text.replace(ASYNC, form.before).replace(AWAIT, form.after);
        text.replace(USES, form.used)
    }
}

/// What each mark of a program stands for, and what its modules have beside.
#[derive(Debug)]
struct Form {
    before: &'static str,
    after: &'static str,
    used: &'static str,
    names_of_main: &'static str,
    names: &'static str,
    turn: &'static str,
}

impl Form {
    const PLAIN: Self = Self {
        before: "",
        after: "",
        used: "",
        names_of_main: "",
        names: "",
        turn: "\nfn turn(n: i64) -> i64 { n }\n",
    };

    const WAITING: Self = Self {
        before: "async ",
        after: ".await()",
        used: ", Tasks",
        names_of_main: "use std.tasks.Tasks\n",
        names: "use std.clock.Duration\nuse std.tasks.Tasks\n",
        turn: "
async fn turn(n: i64) -> i64
        uses Tasks {
    if n & 3 == 0 { Tasks.sleep(Duration(ns: 0)).await().drop() }
    n
}
",
    };
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Ty {
    Word,
    Flag,
    Pair,
    Ref,
    Maybe,
    Held,
    Kind,
}

impl Ty {
    const ALL: [Self; 7] = [
        Self::Word,
        Self::Flag,
        Self::Pair,
        Self::Ref,
        Self::Maybe,
        Self::Held,
        Self::Kind,
    ];

    const fn name(self) -> &'static str {
        match self {
            Self::Word => "i64",
            Self::Flag => "bool",
            Self::Pair => "Pair",
            Self::Ref => "&Pair",
            Self::Maybe => "Option[&Pair]",
            Self::Held => "Held",
            Self::Kind => "Kind",
        }
    }
}

#[derive(Debug, Clone, Copy)]
struct Var {
    id: usize,
    ty: Ty,
    /// It is changed, and no reference to it is kept.
    is_mut: bool,
    uses: Uses,
}

/// How often a variable is read yet. What is read once is all the optimizer has to keep it for, which
/// a second use would hide.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Uses {
    Any,
    One,
    Over,
}

struct Maker {
    random: Random,
    text: String,
    /// Those the statement being written sees.
    vars: Vec<Var>,
    /// How many names were given.
    count: usize,
    layer: usize,
    /// How many loops the statement is in.
    loops: u32,
}

/// `text` in parentheses, and in no second ones.
fn grouped(text: String) -> String {
    if is_grouped(&text) {
        text
    } else {
        format!("({text})")
    }
}

/// `text` with no parentheses around the whole of it.
fn bare(text: &str) -> &str {
    if is_grouped(text) {
        &text[1..text.len() - 1]
    } else {
        text
    }
}

/// Whether the first parenthesis of `text` is closed by its last.
fn is_grouped(text: &str) -> bool {
    let mut depth = 0;
    let closed = text.bytes().position(|byte| {
        depth += i32::from(byte == b'(') - i32::from(byte == b')');
        depth == 0
    });
    text.starts_with('(') && closed == Some(text.len() - 1)
}

impl Maker {
    /// The next number of [splitmix64](https://prng.di.unimi.it/splitmix64.c), below `end`.
    fn name(&mut self, ty: Ty, is_mut: bool) -> String {
        let id = self.count;
        self.count += 1;
        let uses = Uses::Any;
        self.vars.push(Var {
            id,
            ty,
            is_mut,
            uses,
        });
        format!("v{id}")
    }

    /// Has the last variable be read once, in one of two cases.
    fn limit(&mut self) {
        if self.random.is_one_of(2) {
            self.vars.last_mut().expect("it was named").uses = Uses::One;
        }
    }

    /// One of the variables that `is_taken` takes, by its name.
    fn var(&mut self, is_taken: impl Fn(Var) -> bool) -> Option<String> {
        let seen = self.vars.iter().enumerate();
        let found: Vec<usize> = seen
            .filter(|&(_, &var)| var.uses != Uses::Over && is_taken(var))
            .map(|(nth, _)| nth)
            .collect();
        if found.is_empty() {
            return None;
        }
        let nth = self.random.below(u64::try_from(found.len()).unwrap());
        // One made to be read once is, where the last is one.
        let nth = match self.vars[found[found.len() - 1]].uses {
            Uses::One => found.len() - 1,
            _ => usize::try_from(nth).unwrap(),
        };
        let var = &mut self.vars[found[nth]];
        if var.uses == Uses::One {
            var.uses = Uses::Over;
        }
        Some(format!("v{}", var.id))
    }

    fn function(&mut self, layer: usize, nth: usize) {
        self.layer = layer;
        self.vars.clear();
        let cold = if self.random.is_one_of(3) {
            "@cold\n"
        } else {
            ""
        };
        let params = [
            Ty::Word,
            Ty::Word,
            Ty::Flag,
            Ty::Pair,
            Ty::Ref,
            Ty::Maybe,
            Ty::Kind,
        ];
        let params = params.map(|ty| {
            let of = ty.name();
            format!("{}: {of}", self.name(ty, false))
        });
        let params = params.join(", ");
        writeln!(
            self.text,
            "\n{cold}{ASYNC}fn f{layer}_{nth}({params}) -> i64\n        uses Out{USES} {{"
        )
        .unwrap();
        self.block(0);
        let result = self.word(0);
        writeln!(self.text, "    {result}\n}}").unwrap();
    }

    fn run(&mut self) {
        let last = LAYERS - 1;
        writeln!(
            self.text,
            "\npub {ASYNC}fn run()\n        uses Out{USES} {{"
        )
        .unwrap();
        self.vars.clear();
        self.layer = LAYERS;
        for _ in 0..3 {
            let pair = format!(
                "Pair(x: {}, y: {})",
                self.random.below(9),
                self.random.below(9)
            );
            let name = self.name(Ty::Pair, false);
            writeln!(self.text, "    let {name} = {pair}").unwrap();
        }
        for nth in 0..FUNCTIONS_PER_LAYER {
            for _ in 0..CALLS_PER_FUNCTION {
                let args = self.args(DEPTH_MAX);
                writeln!(self.text, "    Out.print(f{last}_{nth}({args}){AWAIT})").unwrap();
            }
        }
        self.text.push_str("}\n");
    }

    /// The statements of a block, whose names end with it but in the first of a function.
    fn block(&mut self, depth: u32) {
        for _ in 0..=self.random.below(STATEMENTS_MAX) {
            self.statement(depth);
        }
    }

    fn inner(&mut self, depth: u32) {
        let seen = self.vars.len();
        self.block(depth + 1);
        self.vars.truncate(seen);
    }

    fn statement(&mut self, depth: u32) {
        let pad = "    ".repeat(usize::try_from(depth).unwrap() + 1);
        let kinds = if depth == DEPTH_MAX { 8 } else { 13 };
        match self.random.below(kinds) {
            0..=2 => {
                let ty = Ty::ALL[usize::try_from(self.random.below(7)).unwrap()];
                let value = self.value(ty, 0);
                let name = self.name(ty, false);
                let of = ty.name();
                writeln!(self.text, "{pad}let {name}: {of} = {value}").unwrap();
                self.limit();
            }
            3 => {
                let ty = if self.random.is_one_of(2) {
                    Ty::Word
                } else {
                    Ty::Pair
                };
                let value = self.value(ty, 0);
                let name = self.name(ty, true);
                writeln!(self.text, "{pad}mut {name} = {value}").unwrap();
            }
            4 => {
                let Some(name) = self.var(|var| var.is_mut && var.ty == Ty::Word) else {
                    return;
                };
                let value = self.word(0);
                writeln!(self.text, "{pad}{name} = {value}").unwrap();
            }
            5 | 6 => {
                let Some(name) = self.var(|var| var.is_mut && var.ty == Ty::Pair) else {
                    return;
                };
                let line = match self.random.below(6) {
                    0 => format!("{name}.x = {}", self.word(0)),
                    1 => format!("{name}.y = {}", self.word(0)),
                    2 => format!("swap(&mut {name})"),
                    3 => format!("defer swap(&mut {name})"),
                    4 => format!("{name} = {}", self.value(Ty::Pair, 0)),
                    _ => {
                        // What a call is lent is not read by its other arguments.
                        let n = self.word(1);
                        let given = self.name(Ty::Word, false);
                        format!("let {given} = {n}\n{pad}change(&mut {name}, {given})")
                    }
                };
                writeln!(self.text, "{pad}{line}").unwrap();
            }
            7 => self.joined(&pad),
            8 | 9 => {
                let test = self.flag(0);
                writeln!(self.text, "{pad}if {} {{", bare(&test)).unwrap();
                self.inner(depth);
                if self.random.is_one_of(4) {
                    let given = self.word(1);
                    writeln!(self.text, "{pad}    return {given}").unwrap();
                }
                if self.random.is_one_of(2) {
                    writeln!(self.text, "{pad}}} else {{").unwrap();
                    self.inner(depth);
                }
                writeln!(self.text, "{pad}}}").unwrap();
            }
            10 => {
                let of = self.value(Ty::Maybe, 0);
                let seen = self.vars.len();
                let maybe = self.name(Ty::Maybe, false);
                writeln!(self.text, "{pad}let {maybe}: Option[&Pair] = {of}").unwrap();
                let name = self.name(Ty::Ref, false);
                writeln!(self.text, "{pad}if {maybe} is Some({name}) {{").unwrap();
                self.inner(depth);
                self.vars.truncate(seen);
                writeln!(self.text, "{pad}}}").unwrap();
            }
            _ => {
                if self.loops == 2 {
                    return;
                }
                let turns = 1 + self.random.below(3);
                let seen = self.vars.len();
                let name = self.name(Ty::Word, false);
                writeln!(self.text, "{pad}for {name} in 0_i64..{turns} {{").unwrap();
                self.loops += 1;
                self.inner(depth);
                if self.random.is_one_of(3) {
                    let out = if self.random.is_one_of(2) {
                        "break"
                    } else {
                        "continue"
                    };
                    let test = self.flag(1);
                    writeln!(self.text, "{pad}    if {} {{ {out} }}", bare(&test)).unwrap();
                    self.inner(depth);
                }
                self.loops -= 1;
                self.vars.truncate(seen);
                writeln!(self.text, "{pad}}}").unwrap();
            }
        }
    }

    /// A pair written on two ways, whose address is read once, where it meets another's.
    fn joined(&mut self, pad: &str) {
        let inner = DEPTH_MAX - 1;
        let tests = [(); 4].map(|()| self.flag(inner));
        let n = [(); 8].map(|()| self.leaf());
        let [first, second, held] = [(); 3].map(|()| {
            self.count += 1;
            self.count - 1
        });
        let given = self.name(Ty::Word, false);
        let lines = [
            format!(
                "let v{first} = if {} {{ Pair(x: {}, y: {}) }} else {{ Pair(x: {}, y: {}) }}",
                bare(&tests[0]),
                n[0],
                n[1],
                n[2],
                n[3]
            ),
            format!("let v{second} = Pair(x: {}, y: {})", n[4], n[5]),
            format!(
                "let v{held} = if {} {{ Held(at: &v{first}, is_on: {} && {}, n: {}) }} else {{ \
                 Held(at: &v{second}, is_on: false, n: {}) }}",
                bare(&tests[1]),
                tests[2],
                tests[3],
                n[6],
                n[7]
            ),
            format!("let {given} = held(v{held})"),
        ];
        for line in lines {
            writeln!(self.text, "{pad}{line}").unwrap();
        }
    }

    fn value(&mut self, ty: Ty, depth: u32) -> String {
        if depth < DEPTH_MAX && self.random.is_one_of(5) {
            let (test, yes, no) = (
                self.flag(depth + 1),
                self.value(ty, depth + 1),
                self.value(ty, depth + 1),
            );
            return format!("(if {} {{ {yes} }} else {{ {no} }})", bare(&test));
        }
        if self.random.is_one_of(2)
            && let Some(name) = self.var(|var| var.ty == ty)
        {
            return name;
        }
        let inner = depth + 1;
        match ty {
            Ty::Word => self.word(depth),
            Ty::Flag => self.flag(depth),
            Ty::Pair => {
                if self.random.is_one_of(3) {
                    return format!("*{}", self.reference(inner));
                }
                format!("Pair(x: {}, y: {})", self.word(inner), self.word(inner))
            }
            Ty::Ref => self.reference(depth),
            Ty::Maybe => {
                if self.random.is_one_of(4) {
                    String::from("None")
                } else {
                    format!("Some({})", self.reference(inner))
                }
            }
            Ty::Held => {
                let (at, is_on, n) = (self.reference(inner), self.flag(inner), self.word(inner));
                format!("Held(at: {at}, is_on: {is_on}, n: {n})")
            }
            Ty::Kind => match self.random.below(4) {
                0 => String::from("Kind.Dot"),
                1 => format!("Kind.Line({})", self.word(inner)),
                2 => format!("Kind.Own({})", self.value(Ty::Pair, inner)),
                _ => format!("Kind.Far({})", self.reference(inner)),
            },
        }
    }

    /// A reference to a pair that is not changed.
    fn reference(&mut self, depth: u32) -> String {
        if depth < DEPTH_MAX && self.random.is_one_of(3) {
            let (a, b, test) = (
                self.reference(depth + 1),
                self.reference(depth + 1),
                self.flag(depth + 1),
            );
            return if self.random.is_one_of(2) {
                format!("pick({a}, {b}, {test})")
            } else {
                format!("(if {} {{ {a} }} else {{ {b} }})", bare(&test))
            };
        }
        if self.random.is_one_of(3)
            && let Some(name) = self.var(|var| var.ty == Ty::Ref)
        {
            return name;
        }
        let name = self.var(|var| var.ty == Ty::Pair && !var.is_mut);
        format!("&{}", name.expect("a function takes one"))
    }

    fn flag(&mut self, depth: u32) -> String {
        if self.random.is_one_of(4)
            && let Some(name) = self.var(|var| var.ty == Ty::Flag)
        {
            return name;
        }
        let inner = depth + 1;
        if depth >= DEPTH_MAX {
            return format!("{} < {}", self.leaf(), self.leaf());
        }
        match self.random.below(5) {
            0 => format!("({} && {})", self.flag(inner), self.flag(inner)),
            1 => format!("({} || {})", self.flag(inner), self.flag(inner)),
            2 => format!("!{}", grouped(self.flag(inner))),
            3 => format!("({} & 1 == 0)", self.leaf()),
            _ => {
                let by = ["<", "==", ">=", "!="][usize::try_from(self.random.below(4)).unwrap()];
                format!("({} {by} {})", self.word(inner), self.word(inner))
            }
        }
    }

    /// A number that is there already.
    fn leaf(&mut self) -> String {
        match self.random.below(4) {
            0 => format!("{}_i64", self.random.below(5)),
            1 => {
                let name = self.var(|var| matches!(var.ty, Ty::Pair | Ty::Ref));
                let part = if self.random.is_one_of(2) { "x" } else { "y" };
                format!("{}.{part}", name.expect("a function takes one"))
            }
            _ => match self.var(|var| var.ty == Ty::Word) {
                Some(name) => name,
                None => String::from("7_i64"),
            },
        }
    }

    fn word(&mut self, depth: u32) -> String {
        if depth >= DEPTH_MAX {
            return self.leaf();
        }
        let inner = depth + 1;
        match self.random.below(14) {
            0..=2 => self.leaf(),
            3..=5 => {
                let by = ["add", "sub", "mul"][usize::try_from(self.random.below(3)).unwrap()];
                format!(
                    "{}.wrapping_{by}({})",
                    grouped(self.word(inner)),
                    self.word(inner)
                )
            }
            6 => {
                let by = ["^", "&", "|"][usize::try_from(self.random.below(3)).unwrap()];
                format!(
                    "({} {by} {})",
                    grouped(self.word(inner)),
                    grouped(self.word(inner))
                )
            }
            7 => format!(
                "({} >> {})",
                grouped(self.word(inner)),
                1 + self.random.below(8)
            ),
            8 => format!("read({}, {})", self.reference(inner), self.flag(inner)),
            9 => format!(
                "maybe({}, {})",
                self.value(Ty::Maybe, inner),
                self.word(inner)
            ),
            10 => format!("size({})", self.value(Ty::Kind, inner)),
            11 => format!("held({})", self.value(Ty::Held, inner)),
            12 => format!("turn({}){AWAIT}", self.word(inner)),
            _ => {
                if self.layer == 0 {
                    return format!("sum({})", self.reference(inner));
                }
                let layer = self.layer - 1;
                let nth = self
                    .random
                    .below(u64::try_from(FUNCTIONS_PER_LAYER).unwrap());
                let args = self.args(inner);
                format!("f{layer}_{nth}({args}){AWAIT}")
            }
        }
    }

    /// The arguments of a function of the program.
    fn args(&mut self, depth: u32) -> String {
        [
            self.word(depth),
            self.word(depth),
            self.flag(depth),
            self.value(Ty::Pair, depth),
            self.reference(depth),
            self.value(Ty::Maybe, depth),
            self.value(Ty::Kind, depth),
        ]
        .join(", ")
    }
}
