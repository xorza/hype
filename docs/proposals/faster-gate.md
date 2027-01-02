# A faster gate on a machine

The C compiler is not asked what it has answered before, and no program reads what it refuses. CI asks all of it each time.

## Why

The gate [waits for nothing but the processor](../research/2027-01-02-gate.md). It took 170 s and 2,559 s of the processor, and takes 147 to 157 s and 2,170 since the compiler builds itself for this machine alone and its library is [parsed once](../research/2027-01-02-kept-trees.md). Some 500 s of the rest are the C compiler's and its interpreter's, and most of these answers are known.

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

## Found

- An editor that has another text of a file of the held `core` or `std` may leave records of what it checked against that text under the key of the library as the compiler holds it: `package_key.hype` hashes no file of a held package.

## Decisions

- **The compiler is built for the other targets by CI alone.** Refused: one other in turn, by which two runs of one tree may differ. The user's choice.
- **A process for each test, and none that stays**, and the library from a file and not a pipe, as the [driver](../../compiler/hype/driver/AGENTS.md#what-the-compiler-made) has it now. The user's choice.

**Looked at, and left**

- **Several cases built as one workspace**: 8% less for 32 of them, as each member is a program of its own, which has its executable be the same bytes however it is built.
- **A process that forks for each test**: Windows has none.
- **The library kept as it is declared**, which would save 18 ms more. The numbers in a program go by its own packages first, so this is a change of `sema`.

## The plan

1. **`Settled`**, and its three users. Tests: each part of a hash, changed alone, is asked again; what was wrong is not kept; a file that is cut short.
2. **The size of an asset before its bytes**, in both compilers, with the case that there is.

After each the gate is timed twice, and it stays only where that shows it. The rules go to the `AGENTS.md` of the harness, the driver and `syntax`, and this file is deleted with the last.
