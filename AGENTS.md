# Hype

A programming language and its compiler, written in Rust. [`DESIGN.md`](DESIGN.md) is the
language: what it states is decided, and its "Not decided yet" list waits for the user. A
semantic question the document does not answer goes to the user, never into code as a guess.

The compiler is one executable, `hype`, with its own backend and no LLVM. The standard library is
not built into it: it is fetched like any other package.

## Crates

The workspace is a virtual manifest over the flat folder `crates/`, a crate where data crosses in
one direction, each after the crates it uses:

- **`hype_collections`** — typed ids, and the flat tables, maps and interners they index.
- **`hype_source`** — source files, positions in them, and the `Diagnostic` a reader sees.
- **`hype_syntax`** — source text to tokens and to a tree: the lexer and the parser.
- **`hype_sema`** — the program being compiled: its packages, modules and trees, what each
  name in them stands for, each function's body with its types and as the blocks it runs in,
  what is wrong with them, and the interpreter that runs a program with nothing wrong.
- **`hype_target`** — what an executable runs on: an architecture and a system.
- **`hype_link`** — machine code and data, with the places an address goes, to the bytes of
  an executable: one file a format. It knows no `Mir` and no type.
- **`hype_codegen`** — a checked program's blocks to machine code for the linker, and the
  few functions no source file holds: where a program starts, what a panic runs. One folder an
  architecture, and in it one file a system for what those functions ask of it.
- **`hype_driver`** — the `hype` binary: the command line, every file read and written, the
  order the stages run in, and the one module that asks what machine it is on.
- **`hype_corpus`** — test support, a dev-dependency: a folder of cases with the expected
  output beside each, a case split into the files of a package, and the mutations of a case that
  a stage must survive.

Beside them, `library/` holds the standard library, `std`, an ordinary package a program
names among its dependencies, and `editors/` the tree-sitter grammars, the Zed extension and
the VS Code one, with an [`AGENTS.md`](editors/AGENTS.md) of their own.

Decisions:

- **Flat `crates/`, the folder named as the crate**, as matklad's
  [Large Rust Workspaces](https://matklad.github.io/2021/08/22/large-rust-workspaces.html)
  lays them out and rust-analyzer and ruff do. Refused: a tree of folders, whose grouping drifts
  from the dependency graph it cannot state.
- **Every crate is `hype_<stage>`**, as ruff, oxc and rustc prefix theirs, so no name meets a
  crates.io crate's. The binary alone is named `hype`, through its `[[bin]]` target.
- **A stage gets its crate with its first code.** Refused: a crate for each planned stage up front,
  empty code the gate cannot hold to anything.
- **Crates take each other by path through `[workspace.dependencies]`**, and every crate inherits
  `[workspace.package]` and `[lints] workspace = true`.
- **The edges between crates are stated in a test**, `hype_driver`'s
  `each_crate_takes_the_crates_stated`, as rustc's
  [`tidy`](https://github.com/rust-lang/rust/blob/master/src/tools/tidy/src/deps.rs) lists what
  each of its crates may take: Cargo refuses a cycle and nothing else, so a new edge is written
  down before it builds. Inside `hype_sema`, whose passes are one crate, `lib.rs` states the
  order of its modules and `a_module_uses_only_the_modules_before_it` holds it.
- **The target is a crate below every stage**, as rustc's
  [`rustc_target`](https://doc.rust-lang.org/nightly/nightly-rustc/rustc_target/index.html)
  stands apart from its backends: a stage that needs the target takes it without the linker.
  Refused: `Target` in `hype_link`, where the driver and the backend asked the linker what a
  target is.
- **A stage does no I/O: every crate but `hype_driver` and the tests' `hype_corpus` is
  `#![no_std]` over `alloc`**, with `extern crate std` in its tests alone, so a file read, a
  clock or a thread in a stage fails to compile. The driver reads each file and hands over its text, as
  [sans-I/O](https://sans-io.readthedocs.io/) libraries are built, and a stage runs the same in a
  test, in the compiler and wherever the compiler is ported. Refused: `std` with a rule against
  using its I/O, which nothing holds.
- **No unsafe code**: `unsafe_code = "forbid"` in the workspace lints, which no `allow` inside a
  crate lifts. A table that would want it takes the bounds check.

## No dependencies

- **Every line the compiler builds from is in this repository**, besides `core`, `alloc` and `std`,
  which ship with the toolchain. No dependency from crates.io, a git repository or a path outside
  `crates/`, dev and build dependencies included: DESIGN.md asks for an all-in-one compiler whose
  port to Hype is mechanical, and a port carries no foreign code. As the Zig compiler and TCC
  hold none. `hype_driver`'s `lockfile_holds_only_workspace_crates` holds `Cargo.lock` to the
  folders of `crates/`, and CI's `--locked` keeps the lockfile current.
- **Data the compiler needs from a standard is a table in this repository**, written by a script
  beside it and committed, as the grammars' parsers are: `hype_source`'s `width/table.rs` holds
  the cells of each character, which `width/table.py` writes from the files of the Unicode
  Character Database it is handed, under `LICENSE-UNICODE`. The script runs by hand, when the
  table moves to a new Unicode version. Refused: reading the files at build time, a build script
  and a download the gate would wait on.
- **The project writes its own harnesses**, so `~/.agents/rules/rust.md`'s optional `criterion`
  does not apply: a bench times with `std::time` and `core::hint::black_box`, and an expected-output
  test reads and compares its own files, written when the first one needs it. Refused: criterion
  and snapshot crates such as insta.

## Verification

The gate is one chain of cargo aliases from `.cargo/config.toml`, run from the root; CI runs the
same lanes on Linux, macOS and Windows:

```
cargo fmt --all && cargo gate-lint && cargo gate-ship && cargo gate-doc && cargo gate-test && cargo gate-doctest
```

Each reports every error it finds, through `--keep-going` and `--no-fail-fast`. A filtered
`cargo gate-test <name>` sees one edit work and builds the gate's own test shape, so the gate finds
that build fresh. `cargo run --bin hype -- <args>` runs the compiler; `--profile release-dev` runs
it fast.

- **A corpus test compares each case of a folder with the file beside it** and lists every one
  that differs. `HYPE_BLESS=1 cargo gate-test <name>` writes those files anew, to be read in the
  diff, as rustc's UI tests are blessed. `hype_syntax`'s `tests/syntax/` and
  `tests/manifest/` hold a tree, `.ast`, for a case that parses, and for one that does not its
  errors as they print and the tree recovered, `.err`. `hype_sema`'s `tests/check/` holds
  each function's body with its types, `.hir`, for a case with no error, and its errors as they
  print, `.err`, for one with any; its `tests/mir/` holds the blocks each body runs in, `.mir`.
  `hype_driver`'s `tests/run/` holds what a program gives however it runs, `.out`: what it
  prints, what the compiler says of how it ended, and the status. Beside it `tests/interpret/`
  holds what `hype interpret` alone meets, as the bound of its stack, `tests/build/` the
  programs `hype build` refuses, and `tests/target/` what a program gives on each target: its
  build, and where it builds its run in the interpreter, which an executable gives too where
  the machine is that target. A case of these is a package: a line `//- world.map` starts the module of that path, `//- package` the
  manifest, and what stands before the first is `main`, as rust-analyzer's fixtures are split at
  [`//- /path`](https://github.com/rust-lang/rust-analyzer/blob/master/crates/test-fixture/src/lib.rs).
  A line `//- json/package` starts the manifest of a dependency in the folder `json` beside
  them, and `//- json/parse` its module, which a manifest names as `(path: "json")`. The
  repository's `library` is copied beside the cases of `hype_driver`, so one names the standard
  library as `(path: "../library/std")`.
  A manifest names its package `corpus.<case>`, as the one a case without a manifest is given:
  `tests/run/` looks for a case's executable under that name.
- **A `tests/run/` case runs twice, and the two must agree**: in the interpreter, and as the
  executable `hype build` writes. Every machine builds each case for every target,
  `aarch64-linux` and `aarch64-macos`, and holds each file to start as its format does; only a
  machine that is one of them runs it, which in CI are the arm64 Linux lane and the macOS one.
  So a change to one system's code is green on a machine of the other before that code has run
  once: CI's answer is the one that counts.
- **`gate-doctest` is a lane of its own**: `cargo test --tests` leaves doc examples out, and
  `--doc` runs nothing else.
- **CI runs on [`xorza/rust-ci`](https://github.com/xorza/rust-ci)**, pinned by commit; its README
  holds the decisions its callers share. `rust-toolchain.toml` pins the compiler for CI and every
  machine.

## Conventions

- **A manifest follows the Rust style guide's
  [Cargo.toml conventions](https://doc.rust-lang.org/nightly/style-guide/cargo.html)**: keys
  version-sorted in each section, `[package]`'s `name` and `version` first and `description` last,
  sections in the [Cargo reference](https://doc.rust-lang.org/cargo/reference/manifest.html)'s
  order.
- **Decisions live here and in doc comments**, each with its reason and source; a crate that
  gathers its own gets its own `AGENTS.md`. Language decisions live in `DESIGN.md`.
- **`.notes/` holds what is not a lasting decision**: `ISSUES.md` the open issues, `research/` the
  dated facts and measurements a decision cites, and a `proposal-*.md` one piece of work: its
  plan and the reasons for what it decides. As the work lands, a language rule goes to
  `DESIGN.md` and a rule of the compiler here or to a doc comment; the proposal is deleted with
  its last item.
