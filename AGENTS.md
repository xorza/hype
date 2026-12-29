# Hype

A programming language, its compilers and its standard library. [`DESIGN.md`](docs/DESIGN.md) is the
language: what it states is decided, and its "Not decided yet" list waits for the user. A
semantic question the document does not answer goes to the user, never into code as a guess.

A compiler is one executable with its own backend and no LLVM. It holds the text of
`core` and `std`, which every program has, and no other library. That of `std` is decided and
[not built](docs/proposals/simplify.md): until it is, a manifest lists `std` as any other package.

Where the code and `DESIGN.md` differ, look in the [roadmap](docs/roadmap.md) first: what is decided and not
built is there, and is written in the code as it is today until its item is taken.

## Layout

- **`compiler/hype/`** — the compiler in Hype, `hype`, a package for each stage, with an [`AGENTS.md`](compiler/hype/AGENTS.md).
- **`compiler/c/`** — the C compiler, [`bootstrap-c`](compiler/c/AGENTS.md), supports only **`build` and `check`**.
  It builds the first `hype` from source and independently checks the [language](docs/DESIGN.md#implementation) on every target.
  It takes the whole language, for good, and tells the same errors. Change shared behavior in both compilers and cover it in the shared tests. Keep syntax inspection and interpretation in test-only tools.
- **`library/`** — the standard library: `core` and `std`, whose text is the compilers', and `crypto`, `tls`, `http`, `platform`, `window`, `gpu`,
  `linear`, `args`, `serial`, `compress`, `archive` and `image`,
  ordinary packages that a program names among its dependencies, with an [`AGENTS.md`](library/AGENTS.md).
- **`tests/`** — the cases every compiler of the language is held to, in `cases/`, with an
  [`AGENTS.md`](tests/AGENTS.md), and the [harness](tests/harness/AGENTS.md) that runs them, a cargo package.
- **`examples/`** — packages to try the language on.
- **`docs/`** — the design of the language, and the notes: issues, roadmap, proposals and research.
- **`workspace.hon`** — the packages above that are one workspace, so `hype check` and `hype test` from the root
  take all of them. A new one joins its `members`.
- **`editors/`** — the tree-sitter grammar, the Zed extensions and the VS Code one, with an
  [`AGENTS.md`](editors/AGENTS.md).

Decisions:

- **A compiler is a folder of `compiler/`, named by the language it is written in**, with its own
  build files, so the root is the language's and no one toolchain's. Refused: a build of one toolchain at
  the root, as Rust and Gleam have, which reads as a project of its language; a folder at the root for each compiler.
- **Every build writes to `build/` of the root**: `hype` to `<arch>-<os>/`, as the language has it for a workspace, CMake to `c/<preset>/` and cargo to `rust/`.
  Two write elsewhere: Zed, which [names](https://github.com/zed-industries/zed/blob/main/crates/extension/src/extension_builder.rs) the folder of its extension itself, and
  the tests of a package, whose files lie in a `build/` of the package, where they run. Refused: a temporary folder of the system's for these, by which each path of some 370 is
  put together and none is relative.
- **What more than one compiler reads is outside `compiler/`**: the library, the cases and the
  examples.

## Verification

Run the [harness's gate](tests/harness/AGENTS.md#verification) for every change, and the
[C gate](compiler/c/AGENTS.md#verification) for one of the bootstrap. CI runs the first on every supported host, and
of the second TinyCC on Linux and Windows, and on Linux on x86-64 the builds and checks that no machine runs before a push.

- **An unreasonable increase in total gate time is a bug.** Compare the full gate before and after a change under comparable conditions.
  Find and fix the cause before accepting the change, preserving the coverage that caught it.
- **`cargo gate-self` checks the workspace and runs its tests**, in `the_packages_of_the_repository_pass_their_tests`.
- **The code in Hype is in the one style**, held by `the_code_of_the_repository_is_formatted`, which
  `HYPE_BLESS=1 cargo gate-self` has write it: all but the suites `build`, `check`, `fmt`, `hon`, `interpret`, `ir`,
  `mir`, `syntax` and `target` of `tests/cases/`, where how a case is laid out is what it tests.
- **CI uses no action but GitHub's own and those of `.github/actions/`.** What it needs is particular, as the compilers of every system in one artifact, or Mesa and GameInput on Windows. [Odin](https://github.com/odin-lang/Odin/blob/master/.github/workflows/ci.yml) and
  [Crystal](https://github.com/crystal-lang/crystal/blob/master/.github/workflows/linux.yml) do so too. Refused: actions shared with other repositories, by which each need of this one is weighed for all. Cost: what several need, as a new version of Mesa, is changed in each.
- **`tests/harness/rust-toolchain.toml` pins the Rust compiler for CI and every machine**, and cargo installs it by itself. What else is built in Rust, the peer of `tls`, is built from that folder. Refused: a step that installs it; a second pin.
- **CI captures no crash.** A test says which program ended, and by which signal or status. The user's choice. Refused: the system's debuggers over each crash, as of 21 runs that [reported one](docs/research/2026-12-27-ci.md) 20 had only those that tests make on purpose; the dumps uploaded.
  Cost: a crash that only a machine of CI has gives no stack, and is looked for by a step added on a branch.
- **`actionlint` and `zizmor` are fetched at a version and held to a hash.** Cost: a new version is taken by hand, as Dependabot reads neither.
- **One job builds the compiler for every system, and each job that needs it takes it**, by `.github/actions/compiler`, as the first one, which is not optimized, is most of what a build costs. The harness of each machine [holds it](tests/harness/AGENTS.md) to what its own bootstrap leads to.
  Refused: a build in each job, eleven [a run](docs/research/2026-12-27-ci.md); a cache of the last compiler, which a change of the language may make useless. The job `bootstrap-c` takes none, and so judges the bootstrap where that compiler does not build. Cost: the jobs after it then say nothing.
- **A pull request merges once the job `result` of `ci.yml` passed for it**, by a ruleset of the repository, and `result` ends as all the others did. So a job may be split or renamed, and no list on GitHub follows. Where GitHub had no Mac, `macos` has passed, with its warning, and holds nothing up.
  An admin still pushes to `master` itself, unchecked: the user's choice. Nobody removes `master` or rewrites it, which is a ruleset apart, as who may pass by one passes by all of it. Refused: each job by its name, as those of a matrix change with it. Cost: a new job joins its `needs` by hand.
- **The repository's settings take no action but GitHub's own, and each by a full hash**, so GitHub refuses what the rule above does.
- **A newer push cancels the run before it, on `master` too**, so the newest has its answer soonest. The user's choice. Refused: the newer one waits. Cost: some commits have no result.
- **A push of documents alone starts no run**, by the `paths` of a push in `ci.yml`, as it would cancel the run of the code before it. `docs/DESIGN.md` does start one, as a test reads its examples.
- **macOS has a workflow of its own, `macos.yml`, which the job `macos` of `ci.yml` starts by the token of its run**, waits for, and ends as. GitHub often has no Mac for a job, and [fails the run](docs/research/2026-12-27-ci.md) for it whatever `continue-on-error` says. That is then a run of `github-actions[bot]`, and
  a notice goes to [whoever started one](https://docs.github.com/en/actions/concepts/workflows-and-actions/notifications-for-workflow-runs). `macos.py` tells a Mac that never came, a warning, from a failure, which fails `ci.yml`. Refused: a workflow on a push, whose notice comes as before; a Mac of one's own.
  Cost: a machine that waits; a green run of `ci.yml` may have no macOS in it, which its warning says; none for a pull request from a fork, whose token may start nothing.
- **macOS is one job and not three**, as each asks for a machine that may not come. Its lanes run one after the other. So `gate` and `library` are composite actions, which both workflows have. Refused: reusable workflows, which are made of jobs. Cost: GitHub shows an action as one step, so the time of a lane is read in its log.
- **The run that started a Mac ends it** when it is cancelled. Refused: a `concurrency` of `macos.yml`, by which that Mac works on until the next run starts its own.

## Conventions

- **A decision lives in the `AGENTS.md` of the folder it governs, or in a doc comment**, with its
  reason and source. Language decisions live in `docs/DESIGN.md`, a refused option beside its rule.
- **A special case in a compiler is the last resort.** Before one gets to know a function or a type by its name, find the rule that every package could use, by
  [`DESIGN.md`](docs/DESIGN.md#implementation), "The compiler treats no name in its own way". One that stays is the user's decision.
- **The rest of `docs/` is no lasting decision**: `docs/ISSUES.md` is the issue log, `research/` the
  dated facts and measurements a decision cites, `roadmap.md` what is not built, in the order it is taken in, with what is
  decided of it, `todo.md` ideas
  nobody has decided, and `proposals/<name>.md` one piece of work: its plan and the reasons for what it
  decides. `DESIGN.md` has a language rule once it is decided. A review of code goes to `reviews/<scope>.md`, and is deleted with its last item as well. As the work lands, a rule of a compiler goes to its `AGENTS.md` or a doc comment; the proposal is deleted with
  its last item.
