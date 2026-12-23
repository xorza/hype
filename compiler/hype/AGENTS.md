# The compiler in Hype

From the text of a package to every error in it, to its executable and to its text in the one style:
`check` reports what the reference's does, `build` writes what its `build` does with debug info beside it, and `run`,
`test` and `fmt` are here alone. What a program may write is
`DESIGN.md`'s, how it is parsed is [`syntax`](../rust/crates/syntax/AGENTS.md)'s, how it is checked
[`sema`](../rust/crates/sema/AGENTS.md)'s, and the files its code is written to
[`codegen`](../rust/crates/codegen/AGENTS.md)'s.

- **The design is the Rust compiler's**: the same modules, the same flat columns, the same names, so a change
  is carried from one to the other by reading. Refused: a design of its own, where a different result has two
  possible causes.
- **It is eleven packages, the crates of the one in Rust by name and by edge, and `ir`**, which the
  optimizing backend has here alone, each a folder here, as `crates/` is
  flat. `driver` keeps the name `hype.compiler`, and names its executable `hype`; the others are `hype.<folder>`.
  Refused: the name `hype.hype`, which says little.
  Refused: fewer, larger packages, which the crates would not match; `sema` in parts, as its modules use each
  other in a ring.
- **A module's path does not repeat its package's name**: `link.macho` is `src/macho.hype` of `link`. What would have the
  package's own name is named for what it holds: `codegen.compile`, `fmt.format_tree`, `manifest.package`,
  `target.platform`.
- **The edges need no test here**: each manifest states them, and a package that names another without it does not
  check. Cost: an edge added to a manifest is seen by review alone, where Rust's is stated twice.
- **It parts from that design at the optimizing backend**, which it alone has, as `DESIGN.md` makes the one in
  Rust the reference. An optimized program is held to the output the reference's gives.
- **What Rust writes with macros is written with reflection**: `node.hype`'s `Field` goes through
  `Self.variants` and `v.fields` to store a node, read it back and print it. Refused: a generated file, a
  second source of the node list.
- **It is held to the compiler in Rust by what each prints**, in `cargo gate-self`: the tree of a file, by
  `hype syntax`, and a package's errors with its `Hir` or its `Mir`, by `check --dump hir` and
  `check --dump mir` of both, which no help names. On every case of the suites, the packages of the
  repository, this one among them, and changed copies of the cases. Refused: the expected files alone, which say
  nothing of a program with no case. A change of a stage is made in both, but for a new feature of the language, which
  is made here alone, as `DESIGN.md` has it: its cases hold it.
- **A small function goes into its callers, on the `Ir`, callees first**, so what is counted of each is the code it ends
  as. One of 40 instructions does, or of 120 with `@inline`, or any that is called once, and none that calls itself, is
  `@cold`, or has a frame of over 1 KiB, which its caller would keep. The numbers are
  [measured](../../.notes/research/2026-12-23-optimizing-backend.md#inlining). Functions are taken a layer of the call
  graph at a time by all threads, so the bytes do not depend on how those ran. Refused: on the `Mir`, as rustc does before
  LLVM, where a method of one line is mostly storage and copies.
- **An executable is held to what its case prints**, the `.out` the reference's gives, and to a check of its
  own registers, `build --verify`, which no help names. Refused: the same bytes, as this backend optimizes and the
  reference's does not.
- **The interpreter is comptime's alone here**: a call of an external function ends the run. The one in Rust
  answers those calls for `bootstrap interpret`, which tests a backend, as the reference does.
- **[The formatter](fmt/AGENTS.md) and [the debug info](link/AGENTS.md) are here alone**, so no second one says
  what they give: `cargo gate-self` holds them to the cases and to what reads them.
- **`run` and `test` are here alone, and `interpret` the reference's**, as it tests a backend. The tests of a package
  are made by both, so `check --dump mir` holds what an executable of them starts at.
- **`fmt --stdin` tells a manifest from a module by what parses.** A text of comments alone is both, and is written
  alike. Where neither parses, the errors are of the one that got further, a module's where they are even, and name
  `<stdin>`. Refused: an option for it, or a file's name, which an editor would have to pass.
- **An argument that is not UTF-8 is an error**, as `Env.args` has it.
- **Machine code is written by several threads, here alone**: a function's is made from the checked program, and
  names what it reaches by what that is, not by its number in the executable. The functions join the object in the
  order they were first named, so the bytes do not depend on how the threads ran. Refused: threads in the check, where each body adds
  types and instances the next one reads. The gain and the cost of each stage are
  [measured](../../.notes/research/2026-12-22-compiler-in-hype-measured.md).
- **It builds itself, and the gate holds what it gives to be the same bytes again**, as
  [GCC](https://gcc.gnu.org/install/build.html) compares its stages. The one the reference builds is run once, for that:
  its code is not optimized, and takes four times as long.
- **The reference builds the first one, always**, so no binary is kept in the repository, where Zig keeps one. It may use any
  feature the reference has, and no other.
- **What the language refuses is written another way here**, and what it lacks goes to the user: no rule is
  added for the compiler's own sake.
