# A faster gate on a machine

The gate no longer asks the C compiler what it has answered before, and `hype` no longer parses the library anew in each process. Nothing changes in CI, which asks all of it each time.

## Why

The gate is [held by the processor alone](../research/2027-01-02-gate.md), so only less work makes it shorter. It takes 169 s and 2,393 s of the processor. Two parts of that give the same each time:

| | CPU s | Of the gate | When it is saved |
|---|---:|---:|---|
| `bootstrap-c`, `interpret` and `texts` | 499 | 21% | where neither the C compiler nor `core` and `std` changed: 850 of the last 1,571 commits with code |
| The library parsed by `hype`, in 4,163 small programs | 314 | 13% | always |

**What is expected, and not measured yet:** some 420 of the first and 275 of the second can go. That is 169 s to about 140 by the first, and to about 120 by both.

## What was held right once stays so

**The harness keeps a set of hashes: of each question that the C compiler answered rightly.** A hash is of the program that was asked, all that it was given, and the answer that was wanted. Where it is in the set, the C compiler is not started. The set says only "these belong together", so a wrong answer cannot be taken for a right one.

```
before   hype check …  → A      bootstrap-c check … → B      A == B
after    hype check …  → A      settled has (bootstrap-c, arguments, files, A)?
                                  yes: done
                                  no:  bootstrap-c → B, A == B, and settle it
```

`hype` itself always runs, as it is what changes.

```rust
/// What the C compiler was held to and was right in, kept from run to run. None in CI.
pub(crate) struct Settled { before: HashSet<Digest>, file: Mutex<File> }

/// What an answer hangs on.
pub(crate) struct Question<'q> {
    /// The hash of the executable, which has the text of `core` and `std` in it.
    program: Digest,
    args: &'q [&'q str],
    given: Inputs<'q>,
    /// What it has to give: the other compiler's answer, or the file beside the case.
    wanted: &'q [u8],
}

pub(crate) enum Inputs<'q> {
    /// On its standard input.
    Text(&'q str),
    /// The case that the folder was written from, which has all that is read.
    Case(&'q str),
}

impl Settled {
    /// Whether it was right before, or is now by `hold`, which is then kept.
    pub(crate) fn or_hold(&self, question: &Question<'_>, hold: impl FnOnce() -> String) -> String;
}
```

- **Only what one text holds is asked for by it**: what comes on the standard input, and a case written from its file. A check of a folder of the repository runs each time, as no list says what it read.
- **Of a batch, `hype`'s answer says which members have an error.** The two are equal, so it is as good as the other's, and the second check of those with none is a question of its own.
- **A case of `run/` is settled whole**: that it is interpreted, built and runs as the file beside it says.
- **Nothing is settled of what is about time, memory or the system**: `limits`, `processes`, `files` and the chain that starts at the bootstrap.
- **CI settles nothing**, by `HYPE_COMPILERS`, as it is what judges all. `HYPE_BLESS=1` does not either.
- **The set is one file in `kept/`**, 32 bytes an entry, each appended once it is known. Past 4 MiB it starts empty.
- Cost: what a C compiler does otherwise from run to run, as by an address, is told by CI alone. So is what hangs on the system under a case that runs.

## The library is parsed once

**`hype` keeps the trees of `core` and of `std` in its cache**, one entry for each, and takes them where its own build is the one that made them. So a compiler that somebody builds anew parses it once.

| An empty program with `std`, CPU ms | |
|---|---:|
| Load, most of it the lexer and the parser | 68 to 72 |
| Declare | 18 to 20 |
| Check | 16 to 18 |
| To read 16 MB back, with a hash over them | 5 |

The trees have 18 MB at the most, as that is all that the heap has after a load. They are columns of numbers that name each other by index, so they are written and read as they lie in memory.

```
impl Ast {
    /// Writes its columns. Only of a text with no error.
    export fn write(self: &Self, out: &mut Vec<u8>) -> Result<(), OutOfMemory>
    /// What `write` wrote.
    export fn read(heap: Heap, from: &mut &[u8]) -> Result<Ast, OutOfMemory>
}

export enum MadeKind {
    …
    /// The trees of a library that the compiler holds.
    Trees,
}
```

```
load ─ PackageTexts: each module of a held library has its text, and no tree
     ├ MadeStore.take(.Trees, key) ─ there: each `ModuleText.ast` is read from it
     └                              └ not:  parse, as today, and MadeStore.put
```

- **The key is the build of the compiler and which library it is**, as the text is part of the build.
- **The store holds an entry to its checksum already**, so one that is damaged or cut short is a miss.
- **All commands take it, `check --dump` and `check --stdin` too**, which take nothing today, as they hold the two compilers together. A tree is no answer of a check, and a test of `kept.rs` holds what is read back to what is parsed, column by column. The rule of the [driver](../../compiler/hype/driver/AGENTS.md#what-the-compiler-made) is changed by that.
- **A person gains too**: a small program would be checked and built in some 40 ms in place of 60, where it is not itself kept. This is reckoned from the stages and not measured.
- Cost: 18 MB in the cache for each build of the compiler, which the limit of the cache takes away.

## Decisions

- **Only the compiler's own library is kept parsed, and no other package.** It is 54,000 lines that no one edits, and most programs are small beside it. Zig keeps [each file](https://github.com/ziglang/zig/blob/0.14.1/src/Zcu/PerThread.zig), held to its size and its time of change, and the library in the folder that all projects share.
- **The C compiler keeps nothing**, by its [own rule](../../compiler/c/AGENTS.md), and so is asked less instead.
- **The trees are not put into the compiler as it is built.** The compiler that builds it may have another form of them, so the first of a chain would hold what it cannot read.

**Looked at, and left**

- **The library's own tests left out of what a compiler holds**: 18 files with 4,383 of its 54,091 lines. With the trees kept it is under 1% of the gate.
- **Bodies parsed once they are asked for**, as the lexer has to find their ends all the same.
- **Cases asked of one process, as `texts` is**: each would no longer be started as a user starts it.
- **Fewer cases**, as what they find is why the gate is there.

## The plan

1. **`Settled`, for what is given on the standard input**: `mutants`, `soundness`, `formatted`, 175 s of the 499. Tests: another program, argument, text or wanted answer is asked again; one that was wrong is not kept; a file that is cut short. The gate twice, before and after.
2. **The same for the cases**: `run`, `check`, `target` and `build` of the C compiler, and what `hype` is held to in a case.
3. **The trees.** Tests: each column read back is the one that was written; an entry of another build, a damaged one and a cache of nothing. The time of a small program and of the gate, before and after.

Each stays only where the gate shows it. The rules go to the `AGENTS.md` of the harness, the driver and `syntax`, and this file is deleted with the last.
