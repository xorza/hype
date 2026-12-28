# What a compiler keeps between runs

2026-12-26. For what [the driver](../../compiler/hype/driver/AGENTS.md#what-the-compiler-made) keeps.

## Where a build's time goes

On x86-64 Linux, on a high-end laptop processor, 16 threads, one run each. A copy of the compiler had its clock read around each stage and each body, and the sum of the stages is within 4% of
the whole.

| ms | `tour` | `echo` | `triangle` | `server` | the compiler |
|---|---|---|---|---|---|
| Files read and parsed | 41 | 47 | 79 | 96 | 190 |
| Declarations | 18 | 20 | 48 | 37 | 97 |
| Bodies, each package's | 265 | 273 | 543 | 954 | 1,999 |
| of these the program's own | 0 | 1 | 2 | 2 | 130 |
| Defaults that reflect | 13 | 57 | 54 | 115 | 243 |
| Instances | 91 | 108 | 191 | 282 | 1,711 |
| Optimizing and machine code | 30 | 134 | 194 | 529 | 2,162 |
| Linking | 2 | 13 | 18 | 58 | 220 |
| **The whole build** | **478** | **677** | **1,163** | **2,129** | **6,772** |

- **With the bodies of every dependency checked only as they are reached**, as those of `core` are, the same builds take 118, 374, 617, 1,396 and 5,153 ms. That is what a record that a package is
  right would give, less the time to read the record. The copy left out what `allow_effects` needs of a body that is not checked.
- **Of the 5,153 ms of the compiler, 2,006 are instances**, and at least 1,477 of these are the check of the 5,856 bodies of dependencies that it reaches and that could be told apart by name, of 7,780.
- **Optimizing alone is 1.4 to 1.5 s of the 2.2 s** that the compiler's functions take, and for `echo` 97 of 124 to 129 ms.

### With what was checked and built

A high-end laptop processor, medians of five, 2026-12-27. *Records* is a build after each dependency was found right, and *unchanged* one after the same build.

| ms | `tour` | `echo` | `triangle` | `server` | the compiler |
|---|---|---|---|---|---|
| `build`, before | 359 | 488 | 735 | 1,385 | 3,883 |
| `build`, nothing kept yet | 361 | 491 | 732 | 1,374 | 3,903 |
| `build`, records | 74 | 201 | 314 | 761 | 2,808 |
| `build`, unchanged | 9 | 10 | 13 | 16 | 28 |
| `check`, nothing kept yet | 341 | 400 | 598 | 1,053 | 2,730 |
| `check`, unchanged | 9 | 11 | 14 | 19 | 28 |

`hype test` of the repository, 1,367 tests of 29 packages, takes 15.0 s with nothing kept and 3.6 s again, with 1,153 of them taken: the rest use effects, and 91 of `std` alone take 3.2 s of it, as some wait on purpose.

### What is left of a build after an edit

On the same processor, 2026-12-27, medians of five, by copies that stop after each stage. Every dependency was found right before, and the program is built anew. In ms, with all 16 threads and with 4 of the fast cores:

| | the compiler | on 4 cores | `server` | on 4 cores | `echo` | on 4 cores |
|---|---|---|---|---|---|---|
| Files read, parsed and hashed, and the check | 1,624 | 1,692 | 425 | 431 | 110 | 103 |
| The first form of each function | 129 | 200 | 44 | 41 | 9 | 8 |
| Optimizing | 365 | 663 | 123 | 133 | 34 | 30 |
| Machine code | 162 | 364 | 31 | 69 | 9 | 10 |
| Its functions joined to one object | 163 | 174 | 34 | 29 | 5 | 5 |
| Linking and writing | 220 | 253 | 57 | 54 | 15 | 9 |
| **The whole build** | **2,663** | **3,346** | **714** | **757** | **182** | **165** |

- **Bodies of dependencies that the program reaches, checked again, are 930 ms of the compiler's, 305 of `server`'s and 65 of `echo`'s**, by the samples of a profile: a third of each build and more. Instances made of them are 23, 12 and 10% of the samples, and the program's own bodies less than 6.
- **Those bodies are 1.5 million rows of blocks, statements, locals, places, operands and cases** for the compiler, 0.32 for `server` and 0.07 for `echo`, in 15,822, 4,067 and 1,386 bodies.
- **100,000 statements like theirs, 11 bytes each, are read by `packed` in 18.5 ms**, 185 ns each, and the rows of the other lists are smaller. So the rows of the compiler take some 170 ms with one thread and those of `server` 40, and as much again, my guess, the hash of the bytes and the names in them.
- **The machine code of every function kept would save less than the 162 ms it takes**, 6% of the compiler's build, or 11% on 4 cores, and with the optimizing 20 and 31%, less the hash of every function's first form and the reading. The plan had taken 0.7 s for the first, and 1.4 for the second: the
  [optimizer](2026-12-26-optimizer-measured.md) has become faster since.
- **`hype test` with `--rerun` runs the tests of `ir` in 0.15 s, of `sema` in 0.11, of `serial` in 0.22 and of `crypto` in 0.45**, and a build and a run of each from nothing take 1.9, 1.5, 1.1 and 0.8. For the whole repository it is 9.5 s, and 3.5 where what passed is taken.

### With the bodies of dependencies

On the same processor, 2026-12-28, medians of four builds, every dependency found right before and the program built anew. The executables and the debug files are the same byte for byte.

| ms | the compiler | `server` | `echo` |
|---|---|---|---|
| Bodies checked again | 2,680 | 706 | 185 |
| Bodies taken | 1,885 | 481 | 151 |
| Those of functions that reflect too | 1,646 | 465 | 151 |
| Nothing kept yet, bodies not left | 3,810 | | |
| Nothing kept yet, bodies left | 3,780 | 1,080 | 500 |

- **What was checked again before**, as the time of each body: 1,333 ms of the compiler's, of which 311 are instances of functions that reflect, 325 and 35 of `server`'s, 64 and 4 of `echo`'s.
- **The entries of the three have 24 MB**, the largest 5.6, `std` 1.7. Their hash was the largest new cost of the first thread, 6% of the compiler's; one thread for each package took 50 ms off it.

### What the code of dependencies would save

Not built. What is left of a build after its check is the first form, the optimizing and the machine code of each function, with the table above some 650 ms of the compiler's 1,646, 200 of `server`'s 465 and 50 of `echo`'s 151, on 16 threads.

- **Whose code it is**, by the bytes of each function, where one belongs to the last package that it names: of `server` 98% is of dependencies. Of the compiler 83% is, but an edit of `sema`, where most fall, leaves 18% that does not depend on what was edited.
- **A function that is called once goes into its caller whatever its size, which only a whole program knows.** A compiler that does so only for what the program itself brings, so that the code of a dependency is one for all, makes the compiler 53% larger, 15.9 MB for 10.4, `server` 64, `echo` 28 and `tour` 12, and the compiler that it builds takes 2 to 5% longer.

## The order of the checks

Two copies of the compiler check what a program reaches before anything else. One then proves the rest of every dependency, the other takes all of them as proven. The best of 4 builds, 2 of the compiler, on the same processor:

| ms | `tour` | `echo` | `triangle` | `server` | the compiler |
|---|---|---|---|---|---|
| Today's compiler | 424 | 605 | 1,195 | 2,167 | 6,993 |
| Reached first, then the proofs | 360 | 614 | 1,100 | 2,085 | 6,863 |
| All taken as proven | 105 | 321 | 536 | 1,340 | 5,091 |

- **The last two gave the same executable and the same debug file** for four of the five. The executables of `server` differed in the build id and the check sum of the debug file alone, and its debug file in one type, with 5 fields in one and declared without them in the other, as only a proof had laid it out.
- **Today's order gives another program**: `check --dump ir` of `tour` has a frame of 18,056 bytes where the others have 17,464, as tables that only unreached bodies make are counted for the frame of an `async` call through a `dyn`.
- **The copies left out** the reading of any record, and what `allow_effects` needs of a body that is not checked.

## What stays the same

By the text of each function after its last optimization, `check --dump ir`, which leaves out the lines a debugger reads.

- **After an edit of the compiler, of its 4,155 functions there changed**: 1 by another text in a panic, 3 by another condition in a method of `collections`, and 12 by two more lines at the top of a file, those that
  state a line in a panic. By size that is 0.3%, 0.1% and 0.7%.
- **Of another program's functions the same are**, by size, compared with those of the other four: `tour` 85%, `echo` 56%, `server` 9%, `triangle` 8%, the compiler 1%. The last three use packages that none of the others does. By
  name `echo` has 91%, so more than a third of what it shares by name differs by its text, as a function that is called once goes into its caller whatever its size.

## Tests

- **Of 1,121 tests of the library and the compiler, 971 use no effect but `Random`**, by their heads.
- **`hype test library/serial` takes 2.25 s with its 57 tests and 1.90 with one of them**, so nearly all of it is the build.

## The disk

- **To list 20,000 files in 256 folders and ask the size of each** takes 27 ms on an SSD, with what the system had of them in memory.
- **SHA-256 of 4.5 MB** takes the compiler [23 ms](../../compiler/hype/driver/AGENTS.md) with one thread. Its own source is 5.7 MB, `core` and `std` 1.4 MB.
- **A checksum in place of SHA-256 at the end of each entry**, 2026-12-28, by a package of 3 lines that uses `std`, whose record is 1.9 MB, on one core: a check takes 63 ms and not 71, a build 77 and not 85. SHA-256 had been a tenth of either, and the checksum is 0.7%.

## What others do

- **[Go](https://github.com/golang/go/blob/master/src/cmd/go/internal/cache/cache.go)** has one cache a user for all projects. An action's key is a hash of [all that goes into it](https://github.com/golang/go/blob/master/src/cmd/go/internal/work/buildid.go),
  the content of its files and the compiler's among it, and the next action takes the hash of what came out, so one that gives the same again stops the work there. The time of a file is set at most once an hour as it is used, and once
  a day what was unused for 5 days goes: "essentially all reuse of cached entries happened within 5 days of the previous reuse". As that lets a cache grow without a bound for days, there is now an experiment, `trimbuildcache`, that
  trims by size too, from 5 GiB on, and keeps a running size that is not exact. `GODEBUG=gocacheverify=1` builds all anew and compares. Fetched modules lie apart and are never trimmed.
- **[Go's tests](https://github.com/golang/go/blob/master/src/cmd/go/internal/test/test.go)**: one that passed is not run again where the executable is the same, and the files it opened in its module and the variables it asked for are. The line says `(cached)`.
- **[ccache](https://github.com/ccache/ccache/blob/master/doc/manual.adoc)** holds 5 GB unless told otherwise by `--max-size`, which it writes into a file in the cache's folder. A hit sets the file's time, and what was used longest ago goes first. As
  [counting files is costly](https://github.com/ccache/ccache/blob/master/src/ccache/storage/local/localstorage.cpp), it keeps running totals, and takes more away than it has to.
- **[Cargo's cache of packages](https://github.com/rust-lang/cargo/blob/rust-1.80.0/src/cargo/core/global_cache_tracker.rs)** has a SQLite database of when each was used and its size, behind a lock, and trims once a day.
- **[Bazel](https://bazel.build/remote/caching)** trims its cache on disk by size and by age, between two builds, from 7.4 on.
- **[LLVM's store](https://github.com/llvm/llvm-project/blob/main/llvm/lib/CAS/UnifiedOnDiskCache.cpp)**, which Swift's cached builds use, is a pair of folders: past the limit a new one is begun, and what is used is copied from the one before. Its
  own words are that a folder grows without a bound while any process has it open.
- **[ThinLTO](https://github.com/llvm/llvm-project/blob/main/llvm/include/llvm/Support/CachePruning.h)** looks at its folder every 20 minutes at most, takes away what is a week old, and removes only files with a name it gives.
- **[Cranelift](https://github.com/bytecodealliance/wasmtime/blob/main/cranelift/codegen/src/incremental_cache.rs)** keeps the machine code of a function by the hash of the function, so programs that share code share it. A setting compiles
  each hit anew and compares.
- **[Zig](https://codeberg.org/ziglang/zig/src/branch/master/src/Zcu/PerThread.zig)** keeps the form of each file after its parse, those of its library in a folder for all projects and those of a project beside it. It asks a file's size,
  time and inode. Its [documents](https://ziglang.org/documentation/master/build.html) say that nothing is taken away yet.
- **[Cargo](https://goals.rust-lang.org/2026/cargo-cross-workspace-cache.html)** has a cache for all workspaces among its goals of 2026, and expects to have it on nightly alone this year.
- **[rustc](https://rustc-dev-guide.rust-lang.org/queries/incremental-compilation-in-detail.html)** keeps the results of single queries with what each asked, beside the project. [Rust 1.52.1](https://blog.rust-lang.org/2021/05/10/Rust-1.52.1/) turned that
  off for everybody, as wrong hits could give wrong programs, which a new check had found.
- **[Against queries](https://matklad.github.io/2026/02/25/against-query-based-compilers.html)**: cut the work by what the language makes independent, and leave queries for as late as can be, as they are slower and harder to make fast.
