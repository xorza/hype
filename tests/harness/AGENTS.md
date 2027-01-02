# The harness

The tests of both compilers, in Rust. Each compiler is started as a program, as a user starts it, and is held to the cases of [`tests/`](../AGENTS.md), to the other compiler, and to what reads the files it writes. Nothing here is part of a compiler: `cargo` is needed to test Hype and not to build it. Every `cargo` command runs from this folder.

Decisions:

- **It is in Rust, and apart from both compilers.** So a mistake of the compiler in Hype cannot hide itself in the program that looks for it, and what reads an ELF, a Mach-O, a PE, a DWARF or a PDB file shares no code with what wrote it.
- **It has two builds of the bootstrap in C, one that is tested and one beside `hype`.** The first is TinyCC's in CI on Linux, which has the [reason](../../compiler/c/AGENTS.md#verification), and the `native` one elsewhere, so a machine has that alone. The second, `Compiler::Peer`, is `native`, as `hype` is started from it and held to it thousands of times, for which TinyCC's takes 2.5 times as long. CMake builds each where nothing changed too, and `HYPE_BOOTSTRAP` names one that is there already, for both. The harness needs the `interpret` and `texts` test executables beside it. Keeping them separate leaves the compiler with just `build` and `check`.
  - TinyCC's on a machine too took [a seventh of the gate's processor time](../../docs/research/2027-01-02-gate.md#after-two-changes). The user's choice.
  - Refused: TinyCC's for all, by which the lanes take that much longer; a compiler kept in the repository, whose bytes no diff shows.
- **Thousands of texts are asked of one run of `texts`**, a program the bootstrap's build has beside it.
- **No dependency**, which `the_harness_has_no_dependency` holds.
- **Every program that a test starts goes through `run.rs`, and is killed after ten minutes**, as one that hangs else holds a lane of CI until that ends and names nothing. How it ended, by its status, a signal or that limit, is in what is compared, and `HYPE_BLESS=1` writes a status alone.
- **A test of the language is one function that is given a compiler**, and `of_both!` has it be two tests.
- **What a command line gives is a test of `commands.rs`, and no suite of cases.**
- **As many programs run at a time as the machine has cores**, by the slots of `slots.rs`, whatever the tests ask for, so that none is slowed by a crowd and reaches a limit of time. The builds that start at the bootstrap take none, as what they prove may end the run.
  - Of those that have gigabytes, as a compiler that builds itself, two run at a time. Four of them beside the tests of the workspace had more than the [gate is given](#verification), and take as long two by two, as each uses every core.
- **A folder is taken away by `remove_folder`, which on Windows tries again for up to 2 s**, as [Go's `testing`](https://github.com/golang/go/blob/master/src/testing/testing.go) does, and a lint refuses the standard library's own. Windows lets go of an executable [some 5 ms after its process ended](../../docs/research/2026-12-29-removing-an-executable.md), while no process has it, and tells nobody once it has. The user's choice.
- **What is done side by side goes on where one item panics**, and the test tells of all that did.
- **The `hype` processes that a run starts share one compiler cache, of these tests alone**, so a person's own is never read. `kept.rs` holds what is built and told by it to what a cache of nothing gives. Each case that is run is built with the checked bodies that are kept, and by `--verify` without them, and is the same program.
- **The library is parsed and `std` proven once a run, and each cache of a test's own is given that**, by [`cache.rs`](tests/hype/cache.rs): the files are linked, as a hundred caches take 11 MB each. Else some sixty of them each have `std` proven again, [11 s of the gate](../../docs/research/2027-01-02-gate.md#with-what-an-earlier-run-found). It is proven anew for another target, for tests, with other options, and where a test is about an empty cache.
  - Refused: a second cache that `hype` only reads, as [Gradle](https://docs.gradle.org/current/userguide/dependency_caching.html) has for containers. It is a setting for everyone that saves a person half a second on a new machine.
  - Cost: a test that writes into such a file in place changes it for all. By its checksum it is then a miss, so the gate is slower and not wrong. Such a test takes `Cache::empty`.
- **No unsafe code**: `unsafe_code = "forbid"`, which no `allow` lifts.

## Verification

The gate is one chain of the aliases of `.cargo/config.toml`, and CI runs the same lanes on Linux, macOS and Windows. On Linux on Arm its `gate-test` is of the `native` build of the bootstrap, and TinyCC's has a job of its own:

```sh
cargo fmt --all && cargo gate-lint && cargo gate-doc && cargo gate-all
```

`gate-all` is `gate-test`, `gate-self` and `gate-changed` as one run, by which the last test of a lane shares the machine with the next one ([measured](../../docs/research/2026-12-28-gate.md#one-harness-for-both)). CI has a step or a job for each, so its log tells them apart.

`gate-lint` reads the harness for Linux, Windows and macOS on each of them, for which rustup fetches their standard libraries, as `rust-toolchain.toml` names them.

A filtered `cargo gate-test <name>` sees one edit work and builds the gate's own test shape.

- **On Linux what cargo starts has 60% of the machine's memory and no swap**, with all that it starts, by a scope of systemd that the `runner` of `.cargo/config.toml` asks for, so nobody has to think of it. Past that the kernel kills the program that has the most, as a compiler that loops, and its test fails. The gate has 7.6 GB at the most on 16 processors, of which one `bootstrap-c check` of the whole workspace has 4.
  - Refused: a limit for each program, by which 16 of them have 16 times as much.
  - It has no program that breaks down kept as a file either: that took 3 s where many did at once, which a test with a limit of time took for a program that does not end.
  - Cost: none on macOS and Windows, in CI, or where systemd has no session, and none on what cargo builds.
- **A corpus test compares each case of a folder with the file beside it** and lists every one that differs. `HYPE_BLESS=1 cargo gate-test <name>` writes those files anew, to be read in the diff, as rustc's UI tests are blessed. Without it nothing is written, and of the two compilers the bootstrap alone writes, as both are held to it.
- **A run with `HYPE_BLESS=1` writes all that differs in a suite, or nothing**: nothing where a case gives [a file of another kind](../AGENTS.md) or does not end by itself, or has [a syntax error that its name does not say](../AGENTS.md). It tells of each file that it changed, with its lines before and after, as a wrong text may be of the right kind.
  - Cost: one broken case keeps the others from being written.
- **Each compiler is asked for a build of each `run/` case, which runs**, and the C test interpreter gives what both are held to, from the same check as the C compiler's build. Where a library call needs a real machine, `.interpret` holds the expected refusal on x86-64 Linux so the system call number is fixed. Every executable runs on its own target in CI.
  - Refused: every case for every target on every machine, five times as long.
  - Cost: a mistake in the code for another target is green here, even one that fails the build: CI's answer is the one that counts.
- **A case takes `std` for right**, as [every program does](../../compiler/c/AGENTS.md), and `the_library_is_right` checks it whole for every target.
  - Cost: a case may end as it should beside an error in `std`, which that test tells.
- **`gate-changed` asks both compilers of changed copies of the cases**: that they are parsed and checked alike, that `hype fmt` and `hype lsp` handle them, and that what is accepted does nothing undefined. It is a lane apart, and a job of CI apart on each system but macOS, which has [one for all](../../.github/AGENTS.md). A filter after its name adds tests and takes none away, so one alone is `cargo test --test hype -- --ignored <name>`.
- **A machine tests a quarter of the changed copies, and CI all of them**, by whether `HYPE_COMPILERS` is set. All of them are a third of the processor time of the gate. The quarter goes by the hash of a copy's name, so two runs say the same.
  - Refused: a run by night of copies that nobody tried, which may be red with no change.
  - Cost: a difference may be told by CI alone.
- **`soundness.rs` runs what the bootstrap accepts of changed cases**, by `interpret`, which takes each on its standard input, so none is written to the disk, and which ends with 102 where a program does what no rule gives a meaning. That `hype` accepts the same is what the changed copies of `mutants.rs` hold. The copies are checked 64 as one workspace first, and the interpreter has those alone that nothing is told against, as it reads the library anew for each. A case with `unsafe`, or that reaches the system by more than `Out`, is left out: a change could make it do anything to this machine.
- **`gate-self` holds the compiler in Hype to the bootstrap** and checks its tools and debug output against the shared suites and readers. It is a lane of its own, as it builds that compiler, twice: what it runs is the one that compiler built. Its tests are ignored ones, so a filter goes after its name too: `HYPE_BLESS=1 cargo gate-self formatter` writes `tests/cases/fmt/` and the repository's own code anew.
- **What `gate-self` asks of a case is what the case alone can answer.** The cases with the library that are not built are checked as one workspace; the debug info is read of the compiler itself and of the tour, not of each case; and a case is built for this machine, where it runs, and for one other target, which its name picks, `FOR_EVERY_TARGET`, whose instructions differ most, for all.
  - Refused: every case for every target, which takes the suite past the 30 seconds one may take.
  - Cost: a build that fails for one other target alone may go unseen on this machine.
- **The compiler is built by itself for this machine alone, and in CI for every target.** Each build takes gigabytes, so two run at a time, and the gate waited for them at its end. The user's choice.
  - Refused: one other target in turn, by which two runs of one tree may differ.
  - Cost: what is wrong with the whole compiler for another target alone is told after the push.
- **By default `gate-self` starts at the compiler its last run kept**, in cargo's own folder for what tests write, as what the bootstrap builds is not optimized and is slow to build the next. The bootstrap still builds the first compiler, beside the tests, and that one has to write `examples/tour` and its debug file as the kept one does. The whole chain runs where none is kept, where the kept one does not compile the source, and in CI. One kept of the same sources, by their hashes, is run as it is, so `gate-changed` after `gate-self` builds none.
  - Refused: the whole chain each time, whose end the whole gate waits for.
  - Cost: a mistake of the bootstrap that only the whole compiler shows is told by CI.
- **`HYPE_COMPILERS` names a folder of compilers that are already built, `<target>/hype`, and the tests run the one for this machine**, by which none waits for a build. CI builds the four in one job, `compiler`, and each machine holds them to what its own bootstrap leads to and to what it builds for every target, debug files too.
- **The changed copies that are checked are given by `--stdin`**, so none is written to the disk but one that the compilers differ on, whose path is told.
- **The changed copies of the cases are checked 64 as one workspace, and the programs made at random built eight as one**, as reading the library is most of what one alone costs ([measured](../../docs/research/2026-12-25-self-hosting-by-test.md#with-a-kept-compiler-and-batches)). A workspace the compilers differ on is checked again a member at a time, so what is told is of one. A case whose manifest says more than its name and `unsafe`, or that has several packages, stays alone, and so does a copy whose last line has no end, as no other file can follow it in one text.
- **Each program is a process of its own that ends with its case**, and a compiler takes the library from its cache, [already parsed](../../compiler/hype/driver/AGENTS.md#what-the-compiler-made). The user's choice.
  - Refused: a process that stays for many cases, or forks for each. What crashes in one is then the next one's, and Windows has no fork.
  - Refused: several cases built as one workspace, which saves 8% for 32 of them, as each is still a program to check and to write.
- **A machine does not ask again what an earlier run asked and found right**, while the compilers that it asked, these tests and the case are the same. 41% of the commits with code [leave `hype` as it is](../../docs/research/2027-01-02-gate.md#with-what-an-earlier-run-found), and the gate then takes 46 s in place of 112. So do [Go](https://pkg.go.dev/cmd/go#hdr-Test_packages), [Bazel](https://bazel.build/docs/user-manual#cache-test-results) and [rustc](https://rustc-dev-guide.rust-lang.org/tests/compiletest.html) with a test that passed. CI asks all.
  - Each test that leaves something out says so, and `HYPE_RERUN=1` starts anew: nothing is known, and the shared cache and what was built of the workspace are gone. What it finds is kept for the next run.
  - What is kept is a hash of all that an answer hangs on. Never an answer, and never what was wrong.
  - Cost: what differs from run to run, or by another kernel or libc, is told by CI alone.
- **A case of a suite is known alone, and a test of changed copies as a whole**, by [`Sweep`](tests/hype/sweep.rs), as it counts what it did and holds that to a least number. It hangs on all of the suites, not on those it reads, as a list could leave one out and nobody would see it.
- **Each place names the compilers that it asks**, as most answers of `hype` do not hang on the bootstrap, which changes alone in a tenth of the commits.
  - Cost: where one is asked and not named, CI alone tells that what was right is no longer.
- **Two checks of one suite ask by two questions**, which an assertion holds. In a loop over the targets around one check, a target that is wrong is else right in the next run, by what another one gave.
- **What is about time, memory, the disk, `git` or the system is asked each time**, and so is what reads the packages of the repository, as little but an edit of these leaves them as they are. `hype` itself knows which tests of a package passed.
- **The shared cache and what is built of the workspace for its tests stay from run to run**, in the folder `kept`. To link the tests again took 39 of their 49 s of the processor, for 10 packages of 34 that have a test to run. The cache is held to 1 GB, as each build of the compiler leaves 70 MB.
- **A time of the gate is compared with `HYPE_RERUN=1`**, or where nothing changed before either run, as else the two did not do the same.
- **A case past a limit of a whole program has no changed copies.** Each compiler takes seconds to reach one, and 13 copies of one case were most of the time of all.
  - Cost: a change to such a case is judged by none.
- **Both compilers check the workspace. Only `hype` runs its package tests.**
- **`cargo gate-tools` runs what a machine may lack**: the system's own debuggers, gdb and LLDB on Linux and, on Windows, `dbghelp.dll` and `dbgeng.dll`, of which its debuggers are made, over an executable the compiler in Hype writes, SPIR-V's validator over each shader on Linux, and Metal's compiler on a Mac. CI alone runs all of it: a machine needs none to build the compiler.

## Where the time goes

```sh
HYPE_METRICS=run.tsv cargo gate-all; cargo metrics run.tsv
cargo metrics --against before.tsv run.tsv
```

- **With `HYPE_METRICS=<file>` each program that a test starts adds a line to that file**: when it began, its time and the processor's, the bytes that it read, wrote and gave to the disk, what a compiler tells of itself, the test and the command. `cargo metrics <file>...` sums them up by the kind of command, by test, by stage, and by how many cores were at work. The files of two runs side by side say what a change costs.
- **The system tells of a process that has ended and is not waited for yet**, in [`/proc/<pid>`](https://www.man7.org/linux/man-pages/man5/proc_pid_io.5.html), so nothing unsafe and no dependency is needed. A process counts the children that it waited for.
  - Cost: Linux alone tells more than times, and Ubuntu's 7.0 tells the bytes of one that has ended to root alone.
- **A compiler tells by `--metrics` what each of its stages took**, as rustc its passes by [`-Ztime-passes`](https://rustc-dev-guide.rust-lang.org/profiling.html): the time, the blocks and bytes asked of the heap and the most that it had; then how much the programs were, what was asked of files, and the most memory of the process. The harness adds it to a `build` or a `check` where it means nothing else, and takes the lines away before a test reads what was said.
- **`cargo metrics --against <before> <file>...` tells what differs between two runs**, by the kind of command. The blocks of one check are [the same to one in millions](../../docs/research/2026-12-28-metrics.md) however busy the machine is, and those of a gate to 0.3%, so they are what to compare first.
