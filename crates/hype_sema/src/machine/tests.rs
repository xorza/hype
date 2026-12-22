use alloc::format;
use alloc::string::String;
use core::fmt::Write as _;

use hype_source::{SourceFile, Span};

use hype_syntax::FloatType;
use hype_target::Target;

use super::*;

/// How many calls a test's machine runs inside one another, where the test gives no bound
/// of its own.
const CALLS_MAX: u32 = 10_000;

/// A program of one module, `main`, with nothing wrong, and its `fn main`.
struct Checked {
    program: Program,
    entry: InstanceId,
}

/// How a run ended, and what it gave `debug_i64` until then.
#[derive(Debug, PartialEq, Eq)]
struct Run {
    outcome: Outcome,
    printed: Vec<i64>,
}

impl Checked {
    /// Each program prints through `debug_i64`, which the test answers.
    fn new(main: &str) -> Self {
        let file = |name: &str, text: String| SourceFile::new(String::from(name), text).unwrap();
        let mut program = Program::new(Target::from_name("aarch64-linux").unwrap());
        let package = program.add_package(
            file(
                "package.hype",
                String::from("name = \"test.program\"\nunsafe = true"),
            ),
            "program",
        );
        let main = format!("unsafe extern fn debug_i64(x: i64)\n{main}");
        program.add_module(package, &["main"], file("src/main.hype", main));
        program.check();
        let mut errors = String::new();
        for diagnostic in program.diagnostics() {
            diagnostic.render(program.files(), &mut errors);
        }
        assert_eq!(errors, "");
        let entry = program.entry(package).unwrap();
        Self { program, entry }
    }

    /// Runs `main` for `fuel` steps at most.
    fn run(&self, fuel: u64) -> Run {
        self.run_nested(fuel, CALLS_MAX)
    }

    /// Runs `main` for `fuel` steps and `calls_max` calls inside one another at most.
    fn run_nested(&self, fuel: u64, calls_max: u32) -> Run {
        let program = &self.program;
        let mut machine = Machine::new(fuel, calls_max);
        let mut outcome = machine.call(program, self.entry);
        let mut printed = Vec::new();
        while let Outcome::Extern(ExternCall::Function { callee }) = outcome {
            assert_eq!(program.name(callee), "debug_i64");
            let &[ExternArg::Value(Value::Int { ty, bits })] = machine.args() else {
                panic!("`debug_i64` takes one integer, not {:?}", machine.args());
            };
            assert_eq!(ty, int::named("i64"));
            printed.push(bits.cast_signed());
            outcome = machine
                .resume(program, ExternResult::Value(Value::Unit))
                .unwrap();
        }
        Run { outcome, printed }
    }

    /// How a run with all the fuel there is ends.
    fn outcome(&self) -> Outcome {
        self.run(u64::MAX).outcome
    }

    fn text(&self) -> &str {
        self.program.files()[self.program.def_file(self.program.instance(self.entry).def)].text()
    }

    /// Where `text` is first written in the module.
    fn at(&self, text: &str) -> Location {
        self.at_offset(self.text().find(text).unwrap(), text)
    }

    /// Where `text` is last written in the module.
    fn at_last(&self, text: &str) -> Location {
        self.at_offset(self.text().rfind(text).unwrap(), text)
    }

    fn at_offset(&self, start: usize, text: &str) -> Location {
        let file = self.program.def_file(self.program.instance(self.entry).def);
        let offset = |offset: usize| u32::try_from(offset).unwrap();
        Location {
            file,
            span: Span::new(offset(start), offset(start + text.len())),
        }
    }
}

/// What a run of `main` gives `debug_i64`, when it returns.
fn printed(main: &str) -> Vec<i64> {
    let run = Checked::new(main).run(u64::MAX);
    assert_eq!(run.outcome, Outcome::Returned, "{main}");
    run.printed
}

#[test]
fn calls_and_loops_run_to_the_end() {
    let main = "
fn fib(n: i64) -> i64 {
    if n < 2 { n } else { fib(n - 1) + fib(n - 2) }
}

fn main() {
    unsafe { debug_i64(fib(20)) }
    mut i = 0_i64
    mut sum = 0_i64
    while i < 10 {
        i += 1
        if i % 2 == 0 { continue }
        sum += i
    }
    unsafe { debug_i64(sum) }
    loop {
        sum -= 7
        if sum < 0 { break }
    }
    unsafe { debug_i64(sum) }
}";
    // fib(20), then 1 + 3 + 5 + 7 + 9, then 25 - 4 * 7.
    assert_eq!(printed(main), [6765, 25, -3]);
}

