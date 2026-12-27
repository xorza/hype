# The layout of the repository

Where the files are, and which packages the compiler is made of. Nothing here changes what a program means or prints. What was counted is of 2026-12-27, at `518b2b81`.

## What is wrong today

1. **`tests/` holds three kinds of thing in one row**: 11 suites of cases, the harness in Rust, and 8 folders that hold a package of the library to something else, in Python, Go, Rust, Objective-C and Hype. Only its `AGENTS.md` tells which is which.
2. **Those 8 folders each have a shape of their own**: the program over our package is `harness` in one, `client` and `server` in another and the folder itself in a third.
3. **Builds write in four places**: `build/`, `compiler/c/build/` (602 MB here), `tests/harness/target/`, and a `build/` in each package whose tests touch files, as a package's tests run in its folder.
4. **Scripts that write source files stand in five ways**: `gpu/compile_shaders.py`, `image/test_data.py`, `archive/test_data/*.py`, `platform/vulkan.py`, `std/src/terminal/width/table.py`, the last of which writes files of `core` and of the bootstrap too.
5. **`library/AGENTS.md` is 109 KB**, most of it of `std` and `core`, the two packages with none of their own.
6. **Two folders hold several concerns with nothing between them**: 87 C files in `compiler/c/src/sema`, and 54 modules in `driver`, which finds and fetches packages, keeps a cache, runs tests and is the command line. In `ide`, 18 of 48 modules serve `actions` alone.
7. **`docs/` has its proposals among the lasting documents**, and reviews come and go there too.

## The target

```text
build/                    what every build writes
  <arch>-<os>/            what `hype` builds, as the language has it
  c/<preset>/             the bootstrap
  rust/                   the harness
compiler/
  c/                      one project, `src/sema` in folders
  hype/                   15 packages, two of them new: `packages` and `testing`
docs/
  DESIGN.md ISSUES.md roadmap.md release-roadmap.md todo.md
  proposals/<name>.md  reviews/<name>.md  research/<date>-<name>.md
editors/
examples/                 as it is
library/
  scripts/                `upstream.py`, and `unicode.py`, which writes for `std`, `core` and the bootstrap
  <package>/
    package.hype  AGENTS.md  README.md  LICENSE*
    src/
    scripts/              what writes a file of `src`, run by hand
    tests/                what holds the package to something outside of it
tests/
  cases/                  the 11 suites: syntax, manifest, fmt, check, mir, ir, run, target, build, interpret, packages
  harness/                the Rust that runs them
  kernels/                the loops that the compiler's code is measured by
  peers/                  what the `tests/` of the library share: `peers.py`, `peers_test.py`, and the package `support/`
```

### `library/<package>/tests/`

**A script, and a folder of the same name with the programs it starts.** In the folder the program over our package is `ours`, or `client` and `server` where it is both, and the other side is `peer`, in whatever language. Helpers that no job of CI calls stand beside the scripts. The names in the
manifests stay, as `tests.crypto`.

| Now, in `tests/` | Then, in `library/` |
|---|---|
| `crypto/compare.py`, `vectors.py`, `harness/`, `peer/` (Go) | `crypto/tests/compare.py`, `vectors.py`, `compare/{ours,peer}` |
| `crypto/timing.sh`, `timing/` | `crypto/tests/timing.sh`, `timing/` |
| `tls/compare.py`, `harness/`, `peer/` (Rust) | `tls/tests/compare.py`, `compare/{ours,peer}` |
| `tls/connect.py`, `connect/{client,server,peer}` | `tls/tests/`, the same |
| `tls/bogo.py`, `bogo/`, `timing.py`, `timing/`, `inside.py` | `tls/tests/`, the same |
| `http/connect.py`, `client/`, `server/`, `peer/` | `http/tests/connect.py`, `connect/{client,server,peer}` |
| `http/h2spec.py`, `h2spec/` | `http/tests/`, the same |
| `elementary/compare.py`, `elementary/` | `core/tests/elementary.py`, `elementary/` |
| `terminal/terminal.py`, `pseudo_*.py`, the package | `std/tests/terminal.py`, `pseudo_*.py`, `terminal/` |
| `platform/layouts.py`, `layouts/`, `methods.py` | `platform/tests/`, the same |
| `window/*.py`, `mac_hand.m`, `events/` | `window/tests/`, the same |
| `gpu/`, a program with its `shaders/` and `expected.txt` | `gpu/tests/numbers/`, which has no script, as CI compares what it prints |

