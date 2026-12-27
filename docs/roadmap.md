# Roadmap

What is not built, in the order it is recommended to be taken in. What is decided of an item is in [`DESIGN.md`](DESIGN.md), in its proposal or here; the facts and sources are in
[`research/`](research/2026-12-21-compiler-architecture.md). An item gets a proposal when it is next, which takes over what stands here, and it leaves
this file when it lands.

## Compiler parity

Both compilers are held to [one contract](DESIGN.md#implementation). The work in C covers the full checker and library,
the runtime on every target, debug information, packages, the command line, formatter,
tests, benches and language server. Retire each difference with its shared tests, including the exclusions in CTest
and the harness. Compiler caches and the optimizing backend stay in Hype alone. Parity takes priority over new language features.

## In order

The bugs of the [log](ISSUES.md) come before all of this list, and a new one before the next item is begun. Then comes what makes the compiler quicker, and its programs, as all later work is built and tested with it: the time of an edit, a build and a test is what the work waits for. Then comes what breaks the programs and manifests there are, so that as few as may be are written anew. The order is the user's choice.
Refused: what breaks first, by which each of those steps is built at today's pace. Cost: their code is written in today's syntax and rewritten with the rest.

1. **[The compiler in Hype keeps the checked form of a package](proposals/checked-packages.md)**, a third of a build after an edit, and then the code of its functions. Every body of every dependency stays checked once, reached or not. Refused: the bodies of a dependency checked only as they are reached, by which an error in a function that no program calls yet
   is [found by the first that does](https://ziggit.dev/t/lazy-compilation-causing-no-compile-errors-within-unused-functions-is-a-headache/11821).
2. **[A rotation is one instruction](proposals/rotations.md)**, small.
3. **`index_mut` is called last**, small: after the place's own parts, and after the right side of an assignment or the other arguments of a method. So `items[a].x -= items[b].x`, `items[a].x = items[b].x` and
   `items[a].hit(items[b].x)` compile where `items` is a `Vec`, a `SlotMap` or a type of a package, as they do of a slice, and the same of what a `Box` holds. What is written first still runs first: `a += b` reads `a` before `b` runs, so where `b` uses the
   variable that `a` is reached through, `index` is called before it and `index_mut` after. `f(&mut v[0], v[1].x)`, where the program itself lends, stays an error. Refused: the right side first, as in
   [Rust](https://doc.rust-lang.org/reference/expressions/operator-expr.html#assignment-expressions), a second order for one operator. Cost: a second search in that one case, and an index that is not there panics after the right side has run.
4. **[Types in `< >`, effects at the call, and `local`](proposals/brackets-and-effects.md)**, with `drop` as a [keyword](proposals/special-cases.md) beside them.
5. **[Manifests as `.hon`](proposals/hon.md)**.
6. **[Files embedded in a program](proposals/embed.md)**, which change the hash of a package as `.hon` does.
7. **[A `Date` is a day, and a `DateTime` a day and a clock time](proposals/time-zones.md)**, batch 1 there, by which `time.date()` becomes `time.in_utc()`.
8. **A command that makes a new package**, whose manifest a person writes by hand now, the line that allows `std` its `unsafe` code among it.
9. **An earlier `hype` builds the next one too**, and what that builds is held to what the bootstrap leads to, byte for byte. It is a way that no C compiler
   has a part in, by [diverse double compiling](https://dwheeler.com/trusting-trust/). Until then the ways are the C compilers that CI has: TinyCC, GCC, Clang and Visual Studio's.
10. **[Time zones](proposals/time-zones.md)**, from batch 2 on, so a program shows a person the hour of their own clock.
11. **A handle of the system is a type that must be closed, not a number.** The `unsafe` code of `library/` that asks the system holds files, sockets, pipes and Windows' handles as an `i32`, an `isize` or a `usize`, so
   nothing tells of one that a failure leaves open. A small `@must_close` type around the number makes that an error, as it is for a `File`. No leak is known, but not every function was read for one.
12. **[What the compiler knows by name](proposals/special-cases.md)**: what is left there to mend.
13. **[`gpu fn`](proposals/gpu-fn.md)**. Its batch 0, `test_assert`, needs none of the rest and may come at any time.
14. **[Files that a package names by address](proposals/package-files.md)**, and then **[SQLite](proposals/sqlite.md)**, the first to need them.
15. **[Unicode's rules for text](proposals/unicode-text.md)**, in a package `hype.unicode`: where a text may be cut, normal forms, and text from right to left. Fonts and text layout stand on it.
