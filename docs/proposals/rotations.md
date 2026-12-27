# A rotation is one instruction

`x << 5 | x >> 59` is four instructions, and every processor has one for it. A hash of words is 22% faster with that one, [by hand](../research/2026-12-26-optimizer-measured.md#what-was-counted-and-not-built), and `crypto` rotates in 133 places, `compress` and the compiler's own SHA-256 in some.

## Decided

- **The compiler sees it in what is written**, `x << a | x >> b` where `a + b` is the number's width and both are known, with `|`, `^` or `+` between, as [Go](https://github.com/golang/go/blob/go1.27.5/src/cmd/compile/internal/ssa/_gen/generic.rules) does. The walk of `ir` makes one instruction of it, `RotateLeft`, so each library gains with nothing rewritten.
- **For numbers of 32 and 64 bits**, which both processors rotate in a register. One of 8 or 16 stays shifts.

## Open

- **Is there a function for it in `core` too?** One of a count that is known only as the program runs is not seen, as `x >> 64 - k` panics for a `k` of 0 and so has a check between.
  - **None (my pick)**: no code of the repository rotates by a count it does not know.
  - `x.rotate_left(k)`, as [Rust](https://doc.rust-lang.org/std/primitive.u64.html#method.rotate_left) has it: any count is right, and it says what is meant. Cost: a second way to write what the compiler sees, in both compilers.

## The plan

1. **`RotateLeft`** in the form, its folding, the interpreter of the tests and both assemblers: `rorx` on x86-64, which leaves the source as it is, and `ror` on aarch64. It stays by the rule of [`ir`](../../compiler/hype/ir/AGENTS.md#doing-less), measured by the hash of `tests/kernels` and the benches of `crypto`.
