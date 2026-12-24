# Open issues

## 2026-12-24 · dcd1be2c

Laid out as above.

### A `-` before a number takes in the method call after it

[Numbers](DESIGN.md#numbers) says "A `-` written before a number is part of the literal". Both checkers accept this, and
`bootstrap interpret` and `hype run` print `-2.0` and `-8`, where the literals alone are `-2.5` and `-5`:

```hype
use std.out.Out
fn main() uses Out {
    Out.print(-2.5_f64.floor())
    Out.print(-5_i32.wrapping_add(3))
}
```

`-128_i8.wrapping_sub(1)` gives "this number does not fit `i8`".

### A program that runs out of stack ends with no text

`fn f(n: u64) -> u64 { if n == 0 { 0 } else { f(n + 1) + 1 } }`, called with 1, ends an executable by `SIGSEGV` and prints
nothing. [Errors](DESIGN.md#errors) names no end of a program but a return from `main` and a panic.

### A size past the address space panics with different texts

`v.reserve(18446744073709551000)` of a `Vec[u8]` panics with `memory allocation failed` at `hype.core/src/alloc.hype` under
`bootstrap interpret`, and with `integer overflow` at `hype.std/src/pool.hype:190:6` as an executable.

### The check of one long function takes memory by its square

One function of `n` times the lines below, in both checkers, peak memory and time. The machine is a 16-thread x86-64 desktop.

```hype
let a0 = 1_i64
out.write("${a0}")
```

| `n` | `bootstrap check` | `hype check` |
| ---: | ---: | ---: |
| 2,000 | 201 MB, 0.16 s | 249 MB, 0.29 s |
| 4,000 | 771 MB, 0.52 s | 908 MB, 1.12 s |
| 8,000 | 3,037 MB, 1.92 s | 3,211 MB, 3.94 s |

So do 8,000 loans, `{ let r = &mut x  if *r > 0 { u(r) } }`, 0.9 GB, 8,000 closures given as arguments, 1 GB, and 6,000 `for` loops,
0.8 GB. A `match` of a `&Str` with 4,000, 8,000 and 16,000 literals takes `bootstrap` 0.38, 1.31 and 5.95 s, and `hype`
0.22, 0.71 and 2.65 s. 32,000 plain `let` lines take 0.2 s and 50 MB.

### `Duration` has no text

[Attributes](DESIGN.md#attributes) prints one, ``Out.print("${name}: ${Clock.now() - start}")``. Both checkers give
"`Duration` does not implement `Show`".

### An impl that lacks an associated type ends the compiler where the impl is used

```hype
use core.iter.Iterator
struct Its { at: i64 }
impl Iterator for Its {
    fn next(self: &mut Self) -> Option[i64] { None }
}
fn main() { for item in Its(at: 0) { } }
```

`bootstrap check` panics at `crates/sema/src/mir/destroy.rs:119`, and `hype check` at `hype.sema/src/mir/destroy.hype:137:18`, with
"a type that may run a destructor holds values", and print no error of the program. So do an `impl IntoIterator` with no `IntoIter`
in a `for`, an `impl Add` with no `Output` at a `+`, and a program's own trait called through a bound. `hype lsp`
ends with status 101 as such a file is opened. With the `for` taken out, both say
"the impl lacks `Item`, which the trait declares with no default".

### A use after a move in a test whose branch leaves ends the compiler

```hype
struct Pack { weight: u32 }
fn moved(pack: Option[Pack]) {
    if pack.move() is Some(p) { return }
    pack.drop()
}
fn main() { }
```

`bootstrap check` panics at `crates/sema/src/mir/dataflow.rs:418`, and `hype check` at `hype.sema/src/mir/dataflow.hype:378:17`,
with "a use after a move has the move on a way to it". With `{ }` in place of `{ return }`, and with a `match` in place of the `if`,
both say "`pack` was moved, and holds no value here".

### A method of a text that was moved ends the compiler

```hype
fn show(a: &&Str) { }
fn main() {
    let name = "none"
    show(&name.move())
    name.len().drop()
}
```

`bootstrap check` panics at `crates/sema/src/mir/lower.rs:98`, and `hype check` at `hype.sema/src/mir/lower.hype:96:13`, with
"a place the body names is read where it is written".
So does `assert(two.move() == 2)` alone, with `two` an `i64`: the branch where it fails reads `two` again.

### An associated type that is not declared ends the compiler where the impl is used

```hype
trait Put[T] { fn put(self: &mut Self, x: T) }
trait Reaches {
    type Out: Put[i64]
    fn out(self: &mut Self) -> &mut Self.Out
}
struct Written { n: i64 }
impl Reaches for Written {
    type Out = Missing
    fn out(self: &mut Self) -> &mut Missing { loop { } }
}
fn keep[R: Reaches](r: &mut R) { r.out().put(1) }
fn main() {
    mut written = Written(n: 1)
    keep(&mut written)
}
```

`bootstrap check` panics at `crates/sema/src/program/mod.rs:1240`, and `hype check` at `hype.sema/src/program.hype:1466:20`, with
"only a reference and a pointer are read through". Neither says that `Missing` is not declared.

### An error that names a function with a `from` of an effect ends the compiler

```hype
effect Fs { fn size(self: &Self) -> i64 }
fn lent(at: i64) -> &dyn Fs from Fs uses Fs { Fs }
fn given() uses Fs { let x: i64 = lent }
fn main() { }
```

`bootstrap check` panics at `crates/sema/src/program/names.rs:634:65`, and `hype check` at
`hype.sema/src/program/names.hype:513:66`, with "index out of bounds". So does `let f = lent`, where `let f = |n: i64| lent(n)` is
accepted.

### A `Never` value that is matched, taken apart or converted ends the compiler

```hype
fn f(n: Never) { let (a, b) = n }
fn main() { }
```

`bootstrap check` panics at `crates/sema/src/program/mod.rs:874` with "a part of the program is wrong, and no error says so", and
`hype check` at `hype.sema/src/program.hype:908:9` with "assertion failed". So do `u32.from(n)`, `match n { 1 => 1, _ => 2 }` and
`if n is Some(x) { }`, and calls that return `Never`: `let (a:, b:) = panic("later")` and `u32.from(not_implemented())`.

A `let P(n:) = p` of one, where `P` is a struct, panics at `crates/sema/src/program/adt.rs:98` and
`hype.sema/src/program/adt.hype:95:9`, with "a type that a body holds has its fields' types".

### A `comptime` binding whose value leaves by `return` is a value of type `Never`

```hype
comptime GONE = { return }
fn number() -> &i64 { GONE }
fn main() {
    if *number() == 7 { return }
}
```

Both checkers accept it, with no `unsafe` in it, and `GONE` stands for a value of any type. The executable of either compiler ends by
SIGSEGV; as an `i32` it is 0; `bootstrap interpret` says "a byte that was never written is read". As a `&Str` or a `Vec`, `build` ends the
compiler: `bootstrap` at `crates/codegen/src/emitter.rs:331` and `:371`, `hype` at `hype.core/src/vec.hype:240:10` with "index out of
bounds". `comptime M = -GONE` ends `check`, at `crates/sema/src/machine/mod.rs:1094` and `hype.sema/src/machine.hype:874:51`. With the type
written, `comptime GONE: i32 = { return }`, both say "expected `i32`, found `()`". `loop { return }` and an `if` whose branches both
return are taken the same way. A field, `comptime PAIR = (a: { return }, b: 1_i32)`, is accepted by `bootstrap check` and ends
`hype check` at `hype.sema/src/borrowck/regions.hype:323:9`.

### Two sections differ on a private field read by reflection

[Reflection](DESIGN.md#reflection) says that `x.get(f)` of another module's private field is the error that `x.hp` is.
[Attributes](DESIGN.md#attributes) says that a function of another module "reads a private field and no more".

### An index with no end takes no trailing comma

`&xs[1..,]` gives "expected an expression, found `,`", where `&xs[1..3,]`, `&xs[..3,]` and `xs[1,]` are accepted.
[Syntax](DESIGN.md#syntax) lets a list between brackets end with a comma, whatever it lists.

### A finite number too large for an `f32` becomes infinity

`f32.checked_from(1e100_f64)` is `Some(inf)` and `f32.from(1e100_f64)` is `inf`, where `f32.parse("1e100")` is `Err(.OutOfRange)`.
[Numbers](DESIGN.md#numbers) says both that `from` panics if the value does not fit and that a number to a float rounds to the nearest.

### The tour and the echo server end with the wrong status

`examples/tour` ends with status 101, by an overflow made on purpose. `examples/echo` given `x`, `-1` or `65536` as its port prints
the error on the standard output and ends with status 0.
