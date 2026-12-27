# Library

Packages kept beside the compiler, as the items the compiler finds in `core` and `std` change with it, as Rust and Zig keep
theirs. [`core`](core/AGENTS.md) asks the system for nothing, and its text is in the compiler. The others are ordinary packages, which a program
elsewhere names by this repository and their folder: [`std`](std/AGENTS.md) asks the system,
[`crypto`](crypto/README.md) is cryptography translated from Go's, [`tls`](tls/README.md) is rustls and webpki, translated,
[`http`](http/README.md) is written from the RFCs, [`platform`](platform/AGENTS.md) declares what the systems have for windows
and the GPU, [`window`](window/AGENTS.md) and [`gpu`](gpu/AGENTS.md) are what a program uses of them, [`linear`](linear/AGENTS.md)
has vectors and matrices, [`args`](args/AGENTS.md) reads a command line, [`serial`](serial/AGENTS.md) writes values as text and bytes and reads them, [`compress`](compress/AGENTS.md) packs and unpacks bytes, [`archive`](archive/AGENTS.md) reads and writes tar and zip, and [`image`](image/AGENTS.md) reads and writes pictures. What of `core` and `std` a program sees is in
[`DESIGN.md`](../docs/DESIGN.md), "Packages".

- **An intrinsic that a program names stands in the module it is named by**, as `size_of` in `mem` and `panic` in `panic`,
  and `intrinsics.hype` of each package has the others it needs, `pub`, so what both ask the compiler for is declared in
  both. Refused: all of them in the one file, by which a program writes `core.intrinsics.size_of` or a name has two homes;
  those of `core` exported for `std`, and so for every program.
