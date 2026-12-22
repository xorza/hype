# Tests

The cases every compiler of Hype is held to: the one in Rust, and the ones to come, a compiler in
Hype and a small trusted one in C. They belong to no crate. A folder is a suite, a case a `.hype`
file in it, and what the case gives stands beside it, in a file whose extension says what is
promised.

- **`syntax/`** and **`manifest/`** — a source file or a manifest alone: its tree, `.ast`, or, where
  it does not parse, its errors as they print and the tree recovered, `.err`.
- **`fmt/`** — source files and manifests, and what `hype fmt` makes of them, `.fmt`.
- **`check/`** — a package checked: each body with its types, `.hir`, or its errors, `.err`; a
  package with warnings alone has both, the warnings in `.err`.
- **`mir/`** — the blocks each body of a package runs in, `.mir`.
- **`run/`** — a program that compiles, and what it gives however it runs, `.out`: what it prints,
  what is said of how it ended, and the status.
- **`target/`** — a program whose result is its target's, a part of the `.out` for each.
- **`build/`** — a program that is no executable, and what `hype build` says of it, `.out`.
- **`interpret/`** — what `hype interpret` alone meets, as the bound of its stack, `.out`, for
  `aarch64-linux`, whose system calls' numbers a case holds.
- **`packages/`** — whole packages as they lie on a disk, which a test names one by one.

A case of the suites from `check/` on is a package, and one of `fmt/` is split as one. A line `//- world.map` starts the module of that
path, `//- package` the manifest, and what stands before the first is `main`, as rust-analyzer's
fixtures are split at
[`//- /path`](https://github.com/rust-lang/rust-analyzer/blob/master/crates/test-fixture/src/lib.rs).
A line `//- json/package` starts the manifest of a dependency in the folder `json`, and
`//- json/parse` its module, which a manifest names as `(path: "json")`. The repository's `library`
is copied beside a program's package, so one names the standard library as
`(path: "../library/std")`. A package with no manifest is named `corpus.<case>`, a dependency
`corpus.<folder>`, and a manifest of a program names it so too: its executable is looked for under
that name.

Decisions:

- **The extension says who must match a file.** `.out` is the language's: each compiler that builds
  the program gives it. `.err` is the one text of an error or a warning, the same from the compiler in Rust and
  the one in Hype, and no part of what the C one promises, which takes programs already checked.
  `.ast`, `.hir` and `.mir` are this compiler's own forms, which the one in Hype gives while it is a
  port, stage by stage.
- **The C compiler is held to `run/` and `target/` alone**: it is there to build the compiler in Hype
  from its source, whose result is compared with the usual build byte for byte, as
  [diverse double-compiling](https://arxiv.org/abs/1004.5534) asks of a trusted compiler.
- **One folder at the root, a suite a stage**, as rustc keeps
  [its suites](https://rustc-dev-guide.rust-lang.org/tests/compiletest) in `tests/`. Refused: a
  folder of the crate that runs them, which another compiler cannot reach for; and `language/`
  beside `compiler/`, which parts a case from one of the files beside it.
