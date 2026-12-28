# What the language server reads at each change

A change in an editor makes [a new program](../../compiler/hype/lsp/AGENTS.md), which takes over the trees of the files that are the same and reads all their declarations again. Nothing of this is built. The numbers are [here](../research/2026-12-28-language-server-reads.md).

## Why

In the workspace of this repository, 52 packages and 346,000 lines, an answer comes 238 ms after a change. In a package of a few lines that uses `std` it takes 22. Two parts of that are work that no answer waits for:

- **`warn_unread_imports` walks the tree of every file that is asked for** before the first body is checked. That is a quarter of the server's time in the large workspace, more than all of `read_declarations`.
- **The declarations of `core`, and of the dependencies known to be right, are held to the rules of the language again**: whether each impl has what its trait asks for, and whether two overlap. The check that found them right did so.

## What it becomes

**1. The imports that nothing reads are looked for with the check, not before it.**

- `Step.Imports` stands last in `Part.Built`, after `Step.Instances`, and goes on a file at a time, so `pause` is asked between two as between bodies. `check_file` does it for its own file, after its bodies.
- `Checking` holds which files are done, a `BitSet` of modules, so none is told of twice.
- `read_program` no longer calls it. `hype check` prints the same, as what is told is put in the order of the files.
- A program stopped by a syntax error is told of none, as today.

**2. What is known to be right is not held to the rules of declarations again.**

- `Program.is_brought` says it of a definition already. The same question of a module, `is_right_module`, is what both ask.
- `trait_impls` and `impl_types` leave out the impls of such a module, but for what they write that others read, `effect_default`.
- `coherence` leaves out a pair of impls only where both are of such modules. One of the pair may be of the package that is asked for and stand first, and the error is then told at the other.
- `check_proven`, by which an editor has the bodies of such packages checked too, does not bring these rules back, as they were kept.

## Decisions

- **A pair of impls in two dependencies that do not know each other is not looked at.** An impl is in the package of its trait or of its type, so to overlap one of the two packages has to depend on the other, and its own check saw both.
- **No program is kept from one change to the next.** rust-analyzer gives each input [a durability](https://rust-analyzer.github.io/blog/2023/07/24/durable-incrementality.html), so what depends on the standard library alone is not looked at again; it had cost 300 ms at each change. That is for a program of queries, which [`ARCHITECTURE.md`](../../compiler/hype/ARCHITECTURE.md) refuses. Refused here too:
  - *A copy of the program as it was before the packages that a change reaches.* Every table of `Program` gets a way to be copied, and each pass of `read_program` runs in two parts. A change in a package that most depend on gains nothing.
  - *One program taken back to that point.* A table that keeps one id too many gives a wrong answer, and nothing tells.
- **After both, an answer in the large workspace takes about 160 ms**, half a millisecond for 1,000 lines, so the limit of 100 ms at 65,000 holds three times over. A copy is looked at again once it does not.

## Open

- **When is a file told of an import that nothing reads?** With the errors of its bodies (recommended): for the file that is open that is as soon as today, but for the time that its bodies take. Or once all is checked, 3.6 s in the large workspace, which is less code.

## Plan

1. **The imports**: `Step.Imports`, `check_file`, `Checking`. Tests: a check in steps finds what one at once does, with an unread import in each of two files; `check_file` tells of its own file's alone, and once; the server tells of one with the errors of its file.
2. **The rules**: `is_right_module` and the three passes. Tests: an impl that lacks an item in a proven package is not told, and is told where the package is not proven; an impl of the package that is asked for that overlaps one of a proven package is told, whichever of the two stands first.
3. **Measure** both again as in the research, and fold: item 1 goes into the doc comment of `Step`, item 2 and the refused options into `lsp/AGENTS.md`, beside "A new program at each change". This file is deleted.