- **A program elsewhere names the library by a commit of this repository**, as the [README](../README.md#use) shows. Refused: a repository of the library alone, where a change to
  an item the compiler finds is two commits that have to meet.
- **A file that is translated names its sources and their commit**, `//! Go <commit>: <path>`, a line for each. `scripts/upstream.py` lists those that the
  newest release upstream has changed, once a day in CI: the change is carried over, or read and found
  not to matter, and the line has the newer commit then. Refused: the main branch upstream, where most changes are no release yet.
- **`export` is what a program names, and `pub` what a package's own files share**: `platform`, the pools, `big` and
  `decimal` export nothing, so no program depends on them.
- **An `export enum` that a system, a protocol or a later feature may extend is `@non_exhaustive`**, as `OpenMode`, `FileKind`, `Streams` and
  the errors, as Rust's [`ErrorKind`](https://doc.rust-lang.org/std/io/enum.ErrorKind.html). One that stays closed though it looks as if it may grow says why in its comment, as `Ended`, `ChildRead`, `Ip` and `Ordering`; so does
  `StopError`, as a `_` outside would drop the child that a case gives back. Refused: open unless marked closed, against the
  [language's rule](../docs/DESIGN.md); by taste. Cost: a `_` arm in each `match` outside.
- **A private part is tested beside its code**, by a `test`; what a program sees of the library is a case
  of `tests/cases/run/`, which every compiler is held to and the interpreter runs too. What computes for
  long is a `test` all the same, as the interpreter would take a second over it. Refused: `export` on
  a part for a case's sake, which programs then use.
- **What an implementation gives out, to be given back to it, keeps a reference to it**, as a `File`, each socket and a `Child`
  do, and as a connection of a database of a package's own is to. What is only read, as an `Instant` or an `Address`, keeps none. The
  compiler does not hold a type to it, as a file's number is a number to it. Refused: the implementation in force at each
  call, as Zig, by which a file is closed by one that never opened it.
- **A file that asks one system for something is under that system's condition**, and `platform/system.hype` alone tells
  them apart. What asks nothing of it is a file of its own with none, as `windows_command.hype`, so its tests run on any.
  `linked.hype` has none either, as the compiler names what is in it.
- **An effect and its types are in one file and what asks the system for them in another**, `fs.hype` and `fs/system.hype`, so
  `platform` names the types of the first and is named by the second alone. Refused: both in one file, by which each effect and the
  whole of `platform` name each other, and to read one is to read all.
- **An error's text is short, in lower case, with no full stop**, as it follows `error: `.

## Its tests and scripts

- **What holds a package to another program stands in the package's `tests/`**: `<name>.py`, and beside it a folder `<name>/` with the programs it runs, `ours/` being
  what is written over the package and `peer/` the other one. A name says what is done: `compare` gives both the same made inputs, `connect` has them speak with each other. The packages there are members of the
  workspace, so the gate checks them, and the job `library` of CI runs the scripts, as a developer's machine needs neither Go nor the network for the gate. Cost: a mistake that only
  the comparison finds is told by CI alone. What the scripts do alike is in [`tests/peers/`](../tests/AGENTS.md). Refused: a folder of each package in `tests/` at the root,
  by which what holds a package lies far from it, among the cases of the compilers; the same in `src/`, which a program that names the package reads. The user's choice, as Go has its [shim for BoringSSL's tests](https://github.com/golang/go/blob/master/src/crypto/tls/bogo_shim_test.go) in `crypto/tls`. Cost: whoever
  fetches the package fetches these too, as they did when the files lay elsewhere in the repository.
- **A script is one command, `<script> <hype> <folder>`, that builds what it needs, holds all that it can, and says what is wrong**, so a person runs by hand what CI runs. What a machine lacks is named by `--without <part>,<part>`, of a list that all of them share, and one passes
  over a part that it has no use for. Refused: options that some add and some leave out, by which each script is called in its own way; to look for what is there, by which a check that no longer runs is told by nothing.
- **A package may stand in the folder of another**, as those of `tests/` do: only `src` is read as a package's modules.
- **CI runs them on every system by one action, `.github/actions/library`, and each runs those that it can**, so a machine is made ready once, and a new script is a line there. `connect.py` runs on macOS as on Linux, as the code for sockets is another, and what needs Valgrind on Linux alone. Refused: a job for each package, or for each
  kind of them; a workflow at night, which tells of a mistake a day later.
- **What they compare with is fetched by its script, at a commit it names**, and not kept here. Who names `std` fetches every file
  of a commit, and Wycheproof's are 34 MB.
- **A script that writes a file of a package is in the package's `scripts/`**, and in `library/scripts/` where it writes for several: `unicode.py`, and `upstream.py`, which writes none. The file says which script
  wrote it.

## What is translated

- **`crypto` and `tls` are packages in this folder**, so what they need of `std`, of `core`, of the compiler or of each other is one commit with them, and a change
  of the compiler by which a secret decides a branch fails the CI of that change. Go has [`crypto/tls`](https://pkg.go.dev/crypto/tls) beside its compiler, and Zig
  its [`std.crypto.tls`](https://ziglang.org/documentation/master/std/). Refused: a repository of their own, by which a change of `std` that they need is two
  commits, and what the compiler makes of them is seen only later. Cost: one commit is of all of it, so whoever takes a mended hole takes what else is new in
  `std` and in the compiler.
- **Neither is a part of `std`**, so a program that names neither checks none of their lines.
- **A translation has no audit, and says so.** The README in its folder names the source, its commit and its audits, and that nobody has audited the
  translation.
- **It keeps to its source**: the same files, functions, names and order, so a reader compares the two side by side, and a change there is carried over. What
  differs, as a slice for a pointer or a named result for two, is listed in the README with its reason. Refused: code as Hype would have it, which nobody
  can compare.
- **It is held to more than its source's tests**: those run with the workspace's, and vectors, made inputs, other programs at the other end and Valgrind in a
  [job of CI apart](#its-tests-and-scripts).
- **The license is that of the source**, whose text each folder has, and the README of the repository names them.