### `library/<package>/scripts/`

`gpu/scripts/compile_shaders.py`, `image/scripts/test_data.py`, `archive/scripts/{tar,zip,extract,cases}.py`, `compress/scripts/{deflate,xz,zstd,texts}.py`, `platform/scripts/{vulkan,wayland}.py`. `std/src/terminal/width/table.py` is `library/scripts/unicode.py`. The first line of each file that they
write names the script, and changes with it.

### `packages` and `testing`, out of `driver`

`driver` has 49 modules and 11,700 lines without what only its tests use, and no cycle, so it parts with no edge that goes back:

- **`packages`**, 20 modules, 4,700 lines: which files a build has, the graph of packages, `git`, releases, and what is kept in the cache. `byte_size`, `cache`, `child`, `edit_error`, `folder`, `git`, `intrinsics`, `kept`, `listing`, `load_error`, `made_key`, `made_store`, `made_trim`, `package_files`,
  `package_graph`, `reader`, `release_error`, `releases`, `streams`, `whole_file`, and `listed_fs` for tests. It uses `std`, `args`, `collections`, `source`, `syntax` and `manifest`.
- **`testing`**, 9 modules, 2,900 lines: tests and benches run, the least case searched for, and what is told of them. `bench_report`, `bench_run`, `case_search`, `failed_case`, `outcome`, `package_tests`, `test_process`, `test_report`, `test_run`. It uses `packages`, `sema`, `source`, `collections` and `std`.
- **`driver`** keeps 20, 4,100 lines: the commands, and the order the stages run in.

`packages` checks nothing, so it stands below `sema`, and three edges up are mended first:

| Named today | By | Then |
|---|---|---|
| `sema.program.module.{FOLDER, EXTENSION}` | `package_files`, `kept` | `manifest.source_folder`, which `sema` has already below it |
| `sema.program.package.Chooser` | `package_graph` | `manifest.choice.Chooser` |
| `lsp.uri` | `reader` | `source.uri` |

### Folders in `ide` and in the bootstrap

- **`ide/src/actions/`** takes the 18 modules, 3,000 lines, that only `actions` reaches: `fixes`, `form`, `free_name`, `join_if`, `names_in`, `put_body`, `put_value`, `rewrite`, `selected`, `slot`, `stand_in`, `take_function`, `take_out`, `turn_if`, `type_text`, `write_fallback`, `write_if`, `write_match`.
- **`compiler/c/src/sema/`** has the folders of `sema` in Hype, each header beside the file of its name and `program.h` above them. One file includes another by `sema/<folder>/<name>.h`:

| Folder | Files | Lines | |
|---|---|---|---|
| `value` | 2 | 510 | `decimal` `float` |
| `types` | 12 | 4,270 | `associated` `associated_regions` `callable` `dynamic` `effect_holds` `instance` `layout` `layout_order` `regions` `solve` `type` `variance` |
| `hir` | 1 | 370 | `hir` |
| `mir` | 11 | 4,340 | `arms` `bounds` `constants` `destructor` `drops` `lower` `lower_operator` `mir` `moves` `paths` `primitives` |
| `borrowck` | 9 | 3,180 | `access` `kept_pointers` `liveness` `loan_call` `loan_effects` `loan_signature` `loan_withs` `loans` `same_regions` |
| `machine` | 3 | 1,520 | `interpret` `operands` `storage` |
| `resolve` | 20 | 7,210 | `condition` `conformance` `declare` `generics` `intrinsic` `lang` `lang_shape` `marker` `marker_kind` `options` `packages` `record` `scope` `sources` `stated_types` `traits` `type_name` `type_read` `warnings` `when` |
| `check` | 25 | 10,420 | `array` `call` `choose` `closure` `comptime` `construct` `coverage` `dispatch` `effects` `expr` `fallible` `format` `inference` `iteration` `match` `methods` `names` `number` `operator` `overload` `pattern` `place` `reflection` `statement` `variant` |
| `drive` | 3 | 1,010 | `check` `entry` `specialize` |

