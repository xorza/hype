# The language, audited (2026-12-22)

`DESIGN.md` read whole, its forms counted in the code there is, doubtful rules tried in the compiler in Rust, and
[Blood](https://github.com/anomalyco/blood) compared by its documents and six of its source files; it was not run.

## The forms, counted

The 289 files of `library/std/src`, `compiler/hype` and `examples` at `7c036de`: 76,820 lines, 63,585 without blank lines
and comments. By regular expressions, so near and not exact. Most of it is a port from Rust, which shows in the counts.

| Form | Count |
| --- | --- |
| `x: x`, a field set from a name like its own | 2,797 |
| `name: _` in a pattern | 2,220 |
| variant patterns with no pattern inside | 2,685 |
| of them, with a `_` field | 1,128 |
| of them, with every field `_` | 692 |
| variants with fields | 701 |
| of them, with one | 375 |
| of those, the field is `at` or `value` | 194 |
| `match` whose arms are `=> true` and `_ => false` | 102 |
| `match` that ends in `_ => { }` | 146 |
| `match (a: …, b: …)`, a tuple made to be matched | 81 |
| `Type.Variant` | 11,385 |
| `==` or `!=` with a variant | 533 |
| `if let` | 281 |
| `.is_some()`, `.is_none()`, `.is_ok()`, `.is_err()` | 238 |
| `catch` in the library and the compiler | 0 |
| `.unwrap_or(`, in `tests/` too | 64 |
| `return Err(` | 33 |
| `uses impl` | 61 |
| `uses dyn` in the library and the compiler | 0 |
| `..x.len()]` | 75 |
| `assert(` | 296 |
| of them, of one comparison | 97 |
| `assert_eq` and its five kin | 500 |
| `.move()` | 523 |
| number suffixes | 512 |
| free functions that return a `&` | 49 |
| of them, with two `&` parameters or more | 6 |

`.move()` and the suffixes look heavy and are not: fewer than one in a hundred lines each.

## Tried in the compiler

- `Rect(h, w)` in a pattern binds by name, whatever the order. A name that is no field is an error.
- `return Err(e)` and `fail e` both pass.
- `save() else 0` drops the error of a `Result` with no word.
- `0..256_u8` is an error, and `0..=3_u8` is parsed and then refused as not checked yet. `&s[1..]` does not parse.
- `"${f("a")}"` is an error.
- `if let S.One(v) = s` is an error, as `if let` takes an `Option` or a `Result`.
- `self.get(f)` of a reflected field works in a type with a method `get` of its own.

## Others

- **Building and matching by one form**: Gleam's [label shorthand](https://gleam.run/news/supercharged-labels/),
  `Person(name:, age:)`, stands in both. Rust has [`User { x, y }`](https://github.com/rust-lang/rfcs/blob/master/text/1682-field-init-shorthand.md).
- **`is`**: Blood's `x is .Some(v) && v > 0`; an [open RFC](https://github.com/rust-lang/rfcs/pull/3573) for Rust, not accepted.
- **Several values matched at once**: Gleam's [multiple subjects](https://tour.gleam.run/flow-control/multiple-subjects/).
- **Guards**: Rust, [Kotlin](https://kotlinlang.org/docs/control-flow.html#guard-conditions-in-when-expressions), Gleam and
  Blood. In Rust and Kotlin an arm with a guard does not count toward covering.
- **Enums that grow**: Rust's [`#[non_exhaustive]`](https://doc.rust-lang.org/reference/attributes/type_system.html#the-non_exhaustive-attribute),
  and Swift's [`@nonexhaustive`](https://github.com/swiftlang/swift-evolution/blob/main/proposals/0487-extensible-enums.md),
  in 6.2.3, for packages built from source.
- **A default for an absence and for an error**: two words in [Zig](https://ziglang.org/documentation/master/), `orelse` and `catch`.
- **Text inside a substitution**: Python [took the limit away](https://peps.python.org/pep-0701/) in 3.12.

## Blood

Better there: a variant named by `.Some` where its type is known; `-> &T from { a, b }`, which names what a result borrows
with no lifetime; native code granted to a dependency by its user; property tests that shrink what fails; one `assert`
that prints both sides.

Better here: checked conversions, where its `to_u8()` drops bits; one word for effects, where it has `needs`, `provide`,
`layer` and `bundle`; `use`, where it has a prelude and full paths; one form for a closure and one for generics.
