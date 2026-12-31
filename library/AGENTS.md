# Library

Packages kept beside the compiler, as the items the compiler finds in `core` and `std` change with it, as Rust and Zig keep theirs. [`core`](core/AGENTS.md) asks the system for nothing, [`std`](std/AGENTS.md) asks it, and the text of both is in the compiler. The others are ordinary packages, which a program elsewhere names by this repository and their folder: [`crypto`](crypto/README.md) is cryptography translated from Go's, [`tls`](tls/README.md) is rustls and webpki, translated, [`http`](http/README.md) is written from the RFCs, [`platform`](platform/AGENTS.md) declares what the systems have for windows and the GPU, [`window`](window/AGENTS.md) and [`gpu`](gpu/AGENTS.md) are what a program uses of them, [`linear`](linear/AGENTS.md) has vectors and matrices, [`args`](args/AGENTS.md) reads a command line, [`serial`](serial/AGENTS.md) writes values as text and bytes and reads them, [`compress`](compress/AGENTS.md) packs and unpacks bytes, [`archive`](archive/AGENTS.md) reads and writes tar and zip, and [`image`](image/AGENTS.md) reads and writes pictures. What of `core` and `std` a program sees is in [`DESIGN.md`](../docs/DESIGN.md), "Packages".

- **An intrinsic that a program names stands in the module it is named by**, as `size_of` in `mem` and `panic` in `panic`, and `intrinsics.hype` of each package has the others it needs, `pub`, so what both ask the compiler for is declared in both.
  - Refused: all of them in the one file, by which a program writes `core.intrinsics.size_of` or a name has two homes.