- **`intern` goes to `src/base`**, as it is a table that knows nothing of the language.
- **`compiler/c/src/driver/calls/`** takes what answers a program's system calls in `interpret`: `calls.h`, `runtime.h`, `system`, `start`, `linux_calls`, `mac_calls`, `windows_calls`.

## Decisions

- **What holds a package of the library to other programs stands beside it, in `library/<package>/tests/`**, the user's choice, as Go has [`bogo_shim_test.go`](https://github.com/golang/go/tree/master/src/crypto/tls) in `crypto/tls`: who changes `hype.tls` sees what holds it. Refused: `tests/library/<package>/`, as
  [rustls](https://github.com/rustls/rustls) has `bogo`, `connect-tests` and `openssl-tests` beside its crate, a second tree that has to follow the first. Cost: `library/` is no longer only what ships, and Go, Rust and Python files stand in it.
- **The cases stay together, in `tests/cases/`**, as they are the language's and both compilers are held to them.
- **`tests/AGENTS.md` keeps what is of the cases, `kernels` and `peers`.** What it says of a package's comparison goes to that package's `AGENTS.md`.
- **A package may stand in the folder of another**: the bootstrap checks, builds and runs one that does, and only `src` is read as a package's modules. Whoever fetches the outer one gets what they get today, as the hash and the download are of the whole repository.
- **The harness copies of the library each package's manifest and `src`**, where it copies the folder today. Refused: all of it, by which each group of cases gets 700 KB of programs that none names.
- **The language decides that `build/` is the one folder**, as a workspace's executables go to its `build/<target>/`. CMake joins it by `binaryDir` of the presets and `.clangd`, cargo by `target-dir` in `tests/harness/.cargo/config.toml`, which starts at the folder above `.cargo`.
- **A test that writes files takes a `TempFolder` of `std.temp`**, as Go's [`T.TempDir`](https://pkg.go.dev/testing#T.TempDir) is a folder of the system's and not of the package. That a path from the current folder works is held by `tests/cases/run/folders.hype` and `files.hype`. Cost: on macOS the folder is
  behind a link, and on Windows it may have a short name, so what compares paths asks for the real one first.
- **The Zed extension keeps its own folder**, as Zed itself [passes](https://github.com/zed-industries/zed/blob/main/crates/extension/src/extension_builder.rs) `--target-dir <extension>/target`.
- **CI's cache needs no change.** `rust-cache` keeps what dependencies are built to, and the harness has none: it restores 0.5 MB. Refused: an input for the folder in the shared `setup` action.
- **Where a review goes is said in the root's `AGENTS.md`**, which a tool that writes one follows. Refused: a change of the tool for one repository.
- **The bootstrap stays one project.** By the symbols of its object files, 83 of the 87 files of `sema` are one cycle, as checking a type may run a function, which is checked first. The layers above and below are apart, and `tests/layers.cmake` holds them.
- **Its folders in `sema` have the names of the modules in Hype**, so a change made in both is found in both by one name. Refused: an order held between them, which one cycle has none of.
- **What finds and fetches packages is a package below the check**, as rust-analyzer learns of a project's structure in a crate of its own, [`project-model`](https://rust-analyzer.github.io/book/contributing/architecture.html). Once a package's [checked form is kept](proposal-checked-packages.md), an edit of a test's report leaves it as it is. Refused: folders in `driver`, whose
  edges only a test would hold; `packages` above `sema`, where the constants it needs lie today.
- **`sema` stays one package**: 222 of its 256 modules, 66,000 of 71,000 lines, are one cycle. `sema.code`, which `ide` alone uses, stays too, as it reads the `Hir`, which no other package sees.
- **No package for common code, and `sema.value` stays where it is.** `collections` is the common one, and equal runs of lines across packages are 20 at most, the heads of two shader files that a script writes. Refused: `sema.value` with `syntax.number_type` as a package below both: `ir` and `codegen` would need `sema` and `syntax` all
  the same, so no edge goes, 97 files change, and a `Value` may be one that a body's inference has yet to find, which is `sema`'s own.
- **The second CRC-32, in `link`, stays**, as the second SHA-256 does: `link` depends on no library but `core` and `std`.
- **`actions` is a folder and no package**, by the rule that a module's parts lie in the folder of its name. rust-analyzer has [`ide-assists`](https://rust-analyzer.github.io/book/contributing/architecture.html) as a crate, for one of its "large isolated features"; these modules share `edit`, `names` and `standing` with the rest.
- **`sema/src/program` stays flat.** Its 93 modules are mostly a table each, by the name of what it holds, and nothing is hard to find for it. Refused: folders by what a table is of, which lengthen the paths that 316 files write and mend no defect.
- **No package of the library is split or joined.** `terminal` and `watch` look as if they could leave `std`, but each stands on `std.platform`, which exports nothing.
- **The examples stay flat**: eight, each with a head that says what it shows.

## Plan

Moves are commits of their own, with no edit but of names and paths. Moves of this size conflict with any branch open beside them, so each batch starts from `master` and is merged before the next. Every path of `AGENTS.md`, `README.md` and `docs/` that a batch breaks is mended in it.

1. **`docs/`** (7).
   - [ ] `proposal-<name>.md` to `proposals/<name>.md`: 36 links in 13 files, and the links that go out of the moved files.
   - [ ] The root's `AGENTS.md` says that a proposal is `docs/proposals/<name>.md` and a review `docs/reviews/<scope>.md`.
2. **One `build/`** (3).
   - [ ] `binaryDir` is `${sourceDir}/../../build/c/${presetName}`; `.clangd`, the C `AGENTS.md`, `README.md`, `bootstrap.rs`, and `HYPE_BOOTSTRAP`, `run-clang-tidy -p` and the built paths in `ci.yml` and `network.yml` follow.
   - [ ] `target-dir = "../../build/rust"` for the harness, and the step of `ci.yml` that reads `target/tmp/self/compilers`.
   - [ ] `compiler/c/.gitignore` loses `/build/`, and the root's file its lines for `tests/harness/target/` and `tests/tls/peer/target/`. Each checkout deletes its old folders by hand.
3. **Tests in a `TempFolder`** (3), a change of the tests alone.
   - [ ] The 16 files of `std`, `tls`, `archive` and `driver` that name a path below `build/`, but for `destination`, which writes none.
   - [ ] The lines for a package's `build/` leave `.gitignore`.
4. **`tests/cases/`** (1).
   - [ ] The 11 suites move. `.gitattributes` moves its two paths in the same commit, or git rewrites the line ends that `crlf.hype` and `err_hidden.hype` test.
   - [ ] `corpus.rs`, `suites.rs`, `formatter.rs`, `beside.rs`, `repository.rs` and `commands.rs` of the harness, `CMakeLists.txt` and `tests/*.cmake` of the bootstrap, and `editors/check_grammars.py`.
5. **`library/<package>/tests/` and `scripts/`** (1, 2, 4).
   - [ ] The harness copies manifests and `src` alone: `library_beside`, and the repository that `releases.rs` makes. Before the move, in a commit of its own.
   - [ ] The moves of both tables, `tests/peers/`, `library/scripts/`, `workspace.hype`, `ci.yml`, `network.yml` and `upstream.yml` with their cache keys, and the lines in written files that name their script.
   - [ ] `timing.py` of `tls` names `crypto/tests/`, and `inside.py` finds the library from its new place.
   - [ ] What `tests/AGENTS.md` says of each goes to its package.
6. **`library/std/AGENTS.md` and `library/core/AGENTS.md`** (5).
   - [ ] They take what `library/AGENTS.md` says of the two, whole sections as they are. It keeps what holds for every package.
7. **The folders of the bootstrap** (6).
   - [ ] The table above, `intern` to `src/base`, and `driver/calls/`. `CMakeLists.txt` lists the new paths.
   - [ ] `layers.cmake` reads the folders below each layer too: today it takes the files of one level, and would pass with `sema` unread.
8. **`packages` and `testing`** (6).
   - [ ] `manifest.source_folder`, `manifest.choice.Chooser` and `source.uri`, by the table above.
   - [ ] The two packages, with `export` for what the others name, `workspace.hype`, and an `AGENTS.md` each with their part of `driver`'s.
   - [ ] The list of packages in `compiler/hype/AGENTS.md`.
9. **`ide/src/actions/`** (6).
