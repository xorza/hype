# A faster gate on a machine

The gate does less work twice: the large jobs run once each where they are needed, `hype` takes its library already parsed, and the C compiler is not asked what it has answered before. CI asks all of it each time.

## Why

The gate takes 170 s and 2,559 s of the processor, and [waits for nothing else](../research/2027-01-02-gate.md). Prototypes of the last two parts were measured in whole runs, one of each:

| | Gate, s | CPU s |
|---|---:|---:|
| Today | 170 | 2,559 |
| The C compiler is not asked twice | 151 | 2,115 |
| And the library is parsed once, in the slower of two forms | 175 | 2,059 |

**Less work for the small programs does not end the gate sooner by itself.** Those that take gigabytes run two at a time: the tests of the packages, the two checks of the workspace, and the compiler that builds itself for four targets. In the last run `suites::of_hype::run` ended after 127 s, and the compiler built itself from 125 s to 169 s, with most cores idle. So this lane is first.

## The large jobs

Starting the compiler's builds of itself among the first tests was tried, and is no help: the gate took 170 s, as the tests of the packages then waited until 125 s for their turn.

**A machine builds the compiler for itself alone, and CI for all four.** Each build takes 44 to 46 s of the processor and writes 70 to 80 MB, so this is some 135 s and 0.2 GB less.

```rust
/// The targets that this run builds the compiler for: all in CI, and on a machine its own.
pub(crate) fn self_built() -> &'static [&'static str];
```

- **That the compiler leads to itself is held on a machine as before**, byte by byte, by the build for its own target.
- **`a_program_has_the_debug_info_of_its_whole_code` reads the compiler for Windows where that is built**, and else the tour for it too, as for the others. That the PDB of more than 1,024 functions is right is then told by CI, and by a machine with Windows.
- Cost: what is wrong with the whole compiler for another target alone is told after the push. Each case of `run/` is still built for one other target.

## The library is parsed once

**`hype` keeps the trees of `core` and of `std` in its cache as plain columns**, and each process copies them. So each test stays a process of its own, on every system alike, and no test sees what another left.

| A small program with `std`, CPU ms | All | Load |
|---|---:|---:|
| Today | 112 | 72 |
| Trees by `serial.packed`, 4.1 MB | 59 | 20 |
| Trees as plain columns, 8.1 MB | 48 | 11 |
| A process that stays and is asked many | 36 to 40 | |

Of a gate the slower form took 129 s of the 316 that small programs load for. What the columns take there is not measured.

```
// syntax
impl Ast {
    /// Writes its columns. Only of a text with no error.
    export fn put(self: &Self, out: &mut Vec<u8>) -> Result<(), OutOfMemory>
    /// What `put` wrote, from `at` on, which is then behind it.
    export fn take(heap: Heap, bytes: &[u8], at: &mut usize) -> Result<Ast, OutOfMemory>
}

// packages
export struct ModuleText {
    …
    /// Its text is the one that this compiler holds, and not what an editor has of it.
    export is_held: bool,
}

export enum MadeKind {
    …
    /// The trees of a library that the compiler holds: where each starts, and those.
    Trees,
}

// driver
/// What a command takes of what was kept.
@derive(Copy, Eq)
pub enum Takes { Everything, TreesAlone }

impl Made {
    pub fn open{Env, Fs}(heap: Heap, takes: Takes) -> Result<Made, OutOfMemory>
}

/// Gives each module of a library that this compiler holds its tree, where it has none. What is not kept is parsed, and kept.
pub fn give_trees{Clock, Fs, Threads}(heap: Heap, made: &mut Made, texts: &mut PackageTexts) -> Result<(), OutOfMemory>
```

```
ReadPackages.read ─ texts, keys
Made.is_right ───── yes: done, and no tree is read
ReadPackages.checked
  ├ give_trees ─ MadeStore.take(.Trees, key) ─ there: Ast.take of each that `is_held`
  │                                          └ not:   parse, Ast.put, MadeStore.keep
  └ Session.take ─ parses each module that still has no tree
editor.read_program ─ known_texts, then give_trees, then Session.take
```

- **The key is the build of the compiler and which library it is**, as the text is part of the build. The store holds an entry to its checksum, so a damaged one is a miss.
- **They are taken behind the answer that is kept.** A `check` of what is known to be right takes 4 ms, and reads none of this.
- **A file of the library that is open in an editor is parsed**, as its text is another one. `known_texts` hands `is_held` on.
- **`check --dump` and `check --stdin` take the trees alone**, where today they take nothing, as they hold the two compilers together. A tree is no answer of a check, and a test holds what is taken to what is parsed, column by column. `--stdin` keeps none, as its files are only read.
- **`build --verify`, and one in another order, take them too.**
- Cost: 8 MB in the cache for each build of the compiler, written once, and read from memory by each process.

