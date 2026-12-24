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
