# `std` proven once

The gate checks the whole of `std` 79 times. Once is enough for most of them, and the gate is then 11 s shorter.

## Why

`hype` checks `std` whole the first time it meets it, and keeps in its cache that it is right, with its checked bodies. Each later build takes that.

About sixty of the harness's builds have a cache of their own, to see what is kept there. Each starts without that record, so each proves `std` again, at 1.7 s of the processor. The shared cache starts without it too, and the first 18 or so programs prove `std` at the same moment.

**The cause is that a cache made by a test lacks what every real one has.** The trees of the library are [already given](../../tests/harness/tests/hype/kept.rs) to each. The proof is the other half.

## What it gives

Tried on the whole gate, [with nothing changed](../research/2027-01-02-gate.md#with-what-an-earlier-run-found):

| | Today | After |
|---|---:|---:|
| Gate, s | 123 | 111 |
| Processor, CPU s | 1,800 | 1,615 |
| To the drive, GB | 0.98 | 0.77 |
| Times `std` is proven | 79 | 23 |

It should gain as much after a change of the compiler, and in CI, as both start without the proof too. Neither was measured. Reads stay as they are. The 23 left build for another target or as a test, whose record is another, or are about an empty cache.

## The final form

One small program is built first, in a cache of its own. What that leaves is linked into the shared cache and into each that a test makes.

```rust
// tests/harness/tests/hype/cache.rs

/// A folder in which a compiler keeps what it makes.
pub(crate) struct Cache(PathBuf);

/// What the compiler leaves of its library after one build for this machine: two trees, and that `std` is right.
static LIBRARY: LazyLock<Cache> = …;

/// Links what is kept of the library into the cache at `folder`.
pub(crate) fn give_library(folder: &Path);

impl Cache {
    /// As one is after any build: it has the library.
    pub(crate) fn of_library(name: &str) -> Self;
    /// It holds nothing, not even the trees.
    pub(crate) fn empty(name: &str) -> Self;
    /// Nothing is ever kept in it.
    pub(crate) fn of_nothing(name: &str) -> Self;
}

// tests/harness/tests/hype/compiler.rs

/// The compiler in Hype, before the shared cache has the library.
pub(crate) fn started() -> &'static Path;
```

```
COMPILER, on its first use
├─ started(): the compiler is built, or taken as kept
└─ give_library(CACHE)
   └─ LIBRARY: started() builds the small program, in a cache of its own

Cache::of_library, Remotes::empty_cache, the server of files.rs
└─ give_library(their own folder)
```

- `TREES` and `give_trees` go.
- Today's `Cache::empty` has the trees, so its name is wrong. It becomes `of_library`, and `empty` is what it says.
- `LIBRARY` starts the compiler by `started()`, as `COMPILER` is not there until the library is given.

## Decisions

- **The small program has an error in it**, `fn main() { none }`. `hype` [records a dependency](../../compiler/hype/driver/AGENTS.md) though the program is wrong, and then nothing else: no record of the program itself, which no test may find. That there are just two trees and one proof is asserted.
- **The shared cache is given the library where the compiler is made ready, not where the cache is first named.** A test may name the cache while it holds a slot. With the build there, every slot was held by a test that waited for the build, which waited for a slot, and the gate hung.
- **Linked, not copied.** The three files are 10.7 MB, and about a hundred caches take them.
  - Cost: a test that writes into a record in place changes it for all. It would be a miss by its checksum, so the gate gets slower and not wrong. Such a test takes `Cache::empty`.
- **No cache behind the cache in `hype`.** A second folder that is only read would do the same, and only these tests would use it.
- **Only this machine's target, and no test build.** The 23 that are left are 39 CPU s over many keys, and each more seed is a build that every run waits for.

## The plan

1. **A file of its own.** `Cache`, `TREES` and `give_trees` move from `kept.rs` to `cache.rs`, as they are. `releases.rs` and `files.rs` take from them, and `compiler.rs` will.
2. **The library is given.**
   - `LIBRARY`, `give_library`, `started` and the three kinds of `Cache`, as above.
   - Three tests take `Cache::empty`, as they count records, remove them or write into one: `an_executable_is_the_same_whatever_is_kept`, `an_editor_keeps_which_dependencies_are_right_and_takes_it` and `the_trees_of_the_library_are_taken_where_they_are_needed`.
   - A test that what is given is taken. After a build of a program with `std`, a `Cache::of_library` has two records of packages: the one it was given, and the program's. A third would be `std` under another key, by which the gain is lost and nobody told.
   - The rule goes to the [harness's `AGENTS.md`](../../tests/harness/AGENTS.md), and this file is deleted.
