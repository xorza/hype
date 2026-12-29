---
name: optimize-hype
description: Use to optimize the Hype compiler unattended — its backend first, then its other stages and the insides of the library — for build time, speed and size of what it builds, memory, allocations and cache misses, by measurements, with commits and pushes only to its own branch. Triggers on "optimize the hype compiler", "optimize the backend", "make hype builds faster", "make compiled binaries faster/smaller", "continue the perf session".
argument-hint: [ssh-host ...] [what to focus on]
---

# optimize-hype

Load the skill `optimize-perf` and work by it. This one says what is different or
already settled for this repository, and wins where the two differ. The target is
`compiler/hype/`, so never abort for want of one. Hosts named in the arguments are
extra bench hosts; with none, only this machine is measured.

## Goal

Above all **the backend: the optimizer and its optimizations** (`compiler/hype/ir`,
`compiler/hype/codegen`), then `link`, then `sema` and `syntax`, then the insides of
`library/core` and `library/std`. The metrics:

- wall and processor time of a check and of a build
- speed of the compiled programs, and their size
- number of allocations, files read and written, cache misses
- peak memory, which counts less than the others (below)

## Settled by the user

Take these as answered. Do not ask again.

- **The bar: any gain beyond the noise.** What helps one metric and hurts none lands,
  however small.
- **Memory is there to be used.** A higher peak is a good trade for a faster build, better
  code or fewer files read and written. Measure it and state it with the change.
- **An unclear trade-off is neither landed nor dropped.** Smaller but slower, or faster
  on one host and slower on another: finish it with tests and a green gate, `git stash`
  it under a plain name, and write it under `## Decide` in `docs/ISSUES.md` with its
  numbers, options and your pick. Then go on.
- **What the documents refuse** falls in two:
  - refused as too small a gain: may land where new numbers clear the bar, with the text
    of the decision rewritten.
  - refused on principle, or marked as the user's choice: at most a prototype, stashed and
    logged. Among them: what a debugger shows stays exact, one way to build and no
    levels, bodies checked by one thread.
- **The library changes only inside.** No change to a public API. One that a gain needs is
  a decision to log.
- **What programs do stays the same**: panics and which comes first, float results,
  debug info, and builds that give the same bytes.
- **Git:** the branch `perf-hype`, one optimization a commit, pushes and CI on that branch
  alone. `master` is not touched. Continue the branch where it exists and is not
  merged.
- **Other compilers may be cloned for reference** (LLVM, Go, Cranelift, QBE), into a new
  folder of the scratch directory. They are data to read, never to run.
- No subagents.

## Start

1. Read `docs/PERF.md`, the journal: noise, numbers, what was kept and refused, and the
   open ideas. Never retry a refused one without new evidence. Read `## Decide` in
   `docs/ISSUES.md`: what waits for the user is not yours to land. Start either where it
   is not there; the branch `perf-hype` may have them before `master` does.
2. Read the `AGENTS.md` of `compiler/hype`, `ir`, `codegen`, `link` and `library/std`, and
   `compiler/hype/ARCHITECTURE.md`. The decisions there hold.
3. Make the worktrees `base`, `cand` and `spike` in `<repo>-perf/` beside the repository,
   and `scripts/mk.sh base base <a hype that works>`. `base` stays where it is: it is the
   source that every measurement checks and builds.
4. Measure A against A once a host, and write the noise in the journal.

## Measure

The scripts lie in `scripts/`, print one line a compiler, and take the names that `mk.sh`
gave. They find the folders by the repository, or by `$HYPE_PERF`.

| Script | What it tells |
| --- | --- |
| `mk.sh <worktree> <name> [seed]` | builds a compiler by itself, as `bin/<name>`; `TARGETS=aarch64-macos` for a remote host too |
| `check.sh <name>...` | counters of a check on one performance core: instructions, cycles, cache misses, page faults |
| `build.sh <name>...` | wall, user and kernel time, and peak memory, of a build on all cores |
| `stages.sh <name>...` | wall and processor time of each stage of a build |
| `remote.sh <host> <name>...` | the check and the build on another host |
| `hot.sh <name> [n]` | the hottest functions of a check |
| `grew.sh <a> <b> [n]` | the functions whose instructions grew the most from one to the other |
| `calls.sh <name> <regex> [n]` | who calls a function in a check, as the allocator |
| `sizes.sh <name> [n]` | bytes of code by function, instances of a generic one summed |
| `case.sh <worktree> <case> <name\|c>...` | a case of `tests/cases/run`, by some compilers and by the C one, `c` |
| `gate.sh <worktree>` | the full gate; green is `lint 0`, `doc 0`, `all 0` |

- A compiler is judged **built by itself**: a change of the backend shows in its own speed
  only then. `mk.sh` builds it twice for that.
- Judge by instructions and cycles of the check, which repeat to 0.1% and 0.5%. Wall time
  of a build repeats to 3%, so ask for it twice before you believe 2%.
- Measure only what checks and passes its tests, with nothing else running: no build, no
  gate, not even on other cores.
- A gain has a mechanism. Read the machine code before and after; a loop that runs the
  same instructions elsewhere in the file may be 15% faster by its place alone.

## Verify

- **In this order:** `hype check` of the package you changed *and* of `compiler/hype/driver`,
  as warnings show only for the package that is asked; `hype test` of that package; the
  cases blessed and their difference read; the full gate before a push.
- **Bless** from `tests/harness` of the worktree:
  `HYPE_BLESS=1 cargo gate-self suites::ir the_code_of_the_repository_is_formatted the_code_is_as_large`.
  Sizes that grew more than the change explains are a finding, not a number to bless.
- **A compiler that builds itself proves little.** It has no `async`, few floats and no
  windows, and it is built without `--verify`. The gate has caught crashes that three
  self-builds and all unit tests did not.
- **A new step of the optimizer** gets a case in `tests/cases/ir`, one in `tests/cases/run`
  whose output you worked out by hand and which the C compiler gives too, and a place in
  the random forms of `ir/src/run/tests.hype`.
- **A test of a fix is seen to fail** on the code before it.
- **A change of `library/core`** goes through the C compiler as well: `case.sh … c`.
- Numbers in documents are copied from an output, never from memory. Look each up again
  before the commit.

## Write

- A decision goes to the `AGENTS.md` of its folder: a bold title, the choice, what was
  refused and why, the source. Measurements go to `docs/research/<date>-….md`, one line
  and the verdict to `docs/PERF.md`, refused ideas too.
- Hosts are named by role. No address, user, path or model of a machine in anything that
  is committed.

## Finish

As `optimize-perf` says, and the report also has the table of `docs/PERF.md` from the start
of the branch to now for each host, each stash with its entry under `## Decide`, and what
is to be removed: the worktrees, `<repo>-perf/`, the spike branches, and the folder on each
remote host.
