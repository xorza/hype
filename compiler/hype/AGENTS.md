# The compiler in Hype

The compiler a user runs, with every tool of the language. What a program may write is
[`DESIGN.md`](../../docs/DESIGN.md)'s, how it is parsed is [`syntax`](../rust/crates/syntax/AGENTS.md)'s, how it is checked
[`sema`](../rust/crates/sema/AGENTS.md)'s, and the files its code is written to
[`codegen`](../rust/crates/codegen/AGENTS.md)'s.

- **The design is the Rust compiler's**: the same modules, the same flat columns, the same names, so a change
  is carried from one to the other by reading. Refused: a design of its own, where a different result has two
  possible causes.
- **It is the crates of the one in Rust, by name and by edge, a package each**, and what is here alone: `fmt`, `ir` for the
  optimizing backend, and `ide` and `lsp` for an editor. Each is a folder here, as `crates/` is flat.
  [`ide`](ide/AGENTS.md) answers in names and places, and [`lsp`](lsp/AGENTS.md) speaks the protocol; what `sema` has for
  them [the reference has not](sema/AGENTS.md). `driver` keeps the name `hype.compiler`, and names its executable `hype`; the
  others are `hype.<folder>`. Refused: the name `hype.hype`, which says little.
  Refused: fewer, larger packages, which the crates would not match; `sema` in parts, as its modules use each
  other in a ring.
- **A module's path does not repeat its package's name**: `link.macho` is `src/macho.hype` of `link`. What would have the
  package's own name is named for what it holds: `codegen.compile`, `fmt.format_tree`, `manifest.package`,
  `target.platform`.
- **The edges need no test here**: each manifest states them, and a package that names another without it does not
  check. Cost: an edge added to a manifest is seen by review alone, where Rust's is stated twice.
- **It parts from that design at the optimizing backend**, which it alone has, as `DESIGN.md` makes the one in
  Rust the reference: [`ir`](ir/AGENTS.md) and [`codegen`](codegen/AGENTS.md) have their own decisions. An optimized
  program is held to the output the reference's gives.
- **What Rust writes with macros is written with reflection**: `node.hype`'s `Field` goes through
  `Self.variants` and `v.fields` to store a node, read it back and print it. Refused: a generated file, a
  second source of the node list.
- **It is held to the compiler in Rust by what each prints**, in `cargo gate-self`: the tree of a file, by
  `hype syntax`, and a package's errors with its `Hir` or its `Mir`, by `check --dump hir` and
  `check --dump mir` of both, which no help names. On every case of the suites, the packages of the
  repository, this one among them, and changed copies of the cases. Refused: the expected files alone, which say
  nothing of a program with no case. A change of a stage is made in both, but for a new feature of the language, which
  is made here alone, as `DESIGN.md` has it: its cases hold it.
- **An executable is held to what its case prints**, the `.out` the reference's gives, and to a check of its
  own registers, `build --verify`, which no help names. Refused: the same bytes, as this backend optimizes and the
  reference's does not.
- **Programs made at random do the same built by both**, of fixed seeds, each also with functions that wait, as
  [Csmith](https://github.com/csmith-project/csmith) finds wrong code by comparing compilers: a function that is well formed may still have
  lost a store, which `--verify` does not see. Refused: seeds that change with each run, by which a gate fails for what the
  change did not do.
- **Passing structs by value is held to a C compiler**, by calls made at random both ways, each side reading every field. On Windows, whose machine has
  no `cc`, it is `rustc`, which passes a `#[repr(C)]` struct by the same rules.
- **The interpreter is comptime's alone here**: a call of an external function ends the run. The one in Rust
  answers those calls for `bootstrap interpret`, which tests a backend, as the reference does.
- **[Fetching](driver/AGENTS.md) is here alone**: the reference builds what lies in folders, and says of a `git` entry and of
  `pins` that it does not check them. So the packages of this repository name each other, and `std`, by `path`.
- **[The formatter](fmt/AGENTS.md) and [the debug info](link/AGENTS.md) are here alone**, so no second one says
  what they give: `cargo gate-self` holds them to the cases and to what reads them.
- **`run`, `test` and `bench` are here alone, and `interpret` the reference's**, as it tests a backend. The tests of a package
  are made by both, so `check --dump mir` holds what an executable of them starts at.
- **`fmt --stdin` tells a manifest from a module by what parses.** A text of comments alone is both, and is written
  alike. Where neither parses, the errors are of the one that got further, a module's where they are even, and name
  `<stdin>`. Refused: an option for it, or a file's name, which an editor would have to pass.
- **An argument that is not UTF-8 is an error**, as `Env.args` has it.
- **Machine code is written by several threads, here alone**: a function's is made from the checked program, and
  names what it reaches by what that is, not by its number in the executable. The functions join the object in the
  order they were first named, so the bytes do not depend on how the threads ran. Refused: threads in the check, where each body adds
  types and instances the next one reads. The gain, from
  before the backend optimized, is [measured](../../docs/research/2026-12-22-compiler-in-hype-measured.md).
- **It builds itself, and the gate holds what it gives to be the same bytes again**, as
  [GCC](https://gcc.gnu.org/install/build.html) compares its stages. The one the reference builds is run once, for that:
  its code is not optimized, and takes several times as long.
- **The reference builds the first one, always**, so no binary is kept in the repository, where Zig keeps one. It may use any
  feature the reference has, and no other.
- **What the language refuses is written another way here**, and what it lacks goes to the user: no rule is
  added for the compiler's own sake.