- **A program elsewhere names the packages by a commit of this repository**, as the [README](../README.md#use) shows.
- **A file that is translated names its sources and their commit**, `//! Go <commit>: <path>`, a line for each. `scripts/upstream.py` lists those that the newest release upstream has changed, once a day in CI: the change is carried over, or read and found not to matter, and the line has the newer commit then.
- **`export` is what a program names, and `pub` what a package's own files share**: `platform`, the pools, `big` and `decimal` export nothing, so no program depends on them.
- **An `export fn` names each effect, and what the package keeps to itself a set of them**, as `Web` of `http`. A caller of another package writes the names that it reads there, and cannot name the set.
- **An `export enum` that a system, a protocol or a later feature may extend is `@non_exhaustive`**, as `OpenMode`, `EntryKind`, `Streams` and the errors, as Rust's [`ErrorKind`](https://doc.rust-lang.org/std/io/enum.ErrorKind.html). One that stays closed though it looks as if it may grow says why in its comment, as `Ended`, `ChildRead`, `Ip` and `Ordering`; so does `StopError`, as a `_` outside would drop the child that a case gives back.
  - Cost: a `_` arm in each `match` outside.
- **Each effect of `std` that a test takes the place of has an implementation for that, exported beside it**, as `SetClock`, `GivenEnv`, `SeededRandom`, `KeptLog` and `World`, so no package writes its own. One that a test makes to answer from a script of its own stays with the test.
- **A private part is tested beside its code**, by a `test`; what a program sees of the library is a case of `tests/cases/run/`, which every compiler is held to and the interpreter runs too.
- **What allocates takes any allocator**, by the [design](../docs/DESIGN.md#allocators): `A: Alloc`. What it only reads may lie on another, `entry: &Entry<B>`. On the `Heap` alone is what cannot be asked for elsewhere:
  - What hands its heap on to an operation of an effect or to a function of a `dyn`, whose table has one function for every type, as `Tasks.each`, `Net.connect`, `TempFolder` and `Session`.
  - What a derived trait reads into a type of the program's, by `Decode` or `Args`. That type names its allocator itself, so the trait would need it as a type parameter, in each derive and each bound of every program.
  - The settings of `tls`, as `ClientConfig`, `ServerConfig` and `Trust`, and the sessions that they keep. One value of them serves every connection, on any thread, and outlives each.
  - What is never given back, for a reference that is `from static`, as the texts of `GivenEnv`. An arena would end under them.
  - What a connection of `http` holds, until it is [converted](../docs/proposals/allocation-failure.md) as that of `tls` is.
- **A type with an allocator writes `impl<A: Alloc> Eq for Entry<A> { }` and no `@derive(Eq)`**, which would ask `Eq` of the allocator too.
- **An `unsafe impl` of `Send` or `Sync` asks the same of the allocator**, as whoever shares the type asks it for memory.
- **What an implementation gives out, to be given back to it, keeps a reference to it**, as a `File`, each socket and a `Child` do, and as a connection of a database of a package's own is to. What is only read, as an `Instant` or an `Address`, keeps none. The compiler does not hold a type to it, as a file's number is a number to it.
- **A file that asks one system for something is under that system's condition**, and one file for each subject tells them apart: in `platform` that is `files.hype`, `threads.hype` and the like, and `net/calls.hype` for the sockets. The systems and those name each other's types in `platform/contract.hype`, so what a system does never asks through what tells it apart. What Linux and macOS do alike with files is `posix_files.hype`, above the two, which are left the calls and their layouts. What asks nothing of it is a file of its own with none, as `windows_command.hype`, so its tests run on any. `linked.hype` has none either, as the compiler names what is in it.
- **An effect and its types are in one file and what asks the system for them in another**, `fs.hype` and `fs/system.hype`, so `platform` names the types of the first and is named by the second alone.
- **A type has a `View` where it is one more way to hold what it gives**, as `Vec` a slice and `String` a text. One that means more, as a key or a signature, is asked for its bytes by name, so a reader sees where they leave it.
- **An error's text is short, in lower case, with no full stop**, as it follows `error: `.
- **An exported error is `@non_exhaustive`, has `Show` in words, and `Logged`**, so a program shows it to a person, `Log.error("not saved", (path:, error:))` takes it, and it gains a case with no program broken. `every_error_of_the_library_is_shown_and_logged` of the harness holds each to it.
  - `StopError` has none of the three, as it holds the child, which no trait shows; the error in each of its cases has them. `WaitError` stays closed, by [its notes](std/src/tasks/AGENTS.md).
- **A call that fails leaves what it was to change as it was, or its error stays**, and its comment says which: `ZipWriter.add` may be asked again, and each `step` of an `Unpacker` gives the error from there on. An error that holds another's gives `OutOfMemory` as its own, by a `From` that every place uses. A test has `FailingAlloc.each` refuse each block in turn.
- **An error of the system is turned to "nothing there" by the case that says so, and never by `_`**, as `Err(.NotFound) => None`: a file that may not be read is no missing one.
- **One thing has one word in every package**: `finish` ends a digest or an encoder and gives what came of it, `bytes_max` is the most bytes that a call takes or gives, and the field of an error that holds another is `error`.
- **Options and limits are given by value**, a struct that is `Copy` and whose fields have defaults, so a call reads `ReadLimits(bytes_max: 100_000)` and no `&`.
- **A limit is stated in what it protects**: bytes that are held, bytes that are copied, or time in all, as `ReadLimits` of `image`. An input gets past one that counts something else by costing what is not counted.

## Its tests and scripts

- **What holds a package to another program stands in the package's `tests/`**: `<name>.py`, and beside it a folder `<name>/` with the programs it runs, `ours/` being what is written over the package and `peer/` the other one. The packages there are members of the workspace, so the gate checks them, and CI runs the scripts, as a developer's machine needs neither Go nor the network for the gate. The user's choice, as Go has its [shim for BoringSSL's tests](https://github.com/golang/go/blob/master/src/crypto/tls/bogo_shim_test.go) in `crypto/tls`.
  - Cost: a mistake that only the comparison finds is told by CI alone.
- **A script is one command, `<script> <hype> <folder>`, that builds what it needs, holds all that it can, and says what is wrong**, so a person runs by hand what CI runs. What a machine lacks is named by `--without <part>,<part>`, of a list that all of them share, and one passes over a part that it has no use for.
- **What a README shows is in a package too**, `tests/readme` of its own, as it stands there, and `what_a_readme_shows_compiles` of the harness has both checked. It is no member of the workspace, as a README shows what a program's own `package.hon` allows.
  - Refused: a program made of the blocks themselves, which would need marks in the README for what is around each.
- **A package may stand in the folder of another**, as those of `tests/` do: only `src` is read as a package's modules.
- **CI runs them on every system by one action, `.github/actions/library`, and each runs those that it can**, so a machine is made ready once, and a new script is a line there. `connect.py` runs on macOS as on Linux, as the code for sockets is another, and what needs Valgrind on Linux alone.
- **What they compare with is fetched by its script, at a commit it names**, and not kept here. Who names `std` fetches every file of a commit, and Wycheproof's are 34 MB.
- **A script that writes a file of a package is in the package's `scripts/`**, and in `library/scripts/` where it writes for several: `unicode.py`, and `upstream.py`, which writes none. The file says which script wrote it.

## What is translated

- **`crypto` and `tls` are packages in this folder**, so what they need of `std`, of `core`, of the compiler or of each other is one commit with them, and a change of the compiler by which a secret decides a branch fails the CI of that change. Go has [`crypto/tls`](https://pkg.go.dev/crypto/tls) beside its compiler, and Zig its [`std.crypto.tls`](https://ziglang.org/documentation/master/std/).
  - Refused: a repository of their own, by which a change of `std` that they need is two commits, and what the compiler makes of them is seen only later.
  - Cost: one commit is of all of it, so whoever takes a mended hole takes what else is new in `std` and in the compiler.
- **Neither is a part of `std`**, so a program that names neither checks none of their lines.
- **A translation has no audit, and says so.** The README in its folder names the source, its commit and its audits, and that nobody has audited the translation.
- **It keeps to its source**: the same files, functions, names and order, so a reader compares the two side by side, and a change there is carried over. What differs, as a slice for a pointer or a named result for two, is listed in the README with its reason.
  - Refused: code as Hype would have it, which nobody can compare.
- **It is held to more than its source's tests**: those run with the workspace's, and vectors, made inputs, other programs at the other end and Valgrind in [scripts that CI runs](#its-tests-and-scripts).
- **The license is that of the source**, whose text each folder has, and the README of the repository names them.
