# Open issues

- `PoolThread.work` in `library/std/src/tasks/pool.hype` and `Lookup.work` in `library/std/src/net/names/system.hype` write through their
  `self: &Self`, which `DESIGN.md` leaves to the allocator, `Mutex` and `Atomic` alone.

## 2026-12-24 · 89f439b0

Each example stands alone in `src/main.hype`. The package manifest is
`package.hype` containing `name = "probe.case"`. Run `bootstrap check` and
`hype check` from the package root. Both compilers gave the same results below.

### Diagnostic output grows quadratically on one line

Generate the source with the following command, varying 1024 as shown.
Measure with `bootstrap check 2>&1 | wc -c` and `hype check 2>&1 | wc -c`.

```sh
python3 -c 'print("fn main() { let a = [" + ", ".join(["missing"] * 1024) + "] }")' >src/main.hype
```

| Undeclared names | Source bytes | Diagnostic bytes per compiler |
| ---: | ---: | ---: |
| 64 | 599 | 61,783 |
| 256 | 2,327 | 910,858 |
| 1,024 | 9,239 | 14,260,618 |

Each occurrence prints the entire line and a separate underline padded to
its column. At 1,024 occurrences the same source line appears 1,024 times.

### A fieldless variant accepts parentheses only in its declaration

[Enums](DESIGN.md#enums) describes the same field syntax for declaration,
construction and matching. Both checkers accept this and `hype fmt` keeps `X()`.

```hype
enum A { X(), Y }
fn make() -> A { A.X }
fn read(a: A) -> u8 { match a { .X => 1, .Y => 2 } }
```

Changing only `A.X` to `A.X()` or only `.X` to `.X()` gives
“`A.X` has no fields, and is written with no `()`”.

### A trailing comma groups a scalar in three contexts

```hype
fn main() -> u8 {
    let (x,): (u8,) = (42,)
    x
}
```

Both `bootstrap interpret` and `hype run` exit with status 42.
`hype fmt` writes `let (x): (u8) = (42)`,
dropping all three commas. With two unnamed values, `(42_u8, 43_u8)`,
both checkers require field names. [Tuples](DESIGN.md#tuples) excludes
unnamed tuples and [Syntax](DESIGN.md#syntax) allows trailing commas in
lists. Whether a grouped scalar counts as a list is unspecified.

### Empty generic argument lists depend on the type's origin

```hype
struct A {}
fn f(x: A[]) {}
```

Both checkers accept this and `hype fmt` preserves `A[]`. Changing only
`A[]` to `u8[]` gives “this takes no generic arguments”. Neither type
declares a generic parameter. Both checkers also accept `fn f() {}` called
as `f[]()`. [Syntax](DESIGN.md#syntax) gives no rule distinguishing these
empty lists.
