# The compiler in Hype

One of the two compilers of Hype. What a program may write is
[`DESIGN.md`](../../docs/DESIGN.md)'s. [`ARCHITECTURE.md`](ARCHITECTURE.md) is this compiler: the forms a program goes
through, who owns what, the order the work flows in, and the decisions behind that shape.

## Packages

A folder is a package, one where data crosses in one direction, each after the ones it uses:

- **`collections`** — typed ids, and the flat tables, maps and interners they index.
- **`source`** — source files, positions in them, and the `Diagnostic` a reader sees.
- **`target`** — what an executable runs on: an architecture and a system.
- **[`syntax`](syntax/AGENTS.md)** — source text to tokens and to a tree: the lexer and the parser.
- **`manifest`** — what a `package.hon` and a `workspace.hon` state, and which release of a package is taken.
- **[`packages`](packages/AGENTS.md)** — which files a build has, the graph of its packages, what is fetched from a repository, and what is kept.
- **[`fmt`](fmt/AGENTS.md)** — a tree to its one text.
- **[`link`](link/AGENTS.md)** — machine code and data, with the places an address goes, to the bytes of an executable and
  of its debug info. It knows no `Mir`.
- **[`sema`](sema/AGENTS.md)** — the program being compiled: its packages, modules and trees, what each name in them stands
  for, each function's body with its types and as the blocks it runs in, what is wrong with them, and the interpreter of
  comptime.
- **[`ir`](ir/AGENTS.md)** — a function's blocks to a form in SSA, and the steps that make it do less.
- **[`codegen`](codegen/AGENTS.md)** — that form to machine code, and the few functions no source file holds.
- **[`testing`](testing/AGENTS.md)** — the executables of tests and benches run, and what is told of them.
- **[`ide`](ide/AGENTS.md)** and **[`lsp`](lsp/AGENTS.md)** — an editor's questions answered in names and places, and the
  protocol they are asked by.
- **[`driver`](driver/AGENTS.md)** — the command line, and the order the stages run in. It is
  named `hype.compiler` and its executable `hype`, the others `hype.<folder>`. Refused: the name `hype.hype`, which says little.

Decisions:

