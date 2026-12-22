# Values and enums by reflection, and what else was left open

Decided on 2026-12-22. `DESIGN.md` states the rules, those the review
added as their batch lands; here are the reasons, the shapes in the code, and
what is to build.

## Decisions

- **`comptime for` and `comptime if` stand wherever a list between commas holds named things**: a generic
  struct's fields, the fields of a struct's or a variant's value, the arms of a `match`. As Dart's
  [`if` and `for` in a literal](https://dart.dev/language/collections) are elements of it. A value is so
  never half built. Refused: Zig's [`undefined`](https://ziglang.org/documentation/master/#undefined) set
  field by field, where a missed one is not found; a value declared and then set, which needs rules for
  the drop and the move of a part of it; a `Default` for each field, which a `Vec` has not, as it takes an
  allocator. Not in a call's arguments or an array, whose items have no names, nor in a tuple's value,
  which would make a new type outside a generic struct. After its `}` no comma is needed, as in a
  struct's body, and a field's name is an expression only inside such a block, as there.
- **A default's body sees the fields of `Self` as the module of the impl that takes it does**: a derive
  beside its type may build it. It holds for the fields of `Self` alone, by `get`, by name, in a value
  and in a pattern; what the body names besides is resolved in the trait's module. Refused: a read alone,
  with which a `Clone` or a decoder derives only for a struct whose fields are all `pub`.
- **An enum is reached by arms made for each variant**, `v(a) =>`, as Zig's
  [`inline else`](https://ziglang.org/documentation/0.14.1/#Inline-Switch-Prongs), whose cases are checked
  to be all there. Refused: `Eq` and `Show` of an enum written by the compiler, an exception to a derive
  being an ordinary trait.
- **`v(a)` is the pattern that names every field of the variant, and `a.get(f)` the name of `f`'s**, so it
  copies, moves and lends as the pattern written out does; `a.get(f)` is the field itself, through the
  reference where the pattern binds one. `a` alone is no value: it is read by `get` and
  `field`. For a variant with no fields it binds none. Refused: `a` as a tuple of the fields, which would
  copy or move them all where one is read, and is no value at all where the enum is behind a reference.
- **A pattern matched against a reference binds references**: against a `&T` each name is a `&` to its part,
  against a `&mut T` a `&mut`, in a `match`, a `let`, an `if let` and a pattern inside one; past a `&` on the
  way every name is a `&`. A literal is compared with what the reference refers to. `match *m` copies and
  `match m.move()` takes, as now, so what is matched says what is bound. As Rust's
  [binding modes](https://rust-lang.github.io/rfcs/2005-match-ergonomics.html); `mut` on a name there is an
  error, as in its [2024 edition](https://doc.rust-lang.org/edition-guide/rust-2024/match-ergonomics.html).
  Refused: parts copied where they can be and lent where not, by which a `Copy` added to a type changes what a
  name elsewhere is; a `&` before a name, new syntax on most arms.
- **`T.is_enum` joins what is read of a type**, a `bool` as `T.is_copy` is: one default holds both forms,
  `comptime if Self.is_enum { match … } else { … }`, and asks `Self.fields` of no enum. Refused: a `variants`
  that tells an enum by how many it has, which an enum of none and a number share.
- **An arm no value reaches is no error after the arms of a loop**: `_ => false` after `v(b) =>` has nothing
  left in an enum of one variant, and is needed in every other. It stays one in a `match` written out.
  Refused: an error for the instance, by which `Eq` derives for no enum of one variant.
- **An enum's derived `Show` writes the variant's name and its fields**, `Circle(r: 2.0)`, and `Empty` alone
  where it has none, as Rust's derived `Debug`
  [writes the name of the variant](https://doc.rust-lang.org/std/fmt/trait.Debug.html). Refused:
  `Shape.Circle(r: 2.0)`, the form it is written in, longer in each place it is nested. `Option` and `Result`
  derive `Eq` and no `Show`, whose text would be `Some(value: 3)`, a form no program writes.
- **A program's markers stand on variants and on their fields too**, as C++'s
  [annotations](https://open-std.org/JTC1/SC22/WG21/docs/papers/2025/p3394r4.html) do on an enumerator and
  serde's [attributes](https://serde.rs/variant-attrs.html) on a variant.
- **A closure's result of a type parameter holds nothing of the closure's own arguments**, as Rust has it:
  "the lifetime of the input reference … needs to be incorporated into `B`", which stands outside the
  closure's type ([rust#34162](https://github.com/rust-lang/rust/issues/34162)). The `fn` type says which
  regions of its result are its arguments', so `fn(&i64) -> &i64` and an `fn(&A) -> B` of `B = &i64` are two
  types, as Rust's [`for<'a>`](https://doc.rust-lang.org/nomicon/hrtb.html) parts them. The second is taken
  where the first is, never the other way. Refused: a check of a closure where it is written alone, which
  misses a function's name and an `f` passed on, both accepted today:
  `fn forward(f: &fn(&i64) -> &i64) -> i64 { *apply(5_i64, f) }`.
  Cost: a sort by a key borrowed from the item is refused. Refused: such a result taken as lent by
  the argument, where a function that lends a closure a value of its own could give back no result.
- **Debug info describes locals and types in plain DWARF.** Refused: scripts for each debugger, which follow
  every change of the library.
- **Packages come from git alone, for good.** The hash refuses other content, and a pin replaces a package
  that is lost. Cost: a repository deleted breaks a build where no cache holds it, and two packages may
  claim one name. Refused: a service that gives out names and keeps copies, as SwiftPM's
  [registry](https://github.com/swiftlang/swift-evolution/blob/main/proposals/0292-package-registry-service.md);
  a mirror with a log of hashes, as [Go's](https://proxy.golang.org/).
- **The language server is `hype lsp`**, as [Gleam's](https://gleam.run/documentation/language-server-reference/)
  and [Deno's](https://docs.deno.com/runtime/reference/lsp_integration/) are in their one executable.
- **`@inline`, `@cold` and `@deprecated` join the markers the compiler knows.** The first two stand on a
  function with a body and are checked for that alone: nothing keeps them until an optimizer reads them.
- **`@deprecated("use `push`")` stands on whatever has a name of its own**: a function, a type, a trait, an
  effect, a `comptime` binding, a field, a variant. Its text is a literal with no substitution, not empty, so
  a reader is told what to use. It is the one marker that takes a text.
- **Each use of a deprecated item in the package being built prints
  ``warning: `append` is deprecated: use `push` ``** in an error's form, and the command goes on and ends as
  it would. It is the only warning there is. A use in a dependency is not told, as Cargo caps the lints of what
  [is not its own](https://rust-lang.github.io/rfcs/1193-cap-lints.html); nor is one in the body of an item
  deprecated itself, nor the path of a `use`, which each use after it repeats. Refused: an error, by which a
  version that marks an item breaks its callers, where a version only adds.

## Shapes

```rust
// program/ty.rs: what a `fn` type takes and returns.
pub struct FnTy { params: TysId, ret: TyId, lent: Id<[bool]> }
// `lent`: by region of `ret`, whether the type's own declaration writes it, so that it is its
// arguments'. `subst_fn` gives `false` to each region an argument put in for a parameter brings,
// and so does the type an inferred result is solved to;
// `DeclaredRegion::Written` tells them apart. `Program::result_borrows` reads it.

// program/reflected.rs
enum FieldsIn { Type(TyId), Variant { of: TyId, nth: u32 } }
// `Reflected::Fields(FieldsIn)`, `Reflected::Field { of: FieldsIn, nth: u32 }`.

// resolve: what a name of a body stands for gains `Local::Payload { of: FieldsIn, first: BindingId }`,
// the bindings of `v(a)`'s fields in their order.

// program/specialize.rs: the instance a body is of, and whose fields of `Self` it sees.
struct Specialized { instance: InstanceId, sees_as: ModuleId }

// hype_syntax: `Body` gains `Fields` and `Arms`; a field's name in the first is an expression, as
// `Node::FieldDecl`'s is.

// hype_source: `Diagnostic` gains `severity: Severity`, `Error` or `Warning`.
// hype_sema: `Program::warnings: Vec<Deprecated>`, apart from `errors`, so `is_sound` does not change.
struct Deprecated { item: Named, text: Symbol, at: Location }
```

`Session::report` prints both and counts the errors alone. A case of `tests/check/` keeps what is printed in
`.err`, and beside it its `.hir` where it has no error.

## Plan

Each batch ends green, its grammars, its `DESIGN.md` lines and their Zed pin with it.

- [ ] **1. The `fn` type says what its result holds.** `FnTy::lent`; a closure, a function's name and an `f`
  passed on are held to it by an error of its own, as the two types print
  alike: the result may hold no argument of the closure. The entry of `ISSUES.md` goes. Tests: an error for each of the three, and for a
  `B` inside a struct, `K[B]`; `&fn(&A) -> &B` and a `B` borrowed from a capture run.
- [ ] **2. `comptime for` and `comptime if` in a struct's value**, unrolled before each field is held to be set
  once. Errors: a field missing or twice in an instance, a block in a call's arguments, an array or a tuple.
  Tests: `DESIGN.md`'s `Columns` and `Networked`, run.
- [ ] **3. A default sees the fields of `Self` as its impl does.** Tests: a `Clone` of another module derived
  for a struct with private fields, run; an impl in the trait's module, and a function that is no default,
  refused.
- [ ] **4. A pattern matched against a reference binds references**, `DESIGN.md`'s bullet on what a pattern reads
  with it. Tests, run: a `String` in an enum read by `&` and changed by `&mut`, a tuple in a `let`, an `if let`
  of a `&Option[String]`, a pattern in a pattern through a second reference; refused: `mut` on such a name.
- [ ] **5. Arms for each variant**: `v(a)`, `v.fields`, `v(...)` as a value, `T.is_enum`, the arm after a loop.
  Tests: a `Clone` of an enum with a `String`, run; an enum of one variant; a loop that leaves a variant out.
- [ ] **6. `Eq` and `Show` of an enum**, in `std`'s defaults, both over `match self`. `Arch`, `Os` and `Ordering` derive
  `Eq`, and `Option` and `Result` too.
- [ ] **7. Markers on variants and their fields**, read by `v.has`, `v.attr`, `f.has` and `f.attr`. Tests: each
  read, run; two of one type on a variant refused.
- [ ] **8. `@inline` and `@cold`** held to where they stand. Tests: each refused on a type, on a function with no
  body, and written twice.
- [ ] **9. `Severity`, and `@deprecated`**, which the parser takes before a `comptime` binding too. Tests: the
  text and status of a program that uses one; none for a dependency's use, one in a deprecated body and a `use`;
  a marker with no text, an empty one and one with a substitution, each an error.

Debug info and `hype lsp` are each a proposal of its own.
