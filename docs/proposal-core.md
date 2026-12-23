# `core`: what the language needs, in the compiler

`std` becomes two packages: `core`, which is always there, and `std`, which asks the system. Facts are in
[the research](research/2026-12-23-processor-core-source-text.md). Every rule here is decided.

## The whole of it

```
// package.hype
name = "mona.game"
dependencies = (std: (git: "https://example.org/std", name: "hype.std", tag: "v1.4.0", hash: "h1:..."))

// src/main.hype
use core.vec.Vec        // no line in the manifest
use std.out.Out
```

## 1. The two packages

- **`core` holds the modules of `std` that ask the system for nothing, `std` all others**: the 37 of the research, `Option`, the
  operators, `Vec` and `Map` among them. The rule for a new one is whether it can be written without the system. Refused: only
  what the language names, by which `Map` is in one package and `Vec` in another.
- **A name has one home**, `core.vec.Vec`. `std` depends on `core` and exports none of it again. Refused: `std.vec.Vec` beside it,
  as in Rust, two spellings that a linter then tells apart.
- **The heap's memory stays with `std`**, as its pages are the system's. A `Vec` in a program with neither `std` nor another
  package that gives memory is the error there is today.

## 2. Always there

- **Every package sees `core`, and no manifest names it.** `core` is a word of the language there: a dependency or a module of
  that name is an error. It needs no grant for its `unsafe` code, as the compiler itself needs none.
- **Its text is in the compiler's executable**, so the two always fit. Refused: fetched at the compiler's version, by which the
  first build needs a network; an entry in each manifest, whose version can miss the compiler's. Cost: a fix in `Vec` comes with
  a compiler, and the executable holds about 150 KB more.
- **A package `hype.core` in the workspace takes its place**, as a folder takes the place of what is fetched. So `core` is changed
  and tested here with no compiler built in between, and nowhere else is it replaced.
- **`hype` gets the text by an intrinsic, `core_files()`**: the files of the `core` it was itself compiled with. The compiler in
  Rust reads them as it is built. Refused: a copy written into a source file, a second truth; a way for every program to take in
  a file, a question of its own.
- **An editor opens a declaration of `core` as a file**, which the server's driver writes into the cache, a folder for each
  content. An error names it `hype.core/src/vec.hype`, as it names the library's today.

## 3. What the compiler and a library share

- **An intrinsic is declared once in a package, in its file `intrinsics.hype`**, as `pub`, and other files `use` it. `core` has
  those that compute, and `std` those that ask the system. Any package may still declare one, and the compiler checks what it
  says. Refused: a module the compiler makes up, with no file to open.
- **`@lang` items of a program are one of each.** A second is an error at the later one, with a note at the first. Refused: the
  program's own in place of the library's, by which the library's files hold errors.
- **What starts a program, gives memory, locks and runs tests are still `@lang` items of `std`**, so another package can stand in
  for it where `std` is not among the dependencies.

## Plan

Both compilers, in this order, as each leaves the gate green.

3. **`core` as a package of the workspace** (1): the files move, and every `use` in the library, the compiler, the examples
   and the tests with them, by a script.
4. **Always there** (2): the name, the text in each compiler, the folder that takes its place. Cases that declare items of their
   own use `core`'s. One that tests an item's shape is a package named `hype.core`. Its trees are read once for all cases, so
   the suites stay within their limits.
5. **The editor** (2): a definition in `core`.
6. **A case with no dependency at all**: `Option`, ranges, `==` and `${…}`, and the status it ends with.
7. **The documents**: the rules to `DESIGN.md` and `library/AGENTS.md`, and this deleted. `DESIGN.md` says today that any package
   may hold `@lang` items and that the library is not built in: both are said anew there.

## Decisions

- **A package's items are read after those of the packages it depends on**, so the later of two `@lang` items is the one of the
  package that depends on the other, whichever is asked for first. As
  [Rust compiles a crate](https://doc.rust-lang.org/rustc/what-is-rustc.html#basic-usage) after those it uses. Refused: moving
  the marker over once the second is found, as the first by then has fields, an `impl` and a name in its module.
- **An intrinsic that a program names stands in the module it is named by**, as `size_of` in `mem` and `panic` in `panic`, and
  `intrinsics.hype` has the others. Refused: all in the one file, by which a program writes `core.intrinsics.size_of` or a name
  has two homes.