#[test]
fn a_struct_moves_with_every_field() {
    let main = "
struct Point { x: i64, y: i64 }
struct Line { tag: u8, from: Point, to: Point }

fn swap(p: Point) -> Point { Point(y: p.x, x: p.y) }

fn main() {
    mut line = Line(tag: 7, from: Point(x: 1, y: 2), to: swap(Point(x: 3, y: 4)))
    unsafe { debug_i64(line.to.x * 10 + line.to.y) }
    line.from.y += line.to.x
    line.to = swap(Point(x: line.from.x, y: line.from.y))
    unsafe { debug_i64(line.to.x * 10 + line.to.y) }
    let from_x = line.from.x
    mut moved = line.move()
    moved.from.x = 9
    unsafe { debug_i64(from_x * 10 + moved.from.x) }
    if moved.tag == 7 { unsafe { debug_i64(moved.from.y) } }
}";
    // `to` is (4, 3); `from.y` is 2 + 4, so `to` is (6, 1); `moved` holds what `line` held.
    assert_eq!(printed(main), [43, 61, 19, 6]);
}

#[test]
fn a_number_narrower_than_its_bytes_keeps_its_sign() {
    let main = "
fn main() {
    mut seven = -64_i7
    seven += 1
    if seven == -63 && seven < 0 { unsafe { debug_i64(7) } }
    mut nine = -256_i9
    nine += 1
    if nine == -255 && nine < 0 { unsafe { debug_i64(9) } }
    mut wide = 8589934591_u33
    wide -= 1
    if wide == 8589934590 && wide > 4294967296 { unsafe { debug_i64(33) } }
    let bit = !(0_u1)
    if bit == 1 { unsafe { debug_i64(1) } }
    let float = 1.5_f32 + 2.25
    if float == 3.75 && -float < 0.0 { unsafe { debug_i64(32) } }
    let double = 0.1_f64 + 0.2
    if double != 0.3 && !(double < 0.3) { unsafe { debug_i64(64) } }
}";
    assert_eq!(printed(main), [7, 9, 33, 1, 32, 64]);
}

#[test]
fn the_right_side_of_and_and_or_runs_only_when_it_decides() {
    let main = "
fn noisy(x: i64, result: bool) -> bool {
    unsafe { debug_i64(x) }
    result
}

fn main() {
    let a = false && noisy(1, true)
    let b = true || noisy(2, false)
    let c = true && noisy(3, false)
    let d = false || noisy(4, true)
    if !a && b && !c && d { unsafe { debug_i64(5) } }
}";
    assert_eq!(printed(main), [3, 4, 5]);
}

#[test]
fn operands_run_from_left_to_right() {
    let main = "
struct Pair { a: i64, b: i64 }

fn noisy(x: i64) -> i64 {
    unsafe { debug_i64(x) }
    x
}

fn main() {
    mut a = 1_i64
    let sum = a + { a = 5
                    10 } + a
    unsafe { debug_i64(sum) }
    a += { a = 100
           1 }
    unsafe { debug_i64(a) }
    let pair = Pair(b: noisy(2), a: noisy(3))
    unsafe { debug_i64(noisy(4) - noisy(5) + pair.a) }
}";
    // 1 + 10 + 5; then 5 + 1, the place read before the value runs; a struct's fields run
    // as written.
    assert_eq!(printed(main), [16, 6, 2, 3, 4, 5, 2]);
}

