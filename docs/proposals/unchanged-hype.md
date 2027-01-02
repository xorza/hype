# An unchanged `hype` is not asked again

Where nothing that `hype` is made of has changed, the gate takes what it found before. It then ends in 46 s in place of 111, and reads 6 GB in place of 30. It comes after [`std` proven once](std-proven-once.md).

## Why

652 of the last 1,580 commits with code leave the compiler, `core` and `std` alone. `hype` is then the same file, byte for byte, and the gate still asks it all of the same questions.

Three things are thrown away at the start of each run:

1. **The shared cache of `hype`**, which knows which package tests passed.
2. **The executables of the package tests**, as the harness deletes its copy of the workspace. To link them again takes 39 of the 49 CPU s that these tests need.
3. **What `hype` answered about each case.** The harness remembers that of the compilers in C alone.

And what is remembered of the C compilers today is told to nobody, and no switch turns it off. That is a fault of its own, mended here.

## What others do

| | What is left out | It says so | All the same |
|---|---|---|---|
| [Go](https://pkg.go.dev/cmd/go#hdr-Test_packages) | a package whose tests passed, by its test binary, flags, files and variables | `(cached)` | `-count=1` |
| [Bazel](https://bazel.build/docs/user-manual#cache-test-results) | a test that passed, by all its inputs | `(cached)` | `--cache_test_results=no` |
| [rustc](https://rustc-dev-guide.rust-lang.org/tests/compiletest.html) | a case that passed, by the times of the compiler, the harness and its files | `ignored, up-to-date` | `--force-rerun` |

All three keep only what passed. Go's tests of its own compiler also [share the real build cache](https://github.com/golang/go/blob/master/src/cmd/go/testdata/script/README) from run to run. This proposal is the same, by content and not by time.

## What it gives

[Tried on the whole gate](../research/2027-01-02-gate.md#with-what-an-earlier-run-found), with `std` proven once:

| | Gate, s | CPU s | Asked to read, GB | To the drive, GB |
|---|---:|---:|---:|---:|
| Without this, nothing changed | 111 | 1,615 | 29.7 | 0.77 |
| Nothing changed | 46 | 540 | 6.1 | 0.5 |
| A package of the library changed | 55 | 587 | 6.2 | 0.5 |
| The harness changed | 116 | 1,691 | | 0.7 |

**After a change of `hype` itself it gives nothing**, as every answer may be another. The gate then takes as long as without this. CI gains nothing either, as it asks everything.

## The final form

```rust
// tests/harness/tests/hype/earlier.rs

/// Whether this run takes what earlier ones left. CI and `HYPE_RERUN=1` take nothing.
pub(crate) fn takes_earlier() -> bool;

/// The folder of that name, with what an earlier run left there, or empty where this one takes nothing.
pub(crate) fn kept_folder(name: &str) -> PathBuf;

// tests/harness/tests/hype/settled.rs

/// The cases that a test asks `asked` about. What is settled hangs on each of these compilers, its tools and these tests.
#[track_caller]
pub(crate) fn cases_of(asked: &[Compiler]) -> SettledCases<'static>;

// tests/harness/tests/hype/sweep.rs

/// A test that asks compilers about changed copies of the cases, known as a whole.
#[must_use]
pub(crate) struct Sweep(Question);

impl Sweep {
    /// `None` where it was right before, which is told. It hangs on what `cases_of` says, and on all of `tests/cases`.
    #[track_caller]
    pub(crate) fn of(asked: &[Compiler]) -> Option<Self>;
    /// Keeps that it was right.
    pub(crate) fn is_right(self);
}

// tests/harness/tests/hype/beside.rs

/// Makes `root` the repository's workspace: writes each file that differs and removes what the repository has not, but for
/// the `build/` of the workspace and of each package.
fn bring_up_to_date(root: &Path);
```

A test that changes copies of the cases then reads:

```rust
fn no_text_of_a_file_ends_the_server() {
    let Some(sweep) = Sweep::of(&[Compiler::InHype]) else { return };
    …
    sweep.is_right();
}
```

Who keeps what, all in the `kept` folder of the harness:

```
kept/
├─ hype-<target>     the compiler, as today
├─ settled           hashes of what was right: cases, sweeps, comparisons
├─ cache/            the shared cache of `hype`, by its own keys
└─ workspace/        the copy whose package tests run, with its `build/`
```

| Asks | Hangs on |
|---|---|
| The suites `syntax`, `hon`, `run`, `target`, `build`, `ir`, `spirv` | `hype` |
| The suites `check` and `mir` | `hype` and the bootstrap, which is asked where an error lies in the library |
| The editor over changed copies, the refactorings, the changed packages built with what is kept | `hype` |
| The changed copies held to the bootstrap, the programs made at random, the manifests | `hype` and the bootstrap |

## Decisions

- **Only what passed is kept, by a hash of all that it hangs on.** The compiler is hashed as the file that runs, so no list of sources can be incomplete.
- **A case of a suite is known alone, a sweep as a whole.** A sweep also counts what it did, and holds that to a least number. With some of its copies left out that count would say nothing.
- **A sweep hangs on all of `tests/cases`, not on the suites it reads.** A list of suites could be wrong and nobody would see it. It costs little: 44 of 557 commits change a case.
- **Each place names the compilers that it asks**, and no one key has them all. 164 of the 557 commits change the bootstrap alone, and most answers of `hype` do not hang on it.
  - Cost: a place that asks one it does not name takes an old answer, which CI alone tells.
- **A case of `run` has its other target by its name**, not by its place among the cases as today. A new case would else move each one after it to another target, and what is settled would be of the one before.
- **The package tests are left to `hype`**, whose cache knows which passed. The harness keeps only the folders. So a change of `library/http` runs the tests of `http` and of what depends on it.
- **The copy of the workspace is brought up to date, not made anew.** A `build/` stays only beside a `package.hon` or the `workspace.hon`, so what was built of a package that is gone goes with it. The other copies are made by the same function, in an empty folder.
- **The shared cache has a limit of 1 GB**, set by `hype cache --limit` once the library is given. One build of the compiler leaves 70 MB there. Its usual limit of 5 GB is for all of a person's programs.
- **What is left out is told**, in a line for each test that leaves something out: `run: 415 of 415 cases were right before, HYPE_RERUN=1 asks again`. That holds for a suite, a sweep, the comparisons of `compared.rs` and the programs of `soundness.rs`, so for the compilers in C too. Today `soundness.rs` alone prints a count, which the test runner hides.
- **`HYPE_RERUN=1` starts all of it anew**: an empty cache, an empty workspace and nothing settled. One word for all, [Gradle's](https://docs.gradle.org/current/userguide/command_line_interface.html), which `hype test --rerun` has too. The compiler that is kept stays, as it is known by its sources and is no answer.
- **A time of the gate is compared with `HYPE_RERUN=1`**, or both runs with nothing changed. The [rule on gate time](../../AGENTS.md#verification) needs two runs that did the same work.
- **Asked each time**: what is about time, memory, the disk, `git` or the system, the compiler that builds itself, and what reads the repository's own packages.
  - The last are some 150 of the 540 CPU s that remain, by the formatter and the check of the workspace. Any change of a `.hype` file would ask them again. 218 of the 557 commits would gain, and those change nothing that the gate is about.

## What it costs

- **An answer that differs from run to run is told by CI alone**, once it was right here. So is a mistake that needs an empty cache, but for the tests that make one.
- **A test that passes by luck stays passed** until `hype`, the harness or a case changes.
- **An update of the system is not seen**: another kernel or libc asks nothing again. `HYPE_RERUN=1` does.
- **Up to 1.2 GB stay on the disk**: 160 MB of the workspace, and 70 of the cache for each build of `hype`, up to its limit.

## The plan

Each batch leaves the gate green, and is timed by the gate with nothing changed.

1. **Told, and a switch.** `takes_earlier`, `HYPE_RERUN`, and the line for what is left out, for what is settled of the compilers in C today. Tests: with nothing taken every case is asked, and the line has the right counts.
2. **Folders that stay.**
   - `kept_folder`, and the shared cache in it with its limit. `give_library` leaves a file that is already there.
   - `bring_up_to_date`, and the copy for the package tests in `kept/workspace`, `tests/hon` with the files that its tests read among it. Its test: a changed file is written, an unchanged one is not, a removed one goes, the `build/` of a package stays, that of a removed package goes, and `compiler/hype/ir/src/build` is source.
3. **`hype` is settled.**
   - `cases_of` and `Sweep` take the compilers that are asked, as the table has them. `ir` and `spirv` call `cases_of` in place of `all_cases`. `fmt` keeps that, as all its cases are formatted together before the first is compared.
   - The other target of a case of `run` by `Mutator::of(name).below(…)`, as the share of the changed copies is picked.
   - Tests: a changed case asks for every sweep again, another compiler among those asked for everything of it and nothing else, and a sweep that failed is not kept.
4. The rules go to the [harness's `AGENTS.md`](../../tests/harness/AGENTS.md), in place of the one that has `hype` asked each time, and this file is deleted.
