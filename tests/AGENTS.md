# Tests

The compilers in C and Hype share the cases in `cases/`, which the [harness](harness/AGENTS.md) runs. A folder there is a suite and a `.hype` file in it
is a case, and in `hon/` a `.hon` one. The file beside it holds the expected result, with its extension naming what is checked.

- **`syntax/`** and **`hon/`** — a source file or a file of a value, `.hon`, alone: its tree, `.ast`, or, where
  it does not parse, its errors as they print and the tree recovered, `.err`.
- **`fmt/`** — source files and manifests, and what `hype fmt` makes of them, `.fmt`.
- **`check/`** — a package checked: each body with its types, `.hir`, or its errors, `.err`; a
  package with warnings alone has both, the warnings in `.err`.
- **`mir/`** — the blocks each body of a package runs in, `.mir`.
- **`ir/`** — a program and its functions in the optimizing backend's intermediate form, `.ir`, for `hype` alone. It is for `aarch64-linux`, and a case that the builder makes otherwise for another target
  has that in a file besides, as `.x86_64-linux.ir`.
- **`run/`** — a program that compiles, and what it gives however it runs, `.out`: what it prints,
  what is said of how it ended, and the status. Where a library or system call is unavailable to the interpreter on x86-64 Linux, `.interpret` holds its exact diagnostic. The harness runs both compilers' executables against `.out`.
- **`target/`** — a program whose result is its target's, a part of the `.out` for each.
- **`build/`** — a program that is no executable, and what `build` says of it, `.out`.
- **`interpret/`** — what the C test interpreter reports, such as the stack limit, `.out`,
  for `aarch64-linux`, whose system call numbers a case holds. Its status is 102 where the program does what has no meaning.
- **`packages/`** — whole packages as they lie on a disk, which a test names one by one.

`tests/hon/`, beside `cases/`, holds the readers of [`.hon`](../docs/HON.md) to the format: `valid/` has files with the value of each in JSON beside it, as [`toml-test`](https://github.com/toml-lang/toml-test) has them, and `invalid/` files with the line of what is wrong in their first comment. It is no
suite of the compilers, as others may take it for a reader of their own. Refused: what a reader says of a wrong file, which each words in its own way. The package there holds
`hype.serial` to them, and the harness both compilers, by the files that hold a `Package`. Refused: tests of `hype.serial` itself, as what stands under `@when(test)` counts among the effects of a package, and each user of it would have to allow it `Fs`.

`harness/` is no suite: it is the package in Rust that runs both compilers over all of this.

What holds a package of the library to another program is in the [`tests/` of that package](../library/AGENTS.md#its-tests-and-scripts), and `peers/` is what those have in common:
`peers.py` reads what a script is given, fetches what is compared with, builds, makes certificates and runs programs, none of which outlives its
case. `peers_test.py` beside it holds it to that, and needs neither the network nor a compiler. What a comparison finds wrong is whole in `wrong.txt` of its folder.

`peers/support/` is a package of what the programs that speak TLS and HTTP do alike.

`kernels/` is a package of ten small loops, each of another kind, with a test of what it computes and a bench: what the compiler makes is timed by them, `hype bench --against` an older build. `code_sizes.txt` is
how many bytes of instructions they and `examples/tour` are, which `HYPE_BLESS=1 cargo gate-self the_code_is_as_large` writes. A size that a bench is of goes through `hidden`, as a loop of a size the compiler sees is
another loop. Refused: the times as a test, which fail by what else the machine does; the programs of a benchmark suite, most of whose code is input, output and libraries.

A case of the suites from `check/` on holds the files of a package, and one of `fmt/` may. A line `//- src/world/map.hype` starts the file at that path, from the
package's own folder, and it runs to the next such line. The first line is one, and `package.hon` is among the files: nothing is left for a reader to add. A
dependency lies in a folder, as `json/package.hon` and `json/src/parse.hype`, which a manifest names as `Path("json")`. A manifest has `{repo}` for
the repository's folder, so a case names the standard library as `Path("{repo}/library/std")`. The package of a case is named `corpus.<case>`, as the
executable of a program is looked for under that name. Every case has the repository's `core`, but one that is named `hype.core` and declares items of the
language itself, as those of their shapes and their errors do. It shows the whole of what it rests on, and is checked in 2 to 3 ms
where one with `core` takes 15 to 23 (a high-end laptop CPU), of which the changed copies are thousands.

Decisions:

- **The extension says who must match a file.** `.out` is the language's: each compiler that builds
  the program gives it. `.err` is the same diagnostic from each compiler that reads the case.
  The C test tool `texts` supplies `.ast`, and `bootstrap-c check` supplies `.hir` and `.mir`. The compiler in Hype must agree.
- **A place in the library is `LL:COL` in an expectation**, as [rustc's tests](https://rustc-dev-guide.rust-lang.org/tests/ui.html#normalization)
  have those in its own. Refused: the numbers, by which a line added to the library changes the file beside each case that names a later one.
  Cost: a wrong line in the library is found only where a run of one compiler is held to that of the other.
- **A case marks each file by its path, and says all of a package**, so whatever reads one knows a single rule. Marks as those of
  [rust-analyzer](https://github.com/rust-lang/rust-analyzer/blob/master/crates/test-fixture/src/lib.rs), and Go's
  [`txtar`](https://pkg.go.dev/golang.org/x/tools/txtar) is of the same kind; behind `//` they leave a case a text of Hype for an editor. Refused: a length before each text, which whoever edits one
  has to count; JSON, by which a program is one line of escapes; a module's name as the mark and a manifest that may be left out, which each reader had to know alike. Cost: three lines
  more in a case of one file.
- **`{repo}` is the repository's folder**, in a manifest of a case and in what is expected of one, as rustc's tests have
  [`$SRC_DIR`](https://rustc-dev-guide.rust-lang.org/tests/ui.html#normalization). What writes the case as a package puts the path there. So all cases read the one library
  where it lies. Refused: a copy of it beside the cases of each test, over a third of what `gate-self` left on the disk; a link to it, for which Windows
  asks a right of its own; `${repo}`, as a manifest's string has no substitution. Cost: a manifest pasted from a case has to have the path put in by hand, and a change
  to the library while the tests run is seen by those that are left.
- **One corpus for both compilers.** Both compilers share expectations for `build`, `check`, manifests and the language. The other commands belong to `hype` alone.
  Both compilers take every file of each package, including the complete workspace and the library.
- **One folder at the root, a suite a stage**, as rustc keeps
  [its suites](https://rustc-dev-guide.rust-lang.org/tests/compiletest) in `tests/`. `cases/` holds them alone, so what else
  a test needs, as the harness, is told from a suite by where it lies and not by a list. Refused: a
  folder of the package that runs them, which another compiler cannot reach for; and `language/`
  beside `compiler/`, which parts a case from one of the files beside it.
