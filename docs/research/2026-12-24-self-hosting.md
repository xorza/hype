# Self-hosting test times (2026-12-24)

Both warnings reproduced on `65b5159f`, with the C gate idle. They measure time since the test
started, including time waiting for the compiler in Hype to be built. A run of `cargo gate-self`
shares that build between tests through `COMPILER`. In the two isolated runs it took about 17 s
each, measured by sampling the children of the test process every 100 ms.

| Run | Elapsed time |
| --- | ---: |
| `65b5159f`, all 65 tests | 88.83 s |
| `4fdad882`, all 65 tests | 89.70 s, 89.88 s |
| `4fdad882`, `cargo gate-self --test-threads=4` | 91.25 s |
| `4fdad882`, `cargo gate-self a_changed_file_that_parses` | 19.14 s |
| `4fdad882`, `cargo gate-self a_changed_package_is_checked` | 33.89 s |

The unfiltered runs above used 1,129 to 1,135 CPU seconds per run on 16 logical processors.
Several tests each call `side_by_side` with up to one worker per processor. One sample had
67 direct children running at once. The four-thread run had neither warning.

## What the two tests do

The package comparison scheduled 4,988 pairs of compiler runs. Fourteen names shared by
`check` and `mir` meant 336 of the `check` inputs were overwritten before either compiler read
them. With a folder per suite there were 4,988 distinct folders. The isolated test then took
35.02 s and the full suite 89.23 s.

To measure the cost of embedded `core`, each compiler ran
`check --dump hir --target x86_64-linux .` on `fn main() { }`. The package name alternated
in ABBA order between `corpus.tiny` and `hype.core`. The latter is itself the core package.
The status and dump were identical. Medians of 32 runs per cell on one processor follow.
The mutations include invalid inputs and larger packages, so the medians describe this control
alone.

| Compiler | With embedded core | As core |
| --- | ---: | ---: |
| Rust | 17.947 ms | 1.030 ms |
| Hype | 12.869 ms | 0.724 ms |

The formatter writes batches of files and runs `fmt` followed by `fmt --check`. On disk,
samples of the package test during this phase showed it waiting in filesystem metadata
operations. To separate that cost from CPU time, the same test harness was built twice with
`CARGO_TARGET_TMPDIR` on different filesystems. Each used separate suite folders for mutations
and wrote a placeholder module only for packages needing one. Times are measured from the
start of the test process, including the shared build.

| Scratch storage, in run order | Formatter mutation test finished | All 65 tests finished |
| --- | ---: | ---: |
| In memory | 21.93 s | 87.97 s |
| On disk | 65.39 s | 89.59 s |
| On disk | 54.96 s | 90.23 s |
| In memory | 24.38 s | 90.76 s |

The formatter finished earlier in both in-memory runs. The full-suite times overlapped.
