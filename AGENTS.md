# Hype

A programming language, its compilers and its standard library. [`DESIGN.md`](docs/DESIGN.md) is the language, and what it states is decided. A semantic question the document does not answer goes to the user, never into code as a guess.

A compiler is one executable with its own backend and no LLVM. It holds the text of `core`, which every program has, and of `std`, which a package asks for, and no other library.

Where the code and `DESIGN.md` differ, look in the [roadmap](docs/roadmap.md) first: what is decided and not built is there, and is written in the code as it is today until its item is taken.

## Layout

- **`compiler/hype/`** — the compiler in Hype, `hype`, a package for each stage, with an [`AGENTS.md`](compiler/hype/AGENTS.md).
- **`compiler/c/`** — the C compiler, [`bootstrap-c`](compiler/c/AGENTS.md), with `build` and `check` alone. Why there are two is in the [design](docs/DESIGN.md#implementation). Change shared behavior in both, and cover it in the shared tests.
- **`library/`** — the standard library: `core` and `std`, whose text is the compilers', and `crypto`, `tls`, `http`, `platform`, `window`, `gpu`, `linear`, `args`, `serial`, `compress`, `archive` and `image`, ordinary packages that a program names among its dependencies, with an [`AGENTS.md`](library/AGENTS.md).
- **`tests/`** — the cases every compiler of the language is held to, in `cases/`, with an [`AGENTS.md`](tests/AGENTS.md), and the [harness](tests/harness/AGENTS.md) that runs them, a cargo package.
- **`examples/`** — packages to try the language on.
- **`docs/`** — the design of the language, and the notes: issues, roadmap, proposals and research.
- **`workspace.hon`** — the packages above that are one workspace, so `hype check` and `hype test` from the root take all of them. A new one joins its `members`.
- **`editors/`** — the tree-sitter grammar, the Zed extensions and the VS Code one, with an [`AGENTS.md`](editors/AGENTS.md).

Decisions:
- **A compiler is a folder of `compiler/`, named by the language it is written in**, with its own build files, so the root is the language's and no one toolchain's.
- **Every build writes to `build/` of the root**: `hype` to `<arch>-<os>/`, as the language has it for a workspace, CMake to `c/<preset>/` and cargo to `rust/`. Two write elsewhere: Zed, which [names](https://github.com/zed-industries/zed/blob/main/crates/extension/src/extension_builder.rs) the folder of its extension itself, and the tests of a package, whose files lie in a `build/` of the package, where they run.
- **What more than one compiler reads is outside `compiler/`**: the library, the cases and the examples.

## Verification

Run the [harness's gate](tests/harness/AGENTS.md#verification) for every change, and the [C gate](compiler/c/AGENTS.md#verification) for one of the bootstrap. CI runs the first on every supported host, and of the second TinyCC on Linux and Windows, and on Linux on x86-64 the builds and checks that no machine runs before a push.

- **An unreasonable increase in total gate time is a bug.** Compare the full gate before and after a change under comparable conditions. Find and fix the cause before accepting the change, preserving the coverage that caught it.
- **`cargo gate-self` checks the workspace and runs its tests**, in `the_packages_of_the_repository_pass_their_tests`.
- **The code in Hype is in the one style**, held by `the_code_of_the_repository_is_formatted`, which `HYPE_BLESS=1 cargo gate-self` has write it: all but the suites `build`, `check`, `fmt`, `hon`, `interpret`, `ir`, `mir`, `syntax` and `target` of `tests/cases/`, where how a case is laid out is what it tests.
- **`tests/harness/rust-toolchain.toml` pins the Rust compiler for CI and every machine**, and cargo installs it by itself. What else is built in Rust, the peer of `tls`, is built from that folder.

## Conventions

- **A decision lives in the `AGENTS.md` of the folder it governs, or in a doc comment**, with its reason and source. Language decisions live in `docs/DESIGN.md`. An `AGENTS.md` repeats none of them: it says how the code holds to one. A fact has one home, and what else needs it links there.
- **A rule is one bullet, its title the choice.** What was refused and what it costs stand under it, each on a line of its own. An option is named only where somebody would propose it again, and a cost only where it surprises.
- **Think twice before a new `@lang` item, `@intrinsic` or built-in marker: the language is to be flexible and extensible, and the compiler to know as little as it can.** What a library needs is first written in plain Hype, and then by a rule that every package could use, by [`DESIGN.md`](docs/DESIGN.md#implementation), "The compiler treats no name in its own way". Where neither will do, ask what the language lacks that keeps a package from writing it, as that is often the better thing to add.
  - One that is added or stays is the user's decision, asked with what was tried in its place. The same holds for a function or a type that a compiler gets to know by its name in any other way.
  - Cost: a name the compiler knows is written in both compilers, and a package that is versioned apart cannot change it alone.
- **The rest of `docs/` is no lasting decision**: `docs/ISSUES.md` is the issue log, `research/` the dated facts and measurements a decision cites, `roadmap.md` what is not built, in the order it is taken in, with what is decided of it, `codegen-roadmap.md` what to try in generated code and [how an item of it is taken](docs/codegen-roadmap.md#how-an-item-is-taken), research first, `codegen/<item>.md` the roadmap of an item too large for one proposal, `codegen/undecided/` the experiments in it that wait for the user's decision, each a patch with its research, `todo.md` ideas nobody has decided, and `proposals/<name>.md` one piece of work: its plan and the reasons for what it decides. `DESIGN.md` has a language rule once it is decided. A review of code goes to `reviews/<scope>.md`, and is deleted with its last item as well. As the work lands, a rule of a compiler goes to its `AGENTS.md` or a doc comment; the proposal is deleted with its last item.
