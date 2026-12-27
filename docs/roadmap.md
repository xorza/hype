# Roadmap

What is not built, in the order it is recommended to be taken in. The first release has a [list of its own](release-roadmap.md), and comes where it stands below. What is decided of an item is in [`DESIGN.md`](DESIGN.md), in its proposal or here; the facts and sources are in
[`research/`](research/2026-12-21-compiler-architecture.md). An item gets a proposal when it is next, which takes over what stands here, and it leaves
this file when it lands.

## In order

What makes the compiler and its programs quicker comes first, as all later work is built and tested with it. Then comes what breaks the programs and manifests there are, before the release, so that nobody has to write them anew after it. Both are the user's choice.
Refused: what breaks first, by which each of those steps is built at today's pace. Cost: the code of the cache and the optimizer is written in today's syntax and rewritten with the rest.

1. **The compiler keeps what it made of a package, and takes it again where nothing it was made of has changed.** Every body of every dependency is
   checked, as now, and each once. It is [proposed](proposal-compiler-cache.md). Refused: the bodies of a dependency checked only as they are reached, as those of `core` are,
   by which an error in a function that no program calls yet
   is [found by the first that does](https://ziggit.dev/t/lazy-compilation-causing-no-compile-errors-within-unused-functions-is-a-headache/11821).
   Until then each check reads and checks everything. Steps 1 to 5 of its plan come here, and the others after the optimizer, as both change the same files.
2. **[The optimizer](proposal-optimizer.md)**.
3. **Steps 6 to 9 of the [cache](proposal-compiler-cache.md)**.
4. **Two that are small and wait for nothing**: no package but `core` adds a method to a built-in type, the bug of the [log](ISSUES.md), and
   `index_mut` is called last: after the place's own parts, and after the right side of an assignment or the other arguments of a method. So `items[a].x -= items[b].x`, `items[a].x = items[b].x` and
   `items[a].hit(items[b].x)` compile where `items` is a `Vec`, a `SlotMap` or a type of a package, as they do of a slice, and the same of what a `Box` holds. What is written first still runs first: `a += b` reads `a` before `b` runs, so where `b` uses the
   variable that `a` is reached through, `index` is called before it and `index_mut` after. `f(&mut v[0], v[1].x)`, where the program itself lends, stays an error. Refused: the right side first, as in
   [Rust](https://doc.rust-lang.org/reference/expressions/operator-expr.html#assignment-expressions), a second order for one operator. Cost: a second search in that one case, and an index that is not there panics after the right side has run.
5. **[Types in `< >`, effects at the call, and `local`](proposal-brackets-and-effects.md)**, with `drop` as a [keyword](proposal-special-cases.md) beside them.
6. **[Manifests as `.hon`](proposal-hon.md)**.
7. **[Files embedded in a program](proposal-embed.md)**, which change the hash of a package as `.hon` does.

Here comes the [first release](release-roadmap.md).

8. **A handle of the system is a type that must be closed, not a number.** The `unsafe` code of `library/` that asks the system holds files, sockets, pipes and Windows' handles as an `i32`, an `isize` or a `usize`, so
   nothing tells of one that a failure leaves open. A small `@must_close` type around the number makes that an error, as it is for a `File`. No leak is known, but not every function was read for one.
9. **[What the compiler knows by name](proposal-special-cases.md)**: what is left there to mend.
10. **[`gpu fn`](proposal-gpu-fn.md)**. Its batch 0, `test_assert`, needs none of the rest and may come at any time.
11. **[Files that a package names by address](proposal-package-files.md)**, and then **[SQLite](proposal-sqlite.md)**, the first to need them.