## The C compiler is not asked twice

**The harness keeps a hash of each thing that the C compiler was right in.** Where it is in the set, the C compiler is not started. `hype` always runs. This saves where neither the C compiler nor `core` and `std` changed, as in 850 of the last 1,571 commits with code.

```rust
/// What the compilers in C were right in, by the hash of all that it hangs on, kept from run to run.
pub struct Settled { before: HashSet<Digest>, file: Mutex<File> }

impl Settled {
    pub fn has(&self, what: &Digest) -> bool;
    pub fn add(&self, what: Digest);
}
```

| Who asks | What is hashed |
|---|---|
| `Check::runs`, of what is given on the standard input | `bootstrap-c`, the arguments, the input, and what `hype` gave |
| `Corpus::check`, of a compiler in C | the harness, `bootstrap-c`, `interpret`, the case, and each file beside it |
| `soundness`, of each changed program, before it is parsed | the harness, `bootstrap-c`, `interpret`, `texts`, and the program |

- **The harness is part of what a whole case hangs on**, as it says what is asked of one.
- **Hashes and not answers**, which are 116 MB for one gate.
- **`soundness` counts the programs that ran to an end only where none was settled**, as in CI.
- **A check of a folder runs each time**, but for a case, as no list says what it read. So does what is about time, memory or the system: `limits`, `processes`, `files`, and the chain that starts at the bootstrap.
- **There is no set in CI**, by `HYPE_COMPILERS`, nor with `HYPE_BLESS=1`.
- **One file in `kept/`**, 32 bytes an entry, and empty again past 4 MiB.
- Cost: what the C compiler does otherwise from run to run is told by CI alone.

## Files

The drive reads 0.11 GB in a gate and writes 0.92. The 5.9 GB that programs read and the 5.7 that they write are mostly memory and pipes, and cost little time.

- **A file of `assets/` that is too large is refused by its size, before it is read**, in both compilers. Each reads 256 MiB of it today, which is 0.54 GB in `a_link_is_no_asset`, and as much memory for whoever has such a file.
- **The record of what is right in `std`**, 2.6 MB, is read by each build, 3.2 GB in all. It stays, as it comes from memory.

## Decisions

- **The compiler is built for the other targets by CI alone.** Refused: one other in turn, by which two runs of one tree may differ. The user's choice.
- **A process for each test, and none that stays.** One that stays is some 10 ms faster, as [Bazel's](https://bazel.build/remote/persistent), which warns that a tool "may still leak information between requests", and C#'s [compiler server](https://github.com/dotnet/roslyn/blob/main/docs/compilers/Compiler%20Server.md). A wrong case could then pass by what one before it left. The user's choice.
- **A file, and no pipe from the harness.** Of 15 MB a pipe takes 8.2 ms of both sides, a file that the system has in memory 4.2, and one that is mapped and used in place 1.3. The last needs trees that borrow their columns, and a `std` that maps files.
- **Columns, and not `serial.packed`**, which takes 9 ms more to read, for half the bytes.

**Looked at, and left**

- **Several cases built as one workspace**: 8% less for 32 of them, as each member is a program of its own, which has its executable be the same bytes however it is built.
- **A process that forks for each test**: Windows has none.
- **The library kept as it is declared**, which would save 18 ms more. The numbers in a program go by its own packages first, so this is a change of `sema`.
- **Trees in the executable**: the compiler that builds it may have another form of them.
- **Line starts beside the trees**, some 4 ms more, as a file is made before the cache is asked. Worth a look once the trees are there.

## The plan

1. **The large jobs**: `self_built`, for the compiler's builds of itself and for the debug info.
2. **The trees**: `Ast.put` and `take`, `is_held`, `Takes`, `give_trees`, for the commands and the editor. No package of the compiler has `unsafe`, and the prototype that was measured did: the columns are to go by `Simd.load` and `store`, as the floats of `hype.serial` do, and a kind of token by its number. Where that takes over 3 ms more, the choice is asked for. Tests: each column taken is the one that was put; an entry of another build, a damaged one and a cache of nothing; an editor's copy of a file of the library that is another; a kept answer reads no tree.
3. **`Settled`**, and its three users. Tests: each part of a hash, changed alone, is asked again; what was wrong is not kept; a file that is cut short.
4. **The size of an asset before its bytes**, in both compilers, with the case that there is.

After each the gate is timed twice, and it stays only where that shows it. The rules go to the `AGENTS.md` of the harness, the driver and `syntax`, and this file is deleted with the last.
