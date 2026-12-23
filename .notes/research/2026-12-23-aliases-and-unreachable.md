# Names for types, `unreachable()` and `not_implemented()`

2026-12-23, at `8392749`. Counts are of `compiler/hype/`.

## A name for a type

- `Id[…]` is written 2095 times: `Id[TyKind]` 514, `Id[Def]` 324, `Id[Expr]` 273. The compiler in Rust has 20 names of the
  form `pub type DefId = Id<Def>`.
- `DESIGN.md` has `comptime F = f.type` name a type in a body. A type written out is refused there and in a module today:
  `comptime F = Function` by "expected a value", `comptime F = Id[Function]` by "the compiler does not check this yet".
- Every form of a type is parsed after `comptime NAME =` already: `&T`, `*mut T`, `[u8]`, `fn(i32) -> T`, `&mut dyn Trait`, a
  tuple's, `Array[u8, 4]`.
- In a body, with `comptime F = f.type`: `F(x: 1)` is "expected a value", `F.new()` "has no method `new`", and `F.B`, a variant,
  is not found. A name there is known by its traits and by reflection.
- `type Output = Tile` stands in an impl of a trait alone.
- **The same type, another name**, in [Rust](https://doc.rust-lang.org/reference/items/type-aliases.html),
  [Kotlin](https://kotlinlang.org/docs/type-aliases.html), [Go](https://go.dev/ref/spec#Type_declarations) with `=`, and
  [Zig](https://ziglang.org/documentation/master/), which writes it as any constant, `const Name = Type;`.
- Rust, Kotlin and Go, since 1.24, let a name take parameters of its own.
- Rust makes no value of a tuple struct by such a name, `Name(5)`, and one of a `use … as Name` it does.

## `unreachable()` and `not_implemented()`

- `panic(` is called 528 times, 385 of them as an arm or a line that no run is to reach, nearly all with a text that says why.
- A function of the library that calls `panic` is reported at its own line and not at its caller's, so each of the two has to be
  an intrinsic, as `panic` and `assert` are.
- Rust has [`unreachable!`](https://doc.rust-lang.org/std/macro.unreachable.html), which is `panic!` with a fixed text, and two
  for code not written: [`todo!`](https://doc.rust-lang.org/std/macro.todo.html), "not yet implemented", which says it will be,
  and `unimplemented!`, "not implemented", which does not. Each takes a text too.
- Kotlin has one, [`TODO()`](https://kotlinlang.org/api/core/kotlin-stdlib/kotlin/-t-o-d-o.html), with a reason or without.
- Zig's `unreachable` is a panic in a checked build, and in a fast one the optimizer takes it as never reached.

## The names in the compiler in Hype

With 31 names, those of the compiler in Rust, for the `Id[…]` of 120 files, on a high-end laptop CPU, the least of three
builds of the compiler in Hype:

| Built by | Before | After |
| --- | --- | --- |
| The compiler in Rust | 1.43 s | 1.42 s |
| Itself | 11.08 s | 10.89 s |
