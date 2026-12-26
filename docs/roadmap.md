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
   [`index_mut` is called last](proposal-slot-map.md), the first step of that plan.
5. **[Types in `< >`, effects at the call, and `local`](proposal-brackets-and-effects.md)**, with `drop` as a [keyword](proposal-special-cases.md) beside them.
6. **[Manifests as `.hon`](proposal-hon.md)**.
7. **[Files embedded in a program](proposal-embed.md)**, which change the hash of a package as `.hon` does.

Here comes the [first release](release-roadmap.md).

8. **A handle of the system is a type that must be closed, not a number.** The `unsafe` code of `library/` that asks the system holds files, sockets, pipes and Windows' handles as an `i32`, an `isize` or a `usize`, so
   nothing tells of one that a failure leaves open. A small `@must_close` type around the number makes that an error, as it is for a `File`. No leak is known, but not every function was read for one.
9. **[`SlotMap` and `SideTable`](proposal-slot-map.md)**, but for its first step, which is item 4.
10. **[What the compiler knows by name](proposal-special-cases.md)**: what is left there to mend.
11. **[`gpu fn`](proposal-gpu-fn.md)**. Its batch 0, `test_assert`, needs none of the rest and may come at any time.
12. **[Files that a package names by address](proposal-package-files.md)**, and then **[SQLite](proposal-sqlite.md)**, the first to need them.
