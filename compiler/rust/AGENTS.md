# The compiler in Rust

`bootstrap` checks, builds and interprets a package. It is the reference for the
[C bootstrap](../c/AGENTS.md) and for the shared language in Hype. Keep both bootstraps in
agreement, including what they leave out. No tool is added here ([why](../../docs/DESIGN.md#implementation)). The
language is [`DESIGN.md`](../../docs/DESIGN.md)'s. [`ARCHITECTURE.md`](ARCHITECTURE.md) is this compiler:
the forms a program goes through, who owns what, the order the work flows in, and the decisions
behind that shape. Every `cargo` command runs from this folder.

## Crates

The workspace is a virtual manifest over the flat folder `crates/`, a crate where data crosses in
one direction, each after the crates it uses:

- **`collections`** — typed ids, and the flat tables, maps and interners they index.
- **`source`** — source files, positions in them, and the `Diagnostic` a reader sees.
- **`syntax`** — source text to tokens and to a tree: the lexer and the parser.
- **`manifest`** — what a `package.hype` and a `workspace.hype` state, read from their trees.
- **`target`** — what an executable runs on: an architecture and a system.
- **`sema`** — the program being compiled: its packages, modules and trees, what each
  name in them stands for, each function's body with its types and as the blocks it runs in,
  what is wrong with them, and the interpreter that runs a program with nothing wrong.
- **`link`** — machine code and data, with the places an address goes, to the bytes of
  an executable: one file a format. It knows no `Mir` and no type.
- **`codegen`** — a checked program's blocks to machine code for the linker, and the
  few functions no source file holds: where a program starts, what a panic runs. One folder an
  architecture, and in it one file a system for what those functions ask of it.
- **`driver`** — the `bootstrap` binary: the command line, every file read and written, the
  order the stages run in, and the one module that asks what machine it is on.
- **`corpus`** — test support, a dev-dependency: the suites of `tests/`, a folder of cases
  with the expected output beside each, a case split into packages, the mutations of a case
  that a stage must survive, and a reader of the executables written, apart from their writer.

Decisions:

- **Flat `crates/`, the folder named as the crate**, as matklad's
  [Large Rust Workspaces](https://matklad.github.io/2021/08/22/large-rust-workspaces.html)
  lays them out and rust-analyzer and ruff do. Refused: a tree of folders, whose grouping drifts
  from the dependency graph it cannot state.
- **A crate is named for its stage alone, `sema`**, as its package in [`compiler/hype`](../hype) is and as rust-analyzer
  names [its crates](https://github.com/rust-lang/rust-analyzer/tree/master/crates). Refused: the prefix of ruff's and
  rustc's, `hype_sema`, which keeps a name from meeting a crates.io crate's: none is used here. The binary is named
  `bootstrap`, through its `[[bin]]` target, so no two programs are called `hype`.
- **The folder `crates/` stays, though the packages in Hype have none like it.** Refused: the crates beside `Cargo.toml`,
  where `target` would be the folder cargo builds in; a `packages/` in `compiler/hype`, a level that parts nothing.
- **A module has the name of its twin in Hype**, so `comptime_value`, `used_effect` and `effect_uses`, as `comptime`, `effect`
  and `uses` are keywords there.
- **It leaves out of its package each file that holds what the compiler in Hype alone checks**, one of the words `async`
  and `await`, an `extern` with a library's name, a variable of a library, a function that C calls or its type, the `@cases` of a test, a `bench`, an `f16`, told from the
  tokens, and with it the modules in its folder, as rustc's library hid what the last compiler lacked behind
  [`cfg(not(bootstrap))`](https://rustc-dev-guide.rust-lang.org/building/bootstrapping/what-bootstrapping-does.html). So
  `std` is one package. Refused: a package of such files, to which `std` would export how it asks the system; an older
  `std` kept beside, each fix made twice. Cost: what one of them declares is an unknown name to every other file, and
  a struct given by value to a function of the system's library, which no token tells, is an error. The
  parser takes both, so the cases of `tests/syntax/` hold all compilers to one tree.
- **It is held to `core` and `std` alone of the library**, as the compiler in Hype uses no other package of it. It parses the
  others, as it does every file here. Cost: there is no second opinion on the check of `crypto`.
- **It has no `allow_effects`**, and a manifest with one is an error to it: the packages it builds are one workspace, whose members are
  in no list. Refused: the key read and not held to, which would take a program that the language refuses with no word.
- **An `impl` of a trait for `f16` it reads as blank**, as such a one stands in the file of its trait, which the compiler needs. Refused:
  the type in both compilers, for what neither uses; an `impl` that may stand elsewhere, a rule of the language bent for a compiler.
  The files of `core` it leaves out or reads in part it puts whole into the compiler it builds.
- **A stage gets its crate with its first code.** Refused: a crate for each planned stage up front,
  empty code the gate cannot hold to anything.
- **Crates take each other by path through `[workspace.dependencies]`**, and every crate inherits
  `[workspace.package]` and `[lints] workspace = true`.
- **The edges between crates are stated in a test**, `driver`'s
  `each_crate_takes_the_crates_stated`, as rustc's
  [`tidy`](https://github.com/rust-lang/rust/blob/master/src/tools/tidy/src/deps.rs) lists what
  each of its crates may take: Cargo refuses a cycle and nothing else, so a new edge is written
  down before it builds. Inside `sema`, whose passes are one crate, `lib.rs` states the
  order of its modules and `a_module_uses_only_the_modules_before_it` holds it.
- **The target is a crate below every stage**, as rustc's
  [`rustc_target`](https://doc.rust-lang.org/nightly/nightly-rustc/rustc_target/index.html)
  stands apart from its backends: a stage that needs the target takes it without the linker.
  Refused: `Target` in `link`, where the driver and the backend asked the linker what a
  target is.
- **What reads the two manifests is a crate below the check**, as the driver finds the packages of a
  workspace by one and checks nothing, and so does what fetches packages in the compiler in Hype.
  Refused: `sema`, whose program each would take.
- **It has no `run`, no `test` and no formatter, and writes no debug info**: the compiler in Hype has them, and is
  built without. Cost: a program this one builds, the compiler in Hype among them, is debugged by its functions'
  names alone.
- **`build` over a workspace checks each program apart**, so an executable's bytes do not depend on the packages
  beside it. Refused: one program for all, where a type's number does. Cost: a package they share is checked once for
  each.
- **A stage does no I/O: every crate but `driver` and the tests' `corpus` is
  `#![no_std]` over `alloc`**, with `extern crate std` in its tests alone, so a file read, a
  clock or a thread in a stage fails to compile. The driver reads each file and hands over its text, as
  [sans-I/O](https://sans-io.readthedocs.io/) libraries are built, and a stage runs the same in a
  test, in the compiler and wherever the compiler is ported. It leaves out `HashMap` as well, whose
  order changes from run to run, in a compiler that has to write the same bytes. Refused: `std` with
  a list of clippy's [`disallowed-types`](https://doc.rust-lang.org/clippy/lint_configuration.html#disallowed-types),
  which names each and misses the next.
- **No unsafe code**: `unsafe_code = "forbid"` in the workspace lints, which no `allow` inside a
  crate lifts. A table that would want it takes the bounds check.

## No dependencies

- **Every line the compiler builds from is in this repository**, besides `core`, `alloc` and `std`,
  which ship with the toolchain. No dependency from crates.io, a git repository or a path outside
  `crates/`, dev and build dependencies included: DESIGN.md asks for an all-in-one compiler whose
  port to Hype is mechanical, and a port carries no foreign code. As the Zig compiler and TCC
  hold none. `driver`'s `lockfile_holds_only_workspace_crates` holds `Cargo.lock` to the
  folders of `crates/`, and CI's `--locked` keeps the lockfile current.
- **Data the compiler needs from a standard is a table in this repository**, written by a script
  beside it and committed, as the grammars' parsers are: `source`'s `width/table.rs` holds
  the cells of each character, which `width/table.py` writes, with the upper and lower case of `core`, from the files of the Unicode
  Character Database it is handed, under the repository's `LICENSE-UNICODE`. The script runs by hand, when the
  table moves to a new Unicode version. Refused: reading the files at build time, a build script
  and a download the gate would wait on.
- **The project writes its own harnesses**, for benches and for expected output. Refused: criterion, and snapshot crates
  such as insta.

## Verification

The gate is one chain of cargo aliases from `.cargo/config.toml`, run from this folder; CI runs the
same lanes on Linux, macOS and Windows:

```
cargo fmt --all && cargo gate-lint && cargo gate-ship && cargo gate-doc && cargo gate-test && cargo gate-doctest && cargo gate-self
```

Each reports every error it finds, through `--keep-going` and `--no-fail-fast`. A filtered
`cargo gate-test <name>` sees one edit work and builds the gate's own test shape, so the gate finds
that build fresh. `cargo run --bin bootstrap -- <args>` runs the compiler; `--profile release-dev` runs
it fast.

- **A corpus test compares each case of a folder with the file beside it** and lists every one
  that differs. `HYPE_BLESS=1 cargo gate-test <name>` writes those files anew, to be read in the
  diff, as rustc's UI tests are blessed. The folders are the suites of [`tests/`](../../tests), whose
  [`AGENTS.md`](../../tests/AGENTS.md) says what each holds; `corpus`'s `Suite` names them.
- **A `tests/run/` case runs twice, and the two must agree**: in the interpreter, and as the
  executable `build` writes, started by the test itself. A machine does both for its own target, and in
  CI each of the four has one. Refused: every case for every target on every machine, five times
  as long, as the library is checked again in every run. Cost: a mistake in the code for
  another target is green here, even one that fails the build: CI's answer is the one that counts.
- **`run` may take longer than the second a test has**, as each case checks the whole library again.
  Refused: a check of the functions that a program reaches alone, by which an error in the rest of a package is not told, in both compilers.
- **`gate-doctest` is a lane of its own**: `cargo test --tests` leaves doc examples out, and
  `--doc` runs nothing else.
- **`gate-self` holds the compiler in Hype to this one**, and what that one alone has, its formatter and its
  debug info, to the suites and to readers of `corpus`. It is a lane of its own, as it builds that
  compiler, twice: what it runs is the one that compiler built. Its tests are ignored ones, so a
  filter goes after its name too: `HYPE_BLESS=1 cargo gate-self formatter` writes `tests/fmt/` and the
  repository's own code anew.
- **What `gate-self` asks of a case is what the case alone can answer**, as the library is checked again in every
  run, which is most of what one costs. The cases with the library are checked as one workspace; the debug info is
  read of the compiler itself and of the tour, not of each case; and a case is built for this machine, where it runs, and
  for one other target in turn, the compiler itself for all. Refused: every case for every target, which takes the suite
  past the 30 seconds one may take. Cost: a build that fails for one other target alone may go unseen on this machine.
- **CI builds `hype` independently through C and Rust.** The [two runs](../c/AGENTS.md#verification)
  use `HYPE_TEST_BOOTSTRAP` to run the driver tests with C and `HYPE_BOOTSTRAP_C` to start
  `gate-self` at C. The latter checks the resulting executable against the Rust build and compares
  both bootstraps and Hype on shared cases, including changed and randomly generated programs.
- **By default `gate-self` starts at the compiler its last run kept**, in cargo's own folder for what tests
  write, as what the compiler in Rust builds is not optimized and is slow to build the next. The build that starts at
  the compiler in Rust still runs, beside the tests, and has to give the same bytes; it is also what the tests run where
  none is kept, or where the kept one does not compile the source. Refused: a kept one in the repository, whose bytes no
  diff shows.
- **The changed copies of the cases are checked 64 as one workspace, and the programs made at random built eight as
  one**, as reading `core` and checking `std` are most of what one alone costs
  ([measured](../../docs/research/2026-12-25-self-hosting-by-test.md#with-a-kept-compiler-and-batches)). A workspace
  the compilers differ on is checked again a member at a time, so what is told is of one. A case whose manifest says more
  than its name and `unsafe`, or that has several packages, stays alone.
- **The tests of the repository's packages run by the compiler in Hype, as one workspace.** Refused: a member at a time,
  side by side, which takes as long, as three of the members each check most of the compiler
  ([measured](../../docs/research/2026-12-22-child-processes.md#the-repositorys-tests-by-the-compiler-in-hype)).
- **`cargo gate-debug` runs the system's own debuggers**, gdb and LLDB on Linux and, on Windows, `dbghelp.dll` and `dbgeng.dll`, of which
  its debuggers are made, over an executable the compiler in Hype writes, and CI alone runs it: a machine needs none to build the compiler.

## Conventions

- **A manifest follows the Rust style guide's
  [Cargo.toml conventions](https://doc.rust-lang.org/nightly/style-guide/cargo.html)**: keys
  version-sorted in each section, `[package]`'s `name` and `version` first and `description` last,
  sections in the [Cargo reference](https://doc.rust-lang.org/cargo/reference/manifest.html)'s
  order.
- **A crate gets an `AGENTS.md` as it gathers decisions of its own.**
