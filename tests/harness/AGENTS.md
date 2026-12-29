# The harness

The tests of both compilers, in Rust. Each compiler is started as a program, as a user starts it, and is held to the
cases of [`tests/`](../AGENTS.md), to the other compiler, and to what reads the files it writes. Nothing here is part of
a compiler: `cargo` is needed to test Hype and not to build it. Every `cargo` command runs from this folder.

- **`src/`** — a folder of cases with the expected output beside each, a case split into packages, the changes made to
  a case, what a run cost, and readers of the executables and the debug info that are written.
- **`tests/hype/`** — the compilers under test, a module for what is asked of them: `suites.rs` the folders of cases, `of_c.rs` what the compiler in C alone is held to, `changed/`
  changed copies of these, `images.rs` what is in an executable, `kept.rs` what the compiler keeps from one run to the next, `commands.rs` command lines, packages and workspaces, `processes.rs` what
  a program asks of the system, `limits.rs` what is long or deep, and a module for each tool. `beside.rs` and
  `compared.rs` are what they share.

Decisions:

- **It is in Rust, and apart from both compilers.** So a mistake of the compiler in Hype cannot hide itself in the program
  that looks for it, and what reads an ELF, a Mach-O, a PE, a DWARF or a PDB file shares no code with what wrote it.
  Refused, for now: the harness in Hype, whose first test would be that it compiles.
- **It has two builds of the bootstrap in C, one that is tested and one beside `hype`.** The first is TinyCC's on Linux, which has the [reason](../../compiler/c/AGENTS.md#verification), and the `native` one elsewhere. The second, `Compiler::Peer`, is `native`, as `hype` is started from it and held to it thousands of times,
  for which TinyCC's takes 2.5 times as long. CMake builds both where nothing changed too, and `HYPE_BOOTSTRAP` names one that is there already, for both. Refused: one build for all, by which either the lanes take that much longer or TinyCC's is tested by CI alone.
  The harness needs the `interpret` and `texts` test executables beside it. Keeping them separate leaves the
  compiler with just `build` and `check`. Refused: a compiler kept in the repository, whose bytes no diff shows.
- **Thousands of texts are asked of one run of `texts`**, a program the bootstrap's build has beside it. Refused: a run for each,
  most of whose time is the start of a process on Windows; a second parser here.
- **No dependency**, which `the_harness_has_no_dependency` holds. Refused: criterion, and snapshot crates such as insta.
- **Every program that a test starts goes through `run.rs`, and is killed after ten minutes**, as one that hangs else holds a lane of CI until
  that ends and names nothing. How it ended, by its status, a signal or that limit, is in what is compared, and `HYPE_BLESS=1` writes a status alone.
- **A test of the language is one function that is given a compiler**, and `of_both!` has it be two tests. Refused: a file for each
  compiler, by which `hype` is not asked what the bootstrap is.
- **What a command line gives is a test of `commands.rs`, and no suite of cases.** Refused: a form of case with steps, a language of its own
  for some forty tests.
