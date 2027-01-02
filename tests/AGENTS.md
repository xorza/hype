# Tests

The compilers in C and Hype share the cases in `cases/`, which the [harness](harness/AGENTS.md) runs. A folder there is a suite and a `.hype` file in it is a case, and in `hon/` a `.hon` one. The file beside it holds the expected result, with its extension naming what is checked. In `syntax/`, `hon/` and `check/` a case that starts with `err_` has errors, and any other has none.

- **`syntax/`** and **`hon/`** — a source file or a file of a value, `.hon`, alone: its tree, `.ast`, or, where it does not parse, its errors as they print and the tree recovered, `.err`.
- **`fmt/`** — source files and manifests, and what `hype fmt` makes of them, `.fmt`.
- **`check/`** — a package checked: each body with its types, `.hir`, or its errors, `.err`; a package with warnings alone has both, the warnings in `.err`.
- **`mir/`** — the blocks each body of a package runs in, `.mir`.
- **`spirv/`** — each shader of a package, for `hype` alone: one instruction a line, `.spirv`, and its text for a Mac, `.metal`, or why one is not written, `.err`. A case whose name starts with `checked` shows them as the tests of a package have them, each with what its checks say. `cargo gate-tools` holds each to the validator of SPIR-V on Linux, and has Metal compile it on a Mac.
- **`ir/`** — a program and its functions in the optimizing backend's intermediate form, `.ir`, for `hype` alone. It is for `aarch64-linux`, and a case that the builder makes otherwise for another target has that in a file besides, as `.x86_64-linux.ir`.
- **`run/`** — a program that compiles, and what it gives however it runs, `.out`: what it prints, what is said of how it ended, and the status. Where the interpreter on x86-64 Linux has no such library or system call, or no number for an address, `.interpret` holds its exact diagnostic. The harness runs both compilers' executables against `.out`.
- **`target/`** — a program whose result is its target's, a part of the `.out` for each.
- **`build/`** — a program that is no executable, and what `build` says of it, `.out`.
- **`interpret/`** — what the C test interpreter reports, such as the stack limit, `.out`, for `aarch64-linux`, whose system call numbers a case holds. Its status is 102 where the program does what has no meaning.
- **`packages/`** — whole packages as they lie on a disk, which a test names one by one.

`tests/hon/`, beside `cases/`, holds the readers of [`.hon`](../docs/HON.md) to the format: `valid/` has files with the value of each in JSON beside it, as [`toml-test`](https://github.com/toml-lang/toml-test) has them, and `invalid/` files with the line of what is wrong in their first comment. It is no suite of the compilers, as others may take it for a reader of their own. The package there holds `hype.serial` to them, and the harness both compilers, by the files that hold a `Package`.
Refused: tests of `hype.serial` itself, as what stands under `@when(test)` counts among the effects of a package, and each user of it would have to allow it `Fs`.

`harness/` is no suite: it is the package in Rust that runs both compilers over all of this.

What holds a package of the library to another program is in the [`tests/` of that package](../library/AGENTS.md#its-tests-and-scripts), and `peers/` is what those have in common: `peers.py` reads what a script is given, fetches what is compared with, builds, makes certificates and runs programs, none of which outlives its case. `peers_test.py` beside it holds it to that, and needs neither the network nor a compiler. What a comparison finds wrong is whole in `wrong.txt` of its folder. `peers/file_server` is who gives files by `https` where the harness tests what `hype` fetches.

`kernels/` is a package of ten small loops, each of another kind, with a test of what it computes and a bench: what the compiler makes is timed by them, `hype bench --against` an older build. `code_sizes.txt` is how many bytes of instructions they and `examples/tour` are, which `HYPE_BLESS=1 cargo gate-self the_code_is_as_large` writes. A size that a bench is of goes through `hidden`, as a loop of a size the compiler sees is another loop.

`timing/` tells what a change of the compiler does to the time of the code it makes: `tests/timing/timing.py <older hype> <newer hype> <folder>`, on a machine that does nothing else. Both build the compiler, the ten kernels and eight benches of the library, each time with the functions in another order, by the option `--placement`, which no help names.
- **A result is a mean over orders, with its interval**, and no time of one executable. The place alone makes [one of these loops take twice as long](../docs/research/2027-01-02-placement.md) on a processor. Go's [`bent`](https://github.com/golang/benchmarks/blob/master/cmd/bent/configs/configurations-random.toml) does the same.
  - One interval in 20 leaves out the truth, so a single bench that moved a little says less than the mean of its kind.
- **It is run on an Intel, an AMD and an Apple processor before a step is judged**, as what one does not feel may cost another a fifth.
  - Cost: a quarter of an hour on each. `--only` names the kinds of program to time, and `--orders` fewer orders.

A case of the suites from `check/` on holds the files of a package, and one of `fmt/` may. A line `//- src/world/map.hype` starts the file at that path, from the package's own folder, and it runs to the next such line. The first line is one, and `package.hon` is among the files: nothing is left for a reader to add. One in a folder `assets/` is what the package embeds, and no compiler is asked to parse it. A dependency lies in a folder, as `json/package.hon` and `json/src/parse.hype`, which a manifest names as `Path("json")`. A manifest has `{repo}` for the repository's folder, so a case names a package of the library as `Path("{repo}/library/args")`. The package of a case is named `corpus.<case>`, as the executable of a program is looked for under that name. Every case has the compiler's `core` and `std`, but one whose own package or member is named so and declares items of the language itself, as those of their shapes and their errors do.

Decisions:

- **The extension says who must match a file.** `.out` is the language's: each compiler that builds the program gives it. `.err` is the same diagnostic from each compiler that reads the case. The C test tool `texts` supplies `.ast`, and `bootstrap-c check` supplies `.hir` and `.mir`. The compiler in Hype must agree.
- **The name of a case says which file it gives**, and the harness holds it to that: `err_…` gives `.err` alone. So a case that breaks, or one whose error is gone, is told as that, and never gets a file of the other kind.
  - `err_unparsed…` alone has a syntax error, outside of `syntax/` and `hon/`, as one hides every other error of its case. A case of `target/` is built for one target at the least.
  - Refused: the kind stated in the case, as rustc's [`//@ check-pass`](https://rustc-dev-guide.rust-lang.org/tests/ui.html), which says again what its name does.
- **A place in the library is `LL:COL` in an expectation**, as [rustc's tests](https://rustc-dev-guide.rust-lang.org/tests/ui.html#normalization) have those in its own.
  - Refused: the numbers, by which a line added to the library changes the file beside each case that names a later one.
  - Cost: a wrong line in the library is found only where a run of one compiler is held to that of the other.
- **A case marks each file by its path, and says all of a package**, so whatever reads one knows a single rule.
- **`{repo}` is the repository's folder**, in a manifest of a case and in what is expected of one, as rustc's tests have [`$SRC_DIR`](https://rustc-dev-guide.rust-lang.org/tests/ui.html#normalization). What writes the case as a package puts the path there. So all cases read the one library where it lies.
  - Refused: a copy of it beside the cases of each test, over a third of what `gate-self` left on the disk.
- **One corpus for both compilers.** Both compilers take every file of each package, including the complete workspace and the library.
- **One folder at the root, a suite a stage**, as rustc keeps [its suites](https://rustc-dev-guide.rust-lang.org/tests/compiletest) in `tests/`. `cases/` holds them alone, so what else a test needs, as the harness, is told from a suite by where it lies and not by a list.
