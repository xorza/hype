# Roadmap

What is not built, in the order it is recommended to be taken in. The first release comes before all of it and has a [list of its
own](release-roadmap.md). What is decided of an item is in [`DESIGN.md`](DESIGN.md), in its proposal or here; the facts and sources are in
[`research/`](research/2026-12-21-compiler-architecture.md). An item gets a proposal when it is next, which takes over what stands here, and it leaves
this file when it lands.

## In order

1. **The compiler keeps what it made of a package, and takes it again where nothing it was made of has changed.** Every body of every dependency is
   checked, as now, and each once. It is [proposed](proposal-compiler-cache.md). Refused: the bodies of a dependency checked only as they are reached, as those of `core` are,
   by which an error in a function that no program calls yet
   is [found by the first that does](https://ziggit.dev/t/lazy-compilation-causing-no-compile-errors-within-unused-functions-is-a-headache/11821).
   Until then each check reads and checks everything.
2. **A handle of the system is a type that must be closed, not a number.** The `unsafe` code of `library/` that asks the system holds files, sockets, pipes and Windows' handles as an `i32`, an `isize` or a `usize`, so
   nothing tells of one that a failure leaves open. A small `@must_close` type around the number makes that an error, as it is for a `File`. No leak is known, but not every function was read for one.