#[test]
fn a_panic_is_where_the_operation_is_written() {
    // (the lines of `main`, the operation that panics, how)
    let cases = [
        (
            "let a = 127_i8\nlet b = a + 1",
            "a + 1",
            PanicKind::Overflow,
        ),
        ("let a = 0_u8\nlet b = a - 1", "a - 1", PanicKind::Overflow),
        // A value nothing takes is still made.
        ("let a = 0_u8\n(a - 1).drop()", "a - 1", PanicKind::Overflow),
        ("let a = -128_i8\n(-a).drop()", "-a", PanicKind::Overflow),
        ("let a = 16_u8\nlet b = a * a", "a * a", PanicKind::Overflow),
        ("mut a = 255_u8\na += 1", "a += 1", PanicKind::Overflow),
        ("let a = -128_i8\nlet b = -a", "-a", PanicKind::Overflow),
        (
            "let a = -128_i8\nlet b = a / -1",
            "a / -1",
            PanicKind::Overflow,
        ),
        (
            "let a = 1_u8\nlet b = a << 8",
            "a << 8",
            PanicKind::Overflow,
        ),
        (
            "let a = 1_i8\nlet b = a >> -1",
            "a >> -1",
            PanicKind::Overflow,
        ),
        (
            "let a = 0_i64\nlet b = 1 / a",
            "1 / a",
            PanicKind::DivisionByZero,
        ),
        (
            "let a = 0_i64\nlet b = 1 % a",
            "1 % a",
            PanicKind::DivisionByZero,
        ),
        ("let a = half(0)", "100 / x", PanicKind::DivisionByZero),
    ];
    for (lines, operation, kind) in cases {
        let main = format!(
            "fn half(x: i64) -> i64 {{ 100 / x }}\n\
             fn main() {{\nunsafe {{ debug_i64(1) }}\n{lines}\nunsafe {{ debug_i64(2) }}\n}}"
        );
        let checked = Checked::new(&main);
        let expected = Run {
            outcome: Outcome::Panicked {
                kind,
                at: checked.at(operation),
            },
            printed: Vec::from([1]),
        };
        assert_eq!(checked.run(u64::MAX), expected, "{lines}");
    }
}

#[test]
fn what_does_not_panic_at_an_end_goes_on() {
    let main = "
fn main() {
    let a = -128_i8
    let b = a % -1
    let c = (a + 127) - 127
    let d = 1_u8 << 7
    let e = d << 1
    if b == 0 && c == a && d == 128 && e == 0 { unsafe { debug_i64(1) } }
}";
    assert_eq!(printed(main), [1]);
}

/// A program that calls `down` inside itself `depth` times after the first.
fn recursion(depth: u32) -> Checked {
    Checked::new(&format!(
        "fn down(n: u32) {{ if n > 0 {{ down(n - 1) }} }}\nfn main() {{ down({depth}) }}"
    ))
}

#[test]
fn calls_nest_as_deep_as_the_bound() {
    // `main`, then `down` of 9998 to 0: 10 000 calls.
    assert_eq!(recursion(9_998).outcome(), Outcome::Returned);

    let deeper = recursion(9_999);
    let at = deeper.at("down(n - 1)");
    let too_deep = Outcome::TooDeep { at };
    assert_eq!(deeper.outcome(), too_deep);
    // The bound is the machine's: one call more fits a machine given one more.
    assert_eq!(
        deeper.run_nested(u64::MAX, 10_001).outcome,
        Outcome::Returned
    );
    assert_eq!(deeper.run_nested(u64::MAX, 10_000).outcome, too_deep);
    // A machine given none runs the first call no more than any other.
    let at = deeper.at("main");
    let entry = Outcome::TooDeep { at };
    assert_eq!(deeper.run_nested(u64::MAX, 0).outcome, entry);
}

#[test]
fn calls_with_no_local_nest_as_deep_as_the_bytes() {
    // No call here holds a byte of its own, so each takes 16 of the 8 MiB: 524 288 fit,
    // `main` and 524 287 of `down`. Each runs one step, its call, and the step of the last
    // `down` that fits is the call with no room: the 524 288th.
    let endless = Checked::new("fn main() { down() }\nfn down() { down() }");
    let at = endless.at_last("down()");
    let too_deep = Outcome::TooDeep { at };
    assert_eq!(endless.run_nested(524_288, u32::MAX).outcome, too_deep);
    assert_eq!(endless.run_nested(u64::MAX, u32::MAX).outcome, too_deep);
    // One step fewer and that call is not reached: every call before it had room.
    assert_eq!(
        endless.run_nested(524_287, u32::MAX).outcome,
        Outcome::OutOfFuel
    );
}

