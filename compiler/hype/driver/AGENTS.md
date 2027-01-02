# The driver

The command line, and the order the stages run in: which commands there are, what each reads, builds and starts, and what it says. The files of a build and what is fetched are [`packages`](../packages/AGENTS.md)', and what runs a test or a bench is [`testing`](../testing/AGENTS.md)'s.

- **`check` and `build` tell by `--metrics`, which no help names, what each stage took**, in lines behind all else on the standard error, which the harness [collects](../../../tests/harness/AGENTS.md#where-the-time-goes). The packages between say only which stage begins, by the effect `Metrics`; the files are counted by `CountedFs` of `std`, and the heap by an [option of `std`](../../../library/std/AGENTS.md) that the workspace sets.
  - Refused: a build of the compiler that measures itself, which is not the one that is slow.
- **All is counted whether it is told or not**, as each function that uses `Fs` is compiled for each implementation of it: with a second one the compiler was [5% larger](../../../docs/research/2026-12-28-metrics.md).
- **A command changes a manifest as text**, at the places its tree gives, and `fmt` lays it out, so what a person wrote beside an entry stays. Every text of an `update` is made, and each release read, before a file is written, so one that cannot be used changes nothing.

## What the compiler made

It keeps what it found right, built and saw pass, and takes it again where nothing that it was made of has changed, in `made/` beside what was fetched. `Made` says what a command takes and leaves, `MadeStore` of [`packages`](../packages/AGENTS.md#the-folder-of-what-was-made) has the files, and `package_key.hype` the keys. The numbers and what others do are in [the research](../../../docs/research/2026-12-26-compiler-cache.md).

What is kept:

- **The trees of the `core` and of the `std` that the compiler holds are kept**, by its build alone, as parsing those 54,000 lines was [two thirds of a small check](../../../docs/research/2027-01-02-kept-trees.md). They are taken behind the answer that is known, where there is one, which reads none of them.
  - Every command takes them, `check --dump` and `check --stdin` too: a tree is no answer of a check, and `held_trees.hype` holds each that is kept to the one that is parsed. `--stdin` keeps none, as its files are only read.
  - Where an editor has another text of a file of it, that library is a package like any other: it is parsed, and its key is made of its files.
  - Refused: a process that stays for many checks, which is some 10 ms faster still, as what one check leaves behind could reach the next; the trees in the executable, as the compiler that builds it may have another form of them.
  - Refused: what is declared of it kept as well, 18 ms more, as the numbers in a program go by its own packages first.
  - Cost: 8 MB in the cache for each build of the compiler.
- **A dependency that is known to be right has its bodies checked as they are reached**, as those of the compiler's `core` are, and its defaults that reflect too, so instances, layouts and errors have one rule. That takes off [a quarter to four fifths](../../../docs/research/2026-12-26-compiler-cache.md#with-what-was-checked-and-built) of a build.
- **The record of a dependency has its bodies as they were checked, and a build [takes them](../sema/AGENTS.md#the-bodies-of-a-dependency-that-is-right) in place of a check.** The editor leaves them too, as the build after it finds the record there. Read whole, by a thread for each package, as its checksum is of all of it.
  - Cost: 1.7 MB for `std`, 5.6 for the largest package here.
- **The compiler's `std` is checked whole once, where what is found is kept**, and with no cache as it is reached: a build of a program is no place to look for its errors, and later ones take its bodies.
- **Nothing kept is taken where two packages declare one name**, as a kept body has other packages by their names. The program has that error in any case.
- **A package is recorded only where its check is whole and tells nothing**: every body, every default and every instance its own bodies reach, with no error and no warning. So nothing is kept of what was told, and what is wrong is told each time.
- **One that is asked for and one that is a dependency have two records**, as the warnings of a dependency are told to nobody. Each that is asked for has its own, so an edit of a member of a workspace checks it and those that depend on it: [a tenth to a half](../../../docs/research/2026-12-29-records-of-packages.md) of what a check of all takes here, but for `std`. All of them together have one more, by which a check that has nothing to do reads no other. The key of one says beside its files what its workspace's file does and whether it is asked for alone, by which it is named.
  - Cost: beside an error anywhere none of these is recorded, as what an instance has wrong may be told in another package than the one that asks for it.
- **No shader is kept**, as writing them is [4% of a build](../../../docs/research/2027-01-01-gpu-fn-measured.md#in-a-build) of a program that is little else.
- **The packages of a program are in one order whatever is asked for**, by how many packages in a row each depends on, the most first, and then by name, `core` last. So the bodies that a build of one program left are taken by a check of the workspace, and by a build of another program. The bootstrap has the same order, as errors are told in it.
- **A check leaves no bodies of what is asked for**, and takes those that a build left. The user's choice.
  - Refused: bodies left by each check, by which an edit of one package here writes megabytes in place of a kilobyte, and a check after it is no faster than after a build.
- **The record of a dependency has the effects it uses**, as `allow_effects` is held to every body, reached or not.
- **A dependency is recorded though the program has an error**, where its own check and those of what it depends on have none.
- **The list of the tests of a package is kept with it**, so a run that is asked for again takes it, runs what uses an effect by the executable that is there, and checks nothing. Of a package that is right only what its executable starts at is checked, and that only where the executable has to be built.
- **An executable is known by its size and time**, unlike a source: the record has those of the file that the compiler wrote, taken before it was put in its place, so only a program that writes that path within the same tick, and as many bytes, is missed. The [files of packages](../../../docs/DESIGN.md#packages) beside it are in the record too, and one that is gone, or is another by now, has the program made again, with its files. There is one record a path, so building another version and then the first again finds no old one. One that is as it was written is left alone, whoever may run it by now.
- **What is still being written lies in a folder beside its place**, and is moved there when it is whole.
  - Refused: the library's `TempFolder`. On Windows a file keeps the rights of the folder it was made in, so a program, and a cache that several people share by `HYPE_CACHE`, would be the one user's alone.
- **No other entry has a path, or a name of a machine or a user**, so two checkouts share all.

What a key is made of:

- **The content of the files, always read and hashed**, of the bytes that the check gets.
  - Refused: a file's size and time, as Zig asks for, where an edit within one tick of the disk's clock gives a wrong program.
- **The compiler by the build id that the linker gives every executable**, which it reads of itself, first of all. One with no such id, as the bootstrap builds the first `hype` for Linux, takes and keeps nothing.
  - Cost: on macOS and Windows one that is replaced between its start and that moment is taken for the new one.
- **The release that a package is of**, as a panic names it, in the bodies that are kept and in an executable.
- **The target, whether a program, tests or benches are built, the value of each option by the text that sets it, and the keys of the package's dependencies**, `core`'s among them, which itself is made without its own.
- **An entry ends with a checksum of its bytes and with the whole key.** One that is cut short, damaged or of another key is a miss, told to nobody and written again. The checksum is the 64 bits that a `Map` hashes by, as it is held against accidents alone: [ccache](https://github.com/ccache/ccache/blob/master/src/ccache/core/cacheentry.hpp) has XXH3 there.

Tests:

- **A test that passed is not run again where nothing it is made of has changed and it uses no effect but `Random`**, whose numbers come from its name and the seed. Go has to watch which files a test asks for; here its head says that it touches none.
  - Cost: a test over `unsafe` code that asks the system and does not say so is taken to pass until its code changes.
- **What passed is kept where the executable is still the one that was built once the last test ended**, as each test starts by its path, where another build may put its own meanwhile. That is told.
- **What is kept is asked for once a package, before the check**, as another run may change it in between.
- **Only what passed is kept**, by the package's key, `--seed` and `--times`. One that failed runs again, with its search for a smaller case, and one that fails under `--rerun` leaves the list. Benches are never taken, only their build.
- **The line says `(cached)`, and the summary how many**, as who doubts a test has to see that it did not run. `--rerun` runs them all the same, Gradle's [word](https://docs.gradle.org/current/userguide/command_line_interface.html).

- **The editor takes and leaves which packages are right**, dependencies and those that are asked for, by the same keys as `hype check`, so each has the other's. It reads a record once while the key stays. A program that it tries a change in takes for right [what the one before did](../lsp/AGENTS.md) and still has the key of, and nothing else from the cache, or the two would not know the same names.

What takes nothing from it: the bootstrap; and, but for the trees of the library, `check --dump` and `check --stdin`, which hold the two compilers together. `build` takes nothing for right of the package it builds but that nothing has to be built, as the bytes go by the order in which bodies are checked. `build --verify` takes which dependencies are right, and neither a program nor a checked body, so each body it reaches is checked and each function built and held to the rules. The harness holds a build that takes the bodies to one that does not, case by case, and `kept.rs` one with nothing kept at all. The bytes of what is built are those of a build with nothing kept, which [the harness](../../../tests/harness/AGENTS.md) holds for the programs of the repository and for changed copies of the cases.
Cost: a difference is told by the executable and not at its body.
