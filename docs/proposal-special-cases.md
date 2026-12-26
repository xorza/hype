# What the compiler knows by name

Each function, type and rule that the compiler of 2026-12-27 treats in its own way, held to
[`DESIGN.md`](DESIGN.md#implementation), "The compiler treats no name in its own way where a rule for all would do". Read off
`compiler/hype/sema`, and tried with `hype check` on packages outside the library where it says so. The bootstrap was not read, and has to
follow each change. Items 6, 10 and 11 to 13 are decided; each other names a pick.

## To mend

1. **The functions of numbers that no library declares.** `x.sqrt()`, `floor`, `ceil`, `trunc`, `mul_add`, `count_ones`, `leading_zeros`,
   `trailing_zeros`, `wrapping_add`, `wrapping_sub` and `wrapping_mul` are a list of names in `check/number.hype`, while `abs`, `round`
   and `pow` beside them are Hype in `core`. *Pick:* `@intrinsic` methods in those same blocks of `core`, with a signature and a doc comment,
   as the pointers' `add` and `read` are. Cost: an `@intrinsic` of a block for every integer is new.
2. **`T.from`, `T.wrapping_from`, `T.checked_from`** are known by name too, as is that a number has `Show`, `Parse` and `Hash` with no impl. What
   is missing is a way to say "any number" in a signature. *Pick:* traits `Number`, `Integer` and `Float` of `core` that number types alone have; the
   conversions are then declared by them, and `Show`, `Parse` and `Hash` are impls written in Hype. A package writes
   `fn mean<T: Float>(xs: &[T]) -> T` by the same traits. Cost: a piece of design of its own, after item 1.
3. **An iterator is an `IntoIterator` by itself**, by the solver, as `impl<I: Iterator> IntoIterator for I` would overlap the impl of `Vec`: two impls
   overlap here where their types fit, whatever the bounds ask. A package that wants the same for a trait of its own gets that error. *Pick:*
   bounds count where they are known not to hold, as in [Rust](https://rust-lang.github.io/chalk/book/clauses/coherence.html), and the impl is
   written in `core`. Cost: a type of another package that gains a trait later can then make two impls overlap, so which absence may be
   counted on has to be researched first.
4. **A `Result` that nothing reads is a warning, and no other type's value is.** *Pick:* a marker on a type, which `Result` has and an enum of a
   package may have, as Rust's [`#[must_use]`](https://doc.rust-lang.org/reference/attributes/diagnostics.html#the-must_use-attribute) is.
   A warning for each unread name of any type is refused in `DESIGN.md` already.
5. **`panic` and `assert` alone say the line of their caller**, and `test_assert` is to. A package's own `expect_ok` that panics names its own line. *Pick:* a marker for any
   function, as Rust's [`#[track_caller]`](https://doc.rust-lang.org/reference/attributes/codegen.html#the-track_caller-attribute), already in
   [`todo.md`](todo.md).
6. **`p.field("hp")`, `x.get(f)`, `f.has(X)`, `f.attr(X)`** take what is known at compile time in `( )`. Settled: `< >`, by the
   [brackets](proposal-brackets-and-effects.md). That they read a type stays the language's.
7. **`drop` is refused by a check of its own** as the name of a method, where `move` and `await` are keywords, so a field and a function may be called
   `drop`. *Pick:* a keyword as the other two.
8. **Any package may add a method to `bool`, `Str`, `[T]` or a number** by a block marked `@lang`, seen in every package with no `use`. Two that
   add one name do not build together. `DESIGN.md` refuses it, so it is a bug, in the [log](ISSUES.md). *Pick:* such a block is of `core` alone,
   the package that declares the types, which is the rule for every type.
9. **`DESIGN.md` says that the library alone takes an `&async fn`.** Any package may. *Pick:* the sentence is mended.
10. **A slice is written to where a `Vec`, a `Map` or a type of a package is not**: `items[a].x -= items[b].x`. Settled: `index_mut` is called last, by the [slot map](proposal-slot-map.md), whose first step it is.

## Decided by the user

11. **`Box` alone is reached through with nothing written**, `b.name`, and goes where one of its `dyn`, `fn` or slice is expected, until a second such type
    is wanted. It is the clearest breach of the rule. Refused: a trait, as Rust's
    [`Deref`](https://doc.rust-lang.org/std/ops/trait.Deref.html), whose calls no line shows. For that day: a marker on a struct that says which
    field it is reached through, by which no code runs; it has to cover raw pointers, and who may change what is behind them.
12. **`Shared`, what may change behind a `&`, is exported as `UnsafeCell`**, with `unsafe` where it is written, as Rust's
    [`UnsafeCell`](https://doc.rust-lang.org/std/cell/struct.UnsafeCell.html), so a package can write its own lock or queue. Refused: the name `Shared`, which reads as a value of several
    owners, where this has one; it stays in `core` until a package needs
    it, as `DESIGN.md` has it until this is built. Cost: `core` exports a name that few packages need.
13. **`assert` and [`test_assert`](proposal-gpu-fn.md) look into the comparison written in them, and no other function does**, as `DESIGN.md` says why. Refused: a parameter that takes an
    expression apart, for any function, a small macro system for one use. Swift's
    [`#expect`](https://developer.apple.com/documentation/testing/expectations) is a macro.

## To stay, and why

- **`Option` and `Result`**, by `?`, `else`, `catch`, `fail`, a returned value that is wrapped, and `Some` or `Ok` with no dot and no `use`. An error is
  handled in one way everywhere. Rust's trait for `?` on other types is [still unstable](https://doc.rust-lang.org/std/ops/trait.Try.html). What turns
  one error into another, `From`, is open to all.
- **The traits behind syntax**: `Add` and the other operators, `Eq`, `Ord`, `Index`, `Iterator`, `Destroy`, `Show`, and `Range` for `a..b`. Any type may
  have them. The numbers have the operators' from the language, as the operation is an instruction.
- **`Copy`, `Send` and `Sync`** are derived from what a type holds, which no body can say, and the last two alone follow a `+`. Any type may
  state them. Rust keeps [such traits](https://doc.rust-lang.org/unstable-book/language-features/auto-traits.html) to its library as well.
- **`Fmt`**, a text with `${ }`: it refers to the values of its literal, so no field holds one. Any function may take it.
- **`.drop()`, `.move()` and `.await()`** are forms of the language that look like methods.
- **`T.name`, `T.fields`, `T.variants` and the like** read a type, in any package.
- **`Heap`, the bench's timer and a test's cases**, which `main`, `test` and `bench` are given, and `comptime fn` a `Heap`. A program has to be
  handed something to start with. An effect it starts with is open to all, by `@default`.
- **What runs a program**, the `@lang` functions of `std` that start it, give memory and start threads. Another package can declare them in place of `std`.
- **`@intrinsic` functions with no body**: any package may declare one, and it was tried. Those with a body, the vector ones and `mul_wide`, are of `core`
  alone, as nothing elsewhere holds the body to what the instruction does. Their use is open through `Simd` and `x.mul_wide(y)`.
- **What open proposals add.** `test_assert`, whose condition is not evaluated in a program that ships: a function that takes a closure could do that, and could not show both sides. `embed_text` and `embed_bytes`, two `@intrinsic` functions of [embedded files](proposal-embed.md). The types, the five markers of a stage and the vector's parts of
  [`gpu fn`](proposal-gpu-fn.md), each a thing that a GPU alone has. `SlotMap` and `SideTable` add nothing.
- **`target_os` and `target_arch`** are known by name in a condition, `@when`, which is answered before any function is run.

## Order

By the [roadmap](roadmap.md): items 8 and 10, then 6 and 7 with the brackets, as 7 breaks a program that calls a field `drop`. The rest is after the release and breaks nothing: items 1, 9 and 12 are small, 4 and 5 are markers, and 2 and 3 each take a proposal.