#[test]
fn locals_take_as_many_bytes_as_the_bound() {
    // `S7` is 8 * 2^7 bytes. A call of `deep` holds one beside a `u32`, a `bool`, the `u32`
    // of `n - 1` and the flag that says whether `s` still holds its value, 1034 bytes, and
    // its own 16: 1050. `main` holds one `S7` and its 16, so with 8 MiB
    // (8 388 608 - 1040) / 1050 = 7988.2 calls of `deep` fit: `deep` of 7987 to 0.
    let source = |depth: u32| {
        let mut main = String::from("struct S0 { a: u64 }\nfn s0() -> S0 { S0(a: 0) }\n");
        for (m, n) in (0..7).zip(1..) {
            writeln!(
                main,
                "struct S{n} {{ a: S{m}, b: S{m} }}\n\
                 fn s{n}() -> S{n} {{ S{n}(a: s{m}(), b: s{m}()) }}"
            )
            .unwrap();
        }
        writeln!(
            main,
            "fn deep(n: u32, s: S7) {{ if n > 0 {{ deep(n - 1, s.move()) }} }}\n\
             fn main() {{ deep({depth}, s7()) }}"
        )
        .unwrap();
        main
    };
    assert_eq!(Checked::new(&source(7_987)).outcome(), Outcome::Returned);

    let deeper = Checked::new(&source(7_988));
    let at = deeper.at("deep(n - 1, s.move())");
    assert_eq!(deeper.outcome(), Outcome::TooDeep { at });
}

#[test]
fn a_run_takes_as_many_steps_as_its_fuel() {
    let empty = Checked::new("fn main() { }");
    assert_eq!(empty.run(1).outcome, Outcome::Returned);
    assert_eq!(empty.run(0).outcome, Outcome::OutOfFuel);

    // The storage of `i`, `i = 0` and a jump; four times the storage of the condition, the
    // condition and its branch; three times that storage's end, `i += 1` and a jump; once
    // that storage's end and a jump out; the end of `i`'s storage and the return:
    // 3 + 4 * 3 + 3 * 3 + 2 + 2.
    let counted = Checked::new("fn main() {\nmut i = 0_u8\nwhile i < 3 { i += 1 }\n}");
    assert_eq!(counted.run(28).outcome, Outcome::Returned);
    assert_eq!(counted.run(27).outcome, Outcome::OutOfFuel);

    let endless = Checked::new("fn main() { loop { } }");
    assert_eq!(endless.run(1_000).outcome, Outcome::OutOfFuel);
}

