# Hyperion

A programming language and its compiler, written in Rust. [`DESIGN.md`](DESIGN.md) is the
language: what it states is decided, and its "Not decided yet" list waits for the user. A
semantic question the document does not answer goes to the user, never into code as a guess.

The compiler is one executable, `hype`, with its own backend and no LLVM. The standard library is
not built into it: it is fetched like any other package.

## Crates

The workspace is a virtual manifest over the flat folder `crates/`, one crate a compiler stage,
each after the crates it uses:

- **`hyperion_driver`** — the `hype` binary: the command line, and the order the stages run in.

Decisions:

- **Flat `crates/`, the folder named as the crate**, as matklad's
  [Large Rust Workspaces](https://matklad.github.io/2021/08/22/large-rust-workspaces.html)
  lays them out and rust-analyzer and ruff do. Refused: a tree of folders, whose grouping drifts
  from the dependency graph it cannot state.
- **Every crate is `hyperion_<stage>`**, as ruff, oxc and rustc prefix theirs, so no name meets a
  crates.io crate's. The binary alone is named `hype`, through its `[[bin]]` target.
- **A stage gets its crate with its first code.** Refused: a crate for each planned stage up front,
  empty code the gate cannot hold to anything.
- **Crates take each other by path through `[workspace.dependencies]`**, and every crate inherits
  `[workspace.package]` and `[lints] workspace = true`.

## No dependencies

- **Every line the compiler builds from is in this repository**, besides `core`, `alloc` and `std`,
  which ship with the toolchain. No dependency from crates.io, a git repository or a path outside
  `crates/`, dev and build dependencies included: DESIGN.md asks for an all-in-one compiler whose
  port to Hyperion is mechanical, and a port carries no foreign code. As the Zig compiler and TCC
  hold none. `hyperion_driver`'s `lockfile_holds_only_workspace_crates` holds `Cargo.lock` to the
  folders of `crates/`, and CI's `--locked` keeps the lockfile current.
- **The project writes its own harnesses**, so `~/.agents/rules/rust.md`'s optional `criterion`
  does not apply: a bench times with `std::time` and `core::hint::black_box`, and an expected-output
  test reads and compares its own files, written when the first one needs it. Refused: criterion
  and snapshot crates such as insta.

## Verification

The gate is one chain of cargo aliases from `.cargo/config.toml`, run from the root; CI runs the
same lanes on Linux, macOS and Windows:

```
cargo fmt --all && cargo gate-lint && cargo gate-ship && cargo gate-doc && cargo gate-test
```

Each reports every error it finds, through `--keep-going` and `--no-fail-fast`. A filtered
`cargo gate-test <name>` sees one edit work and builds the gate's own test shape, so the gate finds
that build fresh. `cargo run --bin hype -- <args>` runs the compiler; `--profile release-dev` runs
it fast.

- **`gate-doctest` joins the chain with the first library crate**, as `test --workspace --doc
  --no-fail-fast --all-features`, beside a CI step: `cargo test --doc` refuses a workspace with no
  library.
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
- **`.notes/` holds what is not a decision**: `ISSUES.md` the open issues, `research/` the dated
  facts and measurements a decision cites.