- **A package is named for its stage, a folder each**, as rust-analyzer
  [lays out its crates](https://matklad.github.io/2021/08/22/large-rust-workspaces.html). Refused: a tree of folders, whose
  grouping drifts from the graph it cannot state; fewer, larger packages; `sema` in parts, as computing
  a value that a type names checks and runs functions.
- **The target is a package below every stage**, as rustc's
  [`rustc_target`](https://doc.rust-lang.org/nightly/nightly-rustc/rustc_target/index.html) stands apart from its backends: a
  stage that needs the target takes it without the linker.
- **What reads the two manifests, and what finds and fetches packages, are packages below the check**, as neither checks anything. So rust-analyzer learns of a project in a crate of its own,
  [`project-model`](https://rust-analyzer.github.io/book/contributing/architecture.html). Refused: both as folders of `driver`, whose edges only a test would hold.
- **A manifest is read by its syntax tree and not by `hype.serial`**, over the fields of the structs of [`files.hype`](manifest/src/files.hype), as all that is wrong in one is told at once, each at its place. Refused: `hype.serial`, which stops at the first error.
- **The ending of a file says which grammar it has**, `.hon` that of a value, and any other that of code, for each command and the server. Refused: an option, which who runs a command may get wrong.
- **What several stages share is `collections`, and there is no other package for common code.** Refused: `sema.value` with `syntax.number_type` below both, by which `ir` and `codegen` would
  need `sema` and `syntax` all the same; `sema` in two, as 222 of its 256 modules are one cycle.
- **A stage does no I/O**: `packages` reads each file and the driver hands over its text, as [sans-I/O](https://sans-io.readthedocs.io/)
  libraries are built, so a stage runs the same in a test, in the compiler and in the server.
- **Data the compiler needs from a standard is a table in this repository**, written by a script beside it and committed, as the
  grammars' parsers are: `library/scripts/unicode.py` writes the cells of each character, for the bootstrap too, and the upper
  and lower case of `core`, from the files of the Unicode Character Database it is handed. It runs by hand, when the table moves
  to a new Unicode version. Refused: the files read as the compiler is built, a download each build would wait on.
- **It has a SHA-256 of its own**, `collections.sha256`, beside the one of `hype.crypto`, so it depends on no library but `core` and
  `std`. Refused: `hype.crypto`, a hundred times the code in each step of the bootstrap. Cost: two implementations, each held to the published examples.
- **A diagnostic is laid out for a `Page`**: its colors and its width, which the driver asks of the terminal, so a long line is cut before the terminal breaks it and moves the carets. Where the standard
  error is a file, as for whatever reads what is wrong, it has no color and lines of up to 140 cells, just as the bootstrap's.
- **`build` over a workspace checks each program apart**, so an executable's bytes do not depend on the packages beside it.
  Refused: one program for all, where a type's number does. Cost: a package they share is checked once for each.
- **A module's path does not repeat its package's name**: `link.macho` is `src/macho.hype` of `link`. What would have the
  package's own name is named for what it holds: `codegen.compile`, `fmt.format_tree`, `manifest.package`,
  `target.platform`.
- **The edges need no test here**: each manifest states them, and a package that names another without it does not
  check. Cost: an edge added to a manifest is seen by review alone.
- **The nodes of a tree are stored and printed by reflection**: `node.hype`'s `Field` goes through
  `Self.variants` and `v.fields` to store a node, read it back and print it. Refused: a generated file, a
  second source of the node list.
- **It is held to the [bootstrap](../c/AGENTS.md) by what each prints**, in `cargo gate-self` and `cargo gate-changed`: the tree of a file, by
  `hype syntax` and the C test tool `texts`, and a package's errors with its `Hir` or its `Mir`, by `check --dump hir` and
  `check --dump mir` of both, which no help names, nor `--stdin`, by which a changed copy is given and not written. On every case of the suites, the packages of the
  repository, this one among them, and changed copies of the cases. Refused: the expected files alone, which say
  nothing of a program with no case. Change both implementations and their shared cases together, as [`DESIGN.md`](../../docs/DESIGN.md#implementation) requires.
- **Of a changed copy that is refused, the two tell the same errors, each at the same place and in the same words.** Refused: the
  verdict alone, or the first error, by which a message that no case has is held by nothing, and one that only follows from another goes
  unseen. Cost: what each goes on to say past an error is made in both.
- **An executable is held to what its case prints**, the `.out` the bootstrap's gives, and to a check of its
  own registers, `build --verify`, which no help names.
- **Programs made at random do the same built by both**, of fixed seeds, each also with functions that wait, as
  [Csmith](https://github.com/csmith-project/csmith) finds wrong code by comparing compilers: a function that is well formed may still have
  lost a store, which `--verify` does not see. Refused: seeds that change with each run, by which a gate fails for what the
  change did not do.
- **Passing structs by value is held to a C compiler**, by calls made at random both ways, each side reading every field. On Windows, whose machine has
  no `cc`, it is `rustc`, which passes a `#[repr(C)]` struct by the same rules.
- **The interpreter is comptime's alone here.** A call of an external function ends the run. The C test tool `interpret`
  answers those calls to test the backend.
- **Only `build` and `check` are shared with the C compiler.** `hype` owns [fetching](packages/AGENTS.md),
  [formatting](fmt/AGENTS.md), [debug information](link/AGENTS.md), [testing and benchmarking](testing/AGENTS.md),
  the [language server](lsp/AGENTS.md), compiler caches and backend optimization. See [Implementation](../../docs/DESIGN.md#implementation).
- **`fmt --stdin` tells a manifest from a module by what parses.** A text of comments alone is both, and is written
  alike. Where neither parses, the errors are of the one that got further, a module's where they are even, and name
  `<stdin>`. Refused: an option for it, or a file's name, which an editor would have to pass.
- **An argument that is not UTF-8 is an error**, as `Env.args` has it.
- **Resize a scratch table whose entries are all written before use or cleared on last use.** [The list](../../library/core/src/vec.hype) initializes only a new tail.
  [Filling the entire table](../../docs/research/2026-12-29-compiler-passes.md#scratch-tables) pays for two writes where one suffices. Counts and flags that depend on an initial value still need it.
- **Machine code is written by several threads**: a function's is made from the checked program, and
  names what it reaches by what that is, not by its number in the executable. The functions join the object in the
  order they were first named, so the bytes do not depend on how the threads ran. Files are parsed by several too, as a tree is
  made of its text alone, and join the program [in their order](../../docs/research/2026-12-22-compiler-in-hype-measured.md#files-parsed-by-several-threads).
  Refused: threads in the check of bodies, where each adds types and instances the next one reads. The gain, from
  before the backend optimized, is [measured](../../docs/research/2026-12-22-compiler-in-hype-measured.md).
- **It builds itself, and the gate holds what it gives to be the same bytes again**, as
  [GCC](https://gcc.gnu.org/install/build.html) compares its stages. The one the bootstrap builds is run once, for that:
  its code is not optimized, and takes several times as long.
- **The bootstrap builds the first one, always**, so no binary is kept in the repository, where Zig keeps one.
- **What the language refuses is written another way here**, and what it lacks goes to the user: no rule is
  added for the compiler's own sake.