#[test]
fn an_external_call_waits_for_a_result_of_its_type() {
    let main = r#"
unsafe extern fn get(flag: bool, x: f32, n: i7) -> i64
unsafe extern fn exit(status: i32) -> Never
unsafe extern fn debug_str(text: &Str, other: &Str)
unsafe extern fn fcntl(fd: i32, ...) -> i32

fn main() {
    let x = unsafe { get(true, 1.5, -3) }
    let p: *i64 = &x
    let n = 7_u32
    unsafe { fcntl(2, p, n, -1_i64, 0.5_f64).drop() }
    let s = "é\t!"
    let r = &s
    unsafe { debug_str(*r, "") }
    unsafe { debug_i64(x + 1) }
    unsafe { exit(3) }
}"#;
    let Checked { program, entry } = Checked::new(main);
    let mut machine = Machine::new(u64::MAX, CALLS_MAX);
    let value = ExternResult::Value;
    let Outcome::Extern(ExternCall::Function { callee }) = machine.call(&program, entry) else {
        panic!("the run stops at `get`");
    };
    assert_eq!(program.name(callee), "get");
    let i64 = int::named("i64");
    let minus_three = Value::Int {
        ty: int::named("i7"),
        bits: (-3_i64).cast_unsigned(),
    };
    let one_and_a_half = Value::Float {
        ty: FloatType::F32,
        bits: u64::from(1.5_f32.to_bits()),
    };
    assert_eq!(
        machine.args(),
        [Value::Bool(true), one_and_a_half, minus_three].map(ExternArg::Value)
    );

    assert_eq!(machine.resume(&program, value(Value::Unit)), Err(WrongType));
    assert_eq!(
        machine.resume(&program, value(Value::Bool(true))),
        Err(WrongType)
    );
    assert_eq!(machine.resume(&program, value(minus_three)), Err(WrongType));
    let Ok(Outcome::Extern(ExternCall::Function { callee })) =
        machine.resume(&program, value(Value::Int { ty: i64, bits: 41 }))
    else {
        panic!("the run stops at `fcntl`");
    };
    assert_eq!(program.name(callee), "fcntl");
    // Past `...` each argument of its own type: a pointer, a binding's and literals'.
    let ExternArg::Pointer(lent) = machine.args()[1] else {
        panic!("a pointer is one, not {:?}", machine.args()[1]);
    };
    // The host reads and writes the program's memory through it, and no byte past it.
    assert_eq!(machine.lent(lent, 8), Ok(&[41, 0, 0, 0, 0, 0, 0, 0][..]));
    assert_eq!(machine.lent(lent, 9), Err(Undefined::OutOfBounds));
    assert_eq!(machine.lent_text(lent), Ok(&[41][..]));
    assert_eq!(machine.fill(lent, &[0x61, 0x62, 0]), Ok(()));
    assert_eq!(machine.lent_text(lent), Ok(&b"ab"[..]));
    assert_eq!(machine.fill(lent, &[1; 8]), Ok(()));
    assert_eq!(machine.lent_text(lent), Err(Undefined::OutOfBounds));
    assert_eq!(machine.fill(lent, &[0; 9]), Err(Undefined::OutOfBounds));
    assert_eq!(machine.fill(lent, &[41, 0, 0, 0, 0, 0, 0, 0]), Ok(()));
    let result = ExternResult::Pointer(lent);
    assert_eq!(machine.resume(&program, result), Err(WrongType));
    assert_eq!(
        machine.args(),
        [
            ExternArg::Value(Value::Int {
                ty: int::named("i32"),
                bits: 2,
            }),
            ExternArg::Pointer(lent),
            ExternArg::Value(Value::Int {
                ty: int::named("u32"),
                bits: 7,
            }),
            ExternArg::Value(Value::Int {
                ty: i64,
                bits: u64::MAX,
            }),
            ExternArg::Value(Value::Float {
                ty: FloatType::F64,
                bits: 0.5_f64.to_bits(),
            }),
        ]
    );
    let Ok(Outcome::Extern(ExternCall::Function { callee })) = machine.resume(
        &program,
        value(Value::Int {
            ty: int::named("i32"),
            bits: 0,
        }),
    ) else {
        panic!("the run stops at `debug_str`");
    };
    assert_eq!(program.name(callee), "debug_str");
    // Each text is the bytes it refers to: through a reference, and a literal's own.
    let &[ExternArg::Text(text), ExternArg::Text(other)] = machine.args() else {
        panic!("`debug_str` takes two texts, not {:?}", machine.args());
    };
    assert_eq!(machine.text(text), "é\t!".as_bytes());
    assert_eq!(machine.text(other), b"");
    // No external function returns a text.
    let literal = program
        .values
        .iter()
        .find(|value| matches!(value, Value::Str(_)));
    assert_eq!(
        machine.resume(&program, value(*literal.unwrap())),
        Err(WrongType)
    );

    let Ok(Outcome::Extern(ExternCall::Function { callee })) =
        machine.resume(&program, value(Value::Unit))
    else {
        panic!("the run stops at `debug_i64`");
    };
    assert_eq!(program.name(callee), "debug_i64");
    assert_eq!(
        machine.args(),
        [ExternArg::Value(Value::Int { ty: i64, bits: 42 })]
    );

    let Ok(Outcome::Extern(ExternCall::Function { callee })) =
        machine.resume(&program, value(Value::Unit))
    else {
        panic!("the run stops at `exit`");
    };
    assert_eq!(program.name(callee), "exit");
    // A function that does not return has no result to give.
    assert_eq!(machine.resume(&program, value(Value::Unit)), Err(WrongType));
}

#[test]
#[should_panic(expected = "the run did not stop at an external call")]
fn a_run_that_ended_has_no_arguments() {
    let Checked { program, entry } = Checked::new("fn main() { }");
    let mut machine = Machine::new(u64::MAX, CALLS_MAX);
    assert_eq!(machine.call(&program, entry), Outcome::Returned);
    let _ = machine.args();
}

#[test]
#[should_panic(expected = "an instance of a program that runs has its body")]
fn a_program_with_an_error_is_not_run() {
    let file = |name: &str, text: &str| SourceFile::new(name.into(), text.into()).unwrap();
    let mut program = Program::new(Target::from_name("aarch64-linux").unwrap());
    let package = program.add_package(file("package.hype", "name = \"test.program\""), "program");
    program.add_module(
        package,
        &["main"],
        file("src/main.hype", "fn main() { missing }"),
    );
    program.check();
    let entry = program.entry(package).unwrap();
    let _ = Machine::new(u64::MAX, CALLS_MAX).call(&program, entry);
}
