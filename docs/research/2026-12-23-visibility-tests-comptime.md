# Visibility, tests, code of one system, and functions run as the program is compiled

Measured at `036c5ad`, by a search for each name, so an item counts as used outside where another package has any item of that
name: the counts of what stays inside are the least they can be.

## Visibility

- **Of the 1,920 `pub` items at the top of a module, in the library and the compiler in Hype, 867 are named by another
  package.** 559 are named in their own package across folders, 402 by the folder of their module alone, 17 by the modules
  under their own alone, and 75 by their own file alone. 90 modules of 383 hold nothing another package names.
- **The library is one of them**: 204 of its 616 `pub` items, fields and methods with them, are named in it alone, the
  functions that ask the system among them.
- **The compiler in Rust writes `pub(crate)` 1,375 times, `pub(super)` 377 times and a plain `pub` before an item about 440
  times**, under `unreachable_pub`, a lint that is off unless asked for
  ([rustc](https://doc.rust-lang.org/rustc/lints/listing/allowed-by-default.html#unreachable-pub)).
- **Rust thought the long words a mistake**: "writing `pub(super)` or `pub(crate)` on these internal items feels heavier. But
  the consequence is that, when reading code, visibility annotations tell you less than you might hope" ([RFC
  2126](https://rust-lang.github.io/rfcs/2126-path-clarity.html)). Its short word, `crate fn`, never became stable and was
  [removed](https://github.com/rust-lang/rust/pull/97254).
- **Swift's default is `internal`**, seen in the whole module, as in an app "you may not need to specify explicit access
  control levels at all"
  ([book](https://docs.swift.org/swift-book/documentation/the-swift-programming-language/accesscontrol/)). `package` came
  [later](https://github.com/swiftlang/swift-evolution/blob/main/proposals/0386-package-access-modifier.md), for a package of
  several modules. Kotlin's [`internal`](https://kotlinlang.org/docs/visibility-modifiers.html) is seen by its module.
- **Go had two forms and needed a third**: "Sometimes one wishes to have components that are not exported, for instance to
  avoid acquiring clients of interfaces to code that is part of a public repository" ([Go
  1.4](https://go.dev/doc/go1.4#internalpackages)), so a folder `internal` is a rule of the `go` command.

## Tests

- **273 tests in 104 files of the library and the compiler in Hype**, whose names have 38 characters in the middle and are
  sentences, as `an_integer_fits_its_width_exactly`. 58 items in those files stand after the first test and are no test.
- **A test with a text for its name**: Zig's "contain the keyword `test`, followed by an optional name written as a string
  literal or an identifier" ([reference](https://ziglang.org/documentation/master/#Test-Declarations)); Elixir's [`test "stores
  key-value pairs", context do`](https://hexdocs.pm/ex_unit/ExUnit.Case.html) takes what the test is given. D's
  [`unittest`](https://dlang.org/spec/unittest.html) has none.
- **What an `internals` feature is for in Rust**: a second Rust codebase has 290 gates of it and 316 blocks `mod internals`.
  They hold constructors and readers that tests alone call, the same for the tests and the benches of another crate, and keep
  the lint of dead code quiet. The compiler in Rust has 82 `#[cfg(test)]` and 60 blocks `mod tests`, and one other module in a
  file.

## Code of one system

- **What a `comptime match` does not choose is not checked**: `.Windows => { missing() }` passes `hype check` on Linux, and is
  the error it should be with `--target x86_64-windows`. A module of one system is checked everywhere.
- **`platform/system.hype` is the one file that tells the systems apart**, 581 lines, about 40 functions of one `comptime
  match` each.
- **C++ checks both**: "Outside a template, a discarded statement is fully checked" ([`if
  constexpr`](https://en.cppreference.com/w/cpp/language/if#Constexpr_if)).
- **Cargo's features are of the whole build**: it "will use the union of all features enabled on that dependency", so "features
  should be additive" ([Cargo](https://doc.rust-lang.org/cargo/reference/features.html#feature-unification)). In the second
  Rust codebase most features other than `internals` stand for a dependency that is optional.

- **Swift checks what is not always there without building for it.** "Swift reports an error at compile time if you try to use
  an API that isn't available", and inside an `if #available` the compiler "uses the information from the availability condition
  when it verifies that the APIs in that block of code are available"
  ([book](https://docs.swift.org/swift-book/documentation/the-swift-programming-language/controlflow/#Checking-API-Availability)).
- **Kotlin declares once and implements for each platform**: "Every expected declaration in the common source set has a matching
  actual declaration in every platform-specific source set" ([expect and
  actual](https://kotlinlang.org/docs/multiplatform/multiplatform-expect-actual.html)).
- **C's `#ifdef` was checked whole, over thousands of flags**, by [TypeChef](https://ckaestne.github.io/TypeChef/), which reads
  Linux "instead of analyzing each variant for each feature combination in isolation". Rust has [`cargo hack
  --feature-powerset`](https://github.com/taiki-e/cargo-hack), which builds each combination.
- **An option is a constant of the source in Chapel and Nim**: [`config
  param`](https://chapel-lang.org/docs/language/spec/variables.html) and [`booldefine`](https://nim-lang.org/docs/manual.html).
  In Zig the build hands the program [a module of them](https://ziglang.org/learn/build-system/#conditional-compilation).

## Functions run as the program is compiled

- **What stops one that its signature does not tell of** is a `syscall` or an `extern fn` in its `unsafe` code, a panic, and
  more than 100,000,000 steps. An effect is told at the call, and a `Heap` cannot be given.
- **C++ has both marks**: `constexpr` may run so, and each call of a `consteval` function "must (directly or indirectly)
  produce a compile time constant expression" ([cppreference](https://en.cppreference.com/w/cpp/language/consteval)). Zig marks
  no function, and a `comptime` parameter "must be known at compile-time".

## `no_std` in the compiler in Rust

- Eight of its crates are so. It costs 204 lines of `use alloc::…` and `extern crate`, in 119 of 233 files.