- **As many programs run at a time as the machine has cores**, by the slots of `slots.rs`, whatever the tests ask for, so that none is slowed by a crowd and reaches a limit of time. The build that starts at the bootstrap takes none, as the whole run waits for it.
- **A folder is taken away by `remove_folder`, which on Windows tries again for up to 2 s**, as [Go's `testing`](https://github.com/golang/go/blob/master/src/testing/testing.go) does, and a lint refuses the standard library's own. Windows lets go of an executable [some 5 ms after its process ended](../../docs/research/2026-12-29-removing-an-executable.md), while no process has it, and tells nobody once it has. The user's choice. Refused: an error at once, by which such a refusal fails a run. Cost: what really holds a file is told 2 s later.
- **What is done side by side goes on where one item panics**, and the test tells of all that did.
- **The `hype` processes that a run starts share one compiler cache, which is empty as it starts**, so a person's own is never read, and `std` is found right once for the
  many cases that name it. `kept.rs` holds what is built and told by it to what a cache of nothing gives. Each case that is run is built with the checked bodies that are kept, and by
  `--verify` without them, and is the same program.
- **No unsafe code**: `unsafe_code = "forbid"`, which no `allow` lifts.

## Verification

The gate is one chain of the aliases of `.cargo/config.toml`, and CI runs the same lanes on Linux, macOS and Windows:

```sh
cargo fmt --all && cargo gate-lint && cargo gate-doc && cargo gate-all
```

`gate-all` is `gate-test`, `gate-self` and `gate-changed` as one run, by which the last test of a lane shares the machine with the next one
([measured](../../docs/research/2026-12-28-gate.md#one-harness-for-both)). CI has a step or a job for each, so its log tells them apart.

`gate-lint` reads the harness for Linux, Windows and macOS on each of them, for which rustup fetches their standard libraries, as `rust-toolchain.toml` names them. Before, a mistake in what is for Windows alone was told by CI.

A filtered `cargo gate-test <name>` sees one edit work and builds the gate's own test shape.

- **A corpus test compares each case of a folder with the file beside it** and lists every one that differs.
  `HYPE_BLESS=1 cargo gate-test <name>` writes those files anew, to be read in the diff, as rustc's UI tests are blessed.
  The bootstrap writes what both compilers are held to.
- **Each compiler is asked for a build of each `run/` case, which runs**, and the C test interpreter gives what both are held to, from the same check as the C compiler's build. Where a library call needs
  a real machine, `.interpret` holds the expected refusal on x86-64 Linux so the system call number is fixed. Every executable runs on its own target in CI. Refused:
  every case for every target on every machine, five times as long. Cost: a
  mistake in the code for another target is green here, even one that fails the build: CI's answer is the one that counts.
- **A case takes `std` for right**, the C compiler by [`--proven`](../../compiler/c/AGENTS.md) and `hype` by its cache, as a check of it whole was most of what a case costs: 436 s of processor time for the builds of `run/`, and 117 without. `the_library_is_right` checks it whole for every target, and command lines are asked without the option.
  Refused: the whole check in every case, which finds the same error a thousand times. Cost: a case may end as it should beside an error in `std`, which that test tells.
- **`gate-changed` asks both compilers of changed copies of the cases**: that they are parsed and checked alike, that `hype fmt` and `hype lsp` handle them, and that what is accepted does nothing undefined. It is a lane apart, as it is
  most of the work of these tests, and a job of CI apart on each system but macOS, which has [one for all](../../AGENTS.md#verification). A filter after its name adds tests and takes none away, so one alone is `cargo test --test hype -- --ignored <name>`.
- **`soundness.rs` runs what the bootstrap accepts of changed cases**, by `interpret`, which takes each on its standard input, so none is written to the disk, and which ends with 102 where a program does what no rule gives a meaning. That `hype` accepts the same is what the changed copies of
  `mutants.rs` hold. A case with `unsafe`, or that reaches the system by more than `Out`, is left out: a change could make it do anything to this machine.
- **`gate-self` holds the compiler in Hype to the bootstrap** and checks its tools and debug output against the shared suites and readers. It is a lane of its own, as it builds that compiler, twice: what it
  runs is the one that compiler built. Its tests are ignored ones, so a filter goes after its name too:
  `HYPE_BLESS=1 cargo gate-self formatter` writes `tests/cases/fmt/` and the repository's own code anew.
- **What `gate-self` asks of a case is what the case alone can answer.** The cases with the library that are not built are checked as one workspace; the debug info is read of the compiler
  itself and of the tour, not of each case; and a case is built for this machine, where it runs, and for one other target in
  turn, the compiler itself and `FOR_EVERY_TARGET`, whose instructions differ most, for all. Refused: every case for every target, which takes the suite past the 30 seconds one may
  take. Cost: a build that fails for one other target alone may go unseen on this machine.
- **By default `gate-self` starts at the compiler its last run kept**, in cargo's own folder for what tests write, as what the
  bootstrap builds is not optimized and is slow to build the next. The build that starts at the bootstrap still runs, beside
  the tests, and has to give the same bytes; it is also what the tests run where none is kept, or where the kept one does not
  compile the source. One kept of the same sources, by their hashes, is run as it is, so `gate-changed` after `gate-self` builds none. It still has to be what the bootstrap leads to and what it builds itself.
  Refused: the times of the files, which a checkout sets anew.
- **`HYPE_COMPILERS` names a folder of compilers that are already built, `<target>/hype`, and the tests run the one for this machine**, by which none waits for a build. CI builds the four in one job, `compiler`, and each machine holds them to
  what its own bootstrap leads to and to what it builds for every target, debug files too. So all the machines are held to one another. Refused: a job that compares what each of them uploads, which names no test.
- **The changed copies that are checked are given by `--stdin`**, so none is written to the disk but one that the compilers differ on, whose path is told.
- **The changed copies of the cases are checked 64 as one workspace, and the programs made at random built eight as one**, as
  reading `core` and checking `std` are most of what one alone costs
  ([measured](../../docs/research/2026-12-25-self-hosting-by-test.md#with-a-kept-compiler-and-batches)). A workspace the
  compilers differ on is checked again a member at a time, so what is told is of one. A case whose manifest says more than its
  name and `unsafe`, or that has several packages, stays alone, and so does a copy whose last line has no end, as no other file can follow it in one text.
- **A case past a limit of a whole program has no changed copies.** Each compiler takes seconds to reach one, and 13 copies of one case were most of the time of all. Cost: a change to such a case is judged by none.
- **Both compilers check the workspace. Only `hype` runs its package tests.** Refused: a member at a time, side
  by side, which takes as long, as three of the members each check most of the compiler
  ([measured](../../docs/research/2026-12-22-child-processes.md#the-repositorys-tests-by-the-compiler-in-hype)).
- **`cargo gate-debug` runs the system's own debuggers**, gdb and LLDB on Linux and, on Windows, `dbghelp.dll` and
  `dbgeng.dll`, of which its debuggers are made, over an executable the compiler in Hype writes, and CI alone runs it: a
  machine needs none to build the compiler.

## Where the time goes

```sh
HYPE_METRICS=run.tsv cargo gate-all; cargo metrics run.tsv
cargo metrics --against before.tsv run.tsv
```

- **With `HYPE_METRICS=<file>` each program that a test starts adds a line to that file**: when it began, its time and the processor's, the bytes that it read, wrote and gave to the disk, what a compiler tells of itself, the test and the command. `cargo metrics <file>...` sums them up by the kind of command, by test,
  by stage, and by how many cores were at work. The files of two runs side by side say what a change costs. Refused: a time for each test, as libtest has, which does not say which program took it.
- **The system tells of a process that has ended and is not waited for yet**, in [`/proc/<pid>`](https://www.man7.org/linux/man-pages/man5/proc_pid_io.5.html), so nothing unsafe and no dependency is needed. A process counts the children that it waited for. Cost: Linux alone tells more than times, and Ubuntu's 7.0 tells the bytes of one that has ended to root alone.
- **A compiler tells by `--metrics` what each of its stages took**, as rustc its passes by [`-Ztime-passes`](https://rustc-dev-guide.rust-lang.org/profiling.html): the time, the blocks and bytes asked of the heap and the most that it had; then how much the programs were, what was asked of
  files, and the most memory of the process. Nothing outside can. The harness adds it to a `build` or a `check` where it means nothing else, and takes the lines away before a test reads what was said.
- **`cargo metrics --against <before> <file>...` tells what differs between two runs**, by the kind of command. The blocks of one check are [the same to one in millions](../../docs/research/2026-12-28-metrics.md) however busy the machine is, and those of a gate to 0.3%, so they are what to compare first.
  Refused: a bound for them that the gate holds, which each change of the compiler would move.
