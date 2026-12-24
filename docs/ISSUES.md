# Open issues

## 2026-12-24 · dcd1be2c

Laid out as above.

### A program that runs out of stack ends with no text

`fn f(n: u64) -> u64 { if n == 0 { 0 } else { f(n + 1) + 1 } }`, called with 1, ends an executable by `SIGSEGV` and prints
nothing. [Errors](DESIGN.md#errors) names no end of a program but a return from `main` and a panic.

### A size past the address space panics with different texts

`v.reserve(18446744073709551000)` of a `Vec[u8]` panics with `memory allocation failed` at `hype.core/src/alloc.hype` under
`bootstrap interpret`, and with `integer overflow` at `hype.std/src/pool.hype:190:6` as an executable.

### The check of a long `match` and of many closures takes time by its square

A `match` of a `&Str` with 8,000 and 16,000 literals takes `bootstrap` 1.3 and 6 s, and one function that gives 8,000 closures as arguments
takes `hype` 2.1 s, where 4,000 take 0.7 s. Each closure's lowering goes over every binding of the function around it. The machine is a
16-thread x86-64 desktop.

### What an `async` body holds takes memory by its square

`mir/held.hype` has a bit for each local of the body at each block.

### `Duration` has no text

[Attributes](DESIGN.md#attributes) prints one, ``Out.print("${name}: ${Clock.now() - start}")``. Both checkers give
"`Duration` does not implement `Show`".

### Two sections differ on a private field read by reflection

[Reflection](DESIGN.md#reflection) says that `x.get(f)` of another module's private field is the error that `x.hp` is.
[Attributes](DESIGN.md#attributes) says that a function of another module "reads a private field and no more".

### An index with no end takes no trailing comma

`&xs[1..,]` gives "expected an expression, found `,`", where `&xs[1..3,]`, `&xs[..3,]` and `xs[1,]` are accepted.
[Syntax](DESIGN.md#syntax) lets a list between brackets end with a comma, whatever it lists.

### The tour and the echo server end with the wrong status

`examples/tour` ends with status 101, by an overflow made on purpose. `examples/echo` given `x`, `-1` or `65536` as its port prints
the error on the standard output and ends with status 0.
