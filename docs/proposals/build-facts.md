# `test` and `bench` are `comptime` bindings like any other

What a program can ask about its own build is four facts: `target.os`, `target.arch`, `test` and `bench`. The first two are bindings of `core`, which a file takes by a `use`. The other two are words that only a condition knows. They become bindings of `core` as well, in a module `build`, and a file takes them by `use core.build.test`.

## Why

`test` looks like a value and is none:

- **No binding can hold it.** `comptime SHIPPED = !test` says that `test` is not declared. A function around a `comptime if` gets past that, but the condition is lost on the way: under `comptime if SHIPPED` an item that is `@when(!test)` is still an error. The heap of `std` takes that way:

```
// library/std/src/heap/pools.hype today
pub comptime IS_COUNTED = is_counted()

fn is_counted() -> bool {
    comptime if bench || test || options.counts_heap { true } else { false }
}
```

- **It overrules the program's own name without a word.** In a file with `comptime test = false`, the branch of `comptime if test` is compiled under `hype test`.
- **It is a special case in both compilers**, which [`DESIGN.md`](../DESIGN.md#implementation) has as the last resort. The name is matched where a condition is read, where its value is computed, and where a package is asked for `std`.

## What it looks like

```
use core.build.{bench, test}
use options

pub comptime IS_COUNTED = bench || test || options.counts_heap

comptime ROUNDS = if test { 10_usize } else { 100_000 }

@when(test)
fn sample(heap: Heap) -> Map { ... }

fn enter(map: &Map) {
    if test { map.check() }                       // in plain code too, as `target.os` is
}
```

```
//! What the tests of the map share.
@when(test) module

use core.build.test
```

A file that asks with no `use` is told what it is told of any such name: `` `test` is not declared``, and `` `use core.build.test` brings it``.

## Decided

- **A file takes `test` and `bench` by a `use`**, as it takes `target`, the user's choice. So no rule of the language changes, and a forgotten `let test` stays an undeclared name.
  - Refused: names that every file sees with no `use`. [A name in a pattern](../DESIGN.md#enums) cannot be that of a constant seen there, so `.Compare(test) =>` and `for test in tests` would be errors in every program, as in 64 lines of this repository, or that rule would have to be narrowed.
  - Cost: a line in each of some 330 files. Eight of them also bind `test` in patterns, 24 lines that need another name.
- **No type `Comptime` holds the facts and the heap**, `Comptime.is_test`, `Comptime.os`, `Comptime.heap()`, though it would show everything in one place.
  - The name says when, and the facts are of use as the program runs too: `core.path` asks `if target.os != .Windows || …` in plain code.
  - It puts two rules under one name, as the heap is there only in what the compiler computes. And the heap is no fact of the build: who needs a `Heap` looks at `Heap`, so `Heap.at_comptime()` stays.
  - A condition does not follow a binding of an `impl`. Under `comptime if Comptime.os == .Linux` an item that is `@when(target.os == .Linux)` is still an error.
  - Others have constants of a module, with no allocator among them: [Zig's `builtin`](https://ziglang.org/documentation/master/#Conditional-Compilation) has `is_test` and a `target`, [C3's `env`](https://github.com/c3lang/c3c/blob/master/lib/std/core/env.c3) has `OS_TYPE`, `TESTING` and `BENCHMARKING`.
- **`target` stays a module of its own.** It says which machine the program is for, and `build` which command builds it. With `--target`, a `build.os` would read as the system of the machine that builds.
- **They are two `bool`s and no enum**, though one holds at most. Nothing asks for the three cases at once, and `@when(test)` beside `@when(kind == .Tests)` would be two ways to ask one thing. That the two exclude each other is known to the conditions already.
- **Nothing tells whether code is being run by the compiler**, as Zig's [`@inComptime`](https://ziglang.org/documentation/master/#inComptime) does. A function could then give one result to a `comptime` value and another to the program.
- **There is no fact for what does not vary.** Every build is optimized, every target is 64-bit and little-endian, and which C library a program is for is [not told](../DESIGN.md#unsafe-code) on purpose. A fact is added beside these once builds differ by it.

## Shape

```
// library/core/src/build.hype
//! What is being built, known as it is compiled.

use intrinsics.{builds_benches, builds_tests}

/// Whether the tests are built, as `hype test` does, in every package of the program.
export comptime test: bool = builds_tests()

/// Whether the benches are built, as `hype bench` does.
export comptime bench: bool = builds_benches()

// library/core/src/intrinsics.hype
@intrinsic
pub fn builds_tests() -> bool

@intrinsic
pub fn builds_benches() -> bool
```

```
@when(test) ─→ the binding `test` of `build` ─→ builds_tests() ─→ Fact.Built(.Test)
target.os   ─→ the binding `os` of `target`  ─→ target_os()    ─→ Fact.Os(…)
```

- **A condition follows `test` as it follows `target.os`**, by the binding to the intrinsic, which is known as `target_os` is: by its name, in `core` alone. `Fact` stays as it is, and with it what an error calls the condition.
- **The bootstrap gives `false` to both**, as now, since it has no `hype test`.
- **What goes:** in `hype`, `TestIs` with its parameter through `implied`, both `built_word` with `is_told_through` and `walk.condition`, which they alone read, and the branch in `check/name.hype`. In the bootstrap, its `TestIs`, `condition_operand`, and the branch in `name_value`.
- **Whether a package needs `std` is asked of the conditions**, which are known by then, and no longer of the words. By the word, a package with a `test` of its own that is always true would read `std` under `@when(test)` and not be told to ask for it.
  - What needs none is a file, an `impl` block or an item whose condition implies `test || bench`: `condition_of` and its like in `hype`, `known_at` in the bootstrap. A `test` and a `bench` have that condition already, so they are no case of their own, and an `@when(IN_TESTS)` of the program's counts too.
  - `may_need_std` still looks for the words in the text, as one that is there for nothing costs time alone.
- **The cache needs nothing new.** Its key has whether a program, tests or benches are built.
- **`test_assert` stays an intrinsic**, as it looks into the comparison.

## The plan

Each step leaves the gate green, as the words and the bindings can stand side by side.

1. **`core.build` and its two intrinsics, in both compilers**, while the words still work. Shared cases, each with the `use`:
   - `comptime SHIPPED = !test`, and an item that is `@when(!test)` used under it;
   - `test` in plain code, in an array's size, in a field's default and in a `comptime match`.
2. **Every file that asks takes the names by a `use`**, written by a script that is not kept, in a commit of its own that changes no behavior. With it go the patterns that need another name, the programs in the texts of the harness and of `refactoring_tests.hype`, and the scripts of `library/` that write such files. The cases `when`, `err_when`, `err_when_lang` and `err_unread_lang` have a `core` of their own, which gets a `build`. Those of `fmt/` and `syntax/` read no names and stay.
3. **The words go from both compilers, and the check for `std` asks the conditions.** Shared cases:
   - `test` in a condition with no `use`, whose error names the line that brings it;
   - an item, a parameter and a `comptime` of a body named `test`, each asked in a condition, where it is the program's own that counts;
   - in `err_std_unasked`, `@when(IN_TESTS)`, `@when(!IN_TESTS)`, and a `test` of the package's own that is always true;
   - `err_when` and `err_benches`, whose lines on the word are written for the new rule.
4. **`pools.hype` loses `is_counted`, and `DESIGN.md` has the rule**: the bullets on `test` and `bench` and the examples under "Code under a condition", and under "Tests and benches" that `test` is a word only where an item starts. This file is deleted, and its line in `todo.md`.
