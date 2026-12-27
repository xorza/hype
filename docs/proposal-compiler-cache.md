# The compiler's cache

The compiler keeps what it made of a package, a function and a test, and takes it again where nothing it was made of has changed: in one folder for all projects of a person, of a size that is limited. The measurements and
what others do are [here](research/2026-12-26-compiler-cache.md).

## Why

A build of a small program spends 0 to 3 ms on the program, and nearly all of its 420 to 2,170 on its dependencies, whose every body is proved right again. A build of the compiler takes 7 s after any edit, though over 99% of its functions come out the same.

| ms | `tour` | `echo` | `triangle` | `server` | the compiler |
|---|---|---|---|---|---|
| Today | 424 | 605 | 1,195 | 2,167 | 6,993 |
| With a record that each dependency is right, measured | 105 | 321 | 536 | 1,340 | 5,091 |
| With all of this proposal, after a small edit, my estimate | below 60 | 100 to 200 | 150 to 300 | 300 to 600 | 1,500 to 3,000 |

## What it looks like

```text
$ hype cache
/home/mona/.cache/hype
made by the compiler    1.2 GB of 5 GB
fetched                 12 MB, outside the limit
$ hype cache --limit 10GB
$ hype cache --clear
$ hype test --rerun
```

```text
test world.map: a row is read ... ok (cached)
test world.map: a map is saved ... ok

2 tests passed, 1 of them cached
```

Nothing else is new to a person: `check`, `build`, `run`, `test` and `bench` print and write what they do today, sooner.

## What is kept

| Entry | Holds | Is named by |
|---|---|---|
| A package found right | Each effect of another package that it uses, and where first; its tests in order, each with how it runs and whether it has effects | The package's key |
| A program built | The key it was built by; the size and the time of the executable and of its debug file | The path of the executable |
| Machine code | Functions, each under its own key | The compiler, the target, the package, and the hash of the file |
| Tests that passed | The names of those that passed and use nothing outside | The package's key, `--seed` and `--times` |
| Code whose test passed | The keys of the code that passed tests reach, 4,096 at most, the newest | The compiler, the target, the package |
| A package's checked form | Declarations, bodies as generic `Mir`, comptime values | The package's key |

**A package's key** is the SHA-256 of: the compiler's build id; the target; whether a program, tests or benches are built; the package's name; the hash of its files, its manifest among them, and its [`assets/`](proposal-embed.md) once there are any; the value of each of its options; the name and key
of each of its dependencies; and whether it is asked for or a dependency. One that is asked for has the text of its workspace's file too. Packages depend on each other in no circle, so each key is made after those it needs.

**A function's key** is the SHA-256 of the compiler's build id, the target, and the function's sealed form: all that its machine code is written from.

## The shape

```text
command -> graph (manifests) -> texts -> package keys -> asked for already? -> done
                                              |
                                              v
          parse -> declarations -> what the program reaches -> proof of each package with no record -> report
                                              |
                                              v
          functions -> sealed forms -> taken or written -> link -> executable -> record -> hype run -> total, trim
```

In the driver:

```text
made_store.hype     struct MadeStore { heap, folder: String, limit: ByteSize, written: u64 }
                      take(self, kind: MadeKind, name: Key) -> Option<Vec<u8>>      a miss for whatever is wrong
                      keep(self, kind: MadeKind, name: Key, bytes: &[u8])           what fails is told to nobody
                      files(self, group: Key) -> Vec<Key>                           the function files of one package
                      end(self)                                                     the total, and the trim where it is due
build_id.hype       of_this_compiler() -> Option<BuildId>                           from the head of its own executable
made_key.hype       struct Key { digest: Digest }; KeyWriter puts each part after its length, so no two lists run together
made_trim.hype      leaving(entries: &[MadeEntry], limit: u64) -> Vec<usize>        no I/O: which leave
cache_run.hype      hype cache
package_texts.hype  the files of each package, read and hashed, not parsed: the first half of today's loader
package_key.hype    keys(graph, texts, build: BuildKey) -> Vec<Key>                 by the node of the graph
package_proof.hype  struct PackageProof { effects: Vec<ProvenEffect>, tests: Vec<ProvenTest> }
built_program.hype  struct BuiltProgram { key: Key, executable: Written, debug: Written }; Written { size, modified }
passed_tests.hype   struct PassedTests { names: Vec<String> }; struct PassedCode { keys: Vec<Key> }
```

- **`sema` is told which packages are proven, and gives what it proved**: `Program.proven: Set<PackageId>`, which `is_brought` asks beside `core`, and `proofs: Vec<PackageProof>` after the check. It does no I/O and knows no key.
- **`codegen` has `SealedFunction`**, in a file of its own: the form, a table of what it names, and each fact that is asked of the program today. `Compiler.compile` is given a `&dyn CodeStore`, which the driver implements over the store: `take(key) -> Option<Stencil>`, `keep(key, &Stencil)`.
- **A `Stencil` is what a thread writes for one function today**: bytes, links, lines, scopes, variables, spans, saved registers, returns. Where it names something, it has the place in the sealed form's table and no id of a program.
- **Entries are written with `hype.serial`'s `packed`**, which the compiler's `lsp` has already. Refused: a form by hand.

## Decided

What is kept:

- **A dependency known to be right has its bodies checked as they are reached**, as those of `core` are, in `is_brought`'s one place, and its defaults that reflect too. So instances, layouts and errors need no second rule. Refused: the checked
  form first, which is far more to build, where this alone takes off a quarter to three quarters of a build.
- **A package is recorded only where its check is whole and tells nothing**: every body, every default and every instance its own bodies reach, with no error and no warning. So nothing has to be kept of what was told, and what is wrong is
  told each time in today's words. An error is still found by the first check of a package, reached or not, as the [roadmap](roadmap.md) has it.
- **What the program reaches is checked first, whatever is recorded, and what is left of each dependency is proved after it**, those it depends on before it. So the order is the same with a record and without one, and what is made of the order is too: the numbers of
  `T.id`, and the frame of an `async fn`, which has room for each function that a table of its `dyn` names. In a copy of the compiler this gave [the same code and data](research/2026-12-26-compiler-cache.md#the-order-of-the-checks) with every dependency taken as proven and with none, for the five programs above. Refused:
  dependencies first, as this proposal had it, by which a frame of `tour` has 18,056 bytes without the records and 17,464 with them; numbers of `T.id` made of a hash, which mends one of the two.
- **A debugger is told of the types that were laid out before the proofs**, as `server`'s debug file was the one thing that differed: a proof laid out a type that the program only points to. The build id is made of that file, so it differed too.
- **A dependency is recorded though the program itself has an error**, where its own proof and those of what it depends on have none. Refused: to record at the end of a check with no error, by which `std` is proved anew at each run while a person mends a mistake.
- **A package that is asked for and one that is a dependency have two records**, as the warnings of a dependency are told to nobody: a record made of it so would hide them where it is asked for.
- **The record has the effects a package uses**, as `allow_effects` is held to every body of a dependency, reached or not. Where one is refused, the error names the place from the record.
- **Machine code is kept by the function, by all that it is written from**, as Cranelift does. What an inlined callee, an option or another package changes in a function shows in its form. Refused: by its name and the packages it is of, as a function called once
  goes into its caller, so its code depends on the whole program; to drop that rule for more hits, which makes programs slower.
- **Code generation is given the sealed form and no `&Program`**, so that what is not in the key cannot be read, by its signature. Today it asks the program for signatures, representations, linkages, the libraries of external functions, the lines of panics and the places of steps beside the form. Refused: a
  list of these kept by hand beside the key, which the next one asked for would be missing from.
- **A stencil names things by their place in the sealed form's table**, as Cranelift's do, and the table's entries go into the key by their paths and contents. So nothing kept has an id of the program that made it. Lines are counted from the start of the function they are of; the text of a panic's line has its number, so a
  function that may panic is written anew when it moves.
- **`test_assert` needs nothing of the cache**: whether tests are built is in each key of a package, and in a function's by its form.
- **A cache never changes what is built.** The bytes of an executable are those of a build with nothing kept, and no option of the optimizer depends on it.
- **The numbers of `T.id` and the ids of tables are never kept as such**: a checked form names what is outside its package and counts what is inside, as Clang's [modules](https://clang.llvm.org/docs/PCHInternals.html) and rustc's metadata do, and is decoded as
  it is asked for. Refused: a picture of the whole `Program`, which is quicker to write and read, but is shared only by projects with the same dependencies in the same order.
- **There is still no framework of queries**, as [`ARCHITECTURE.md`](../compiler/hype/ARCHITECTURE.md) has it. Entries are of packages, functions and tests, which the language keeps apart.

What a key is made of:

- **The content of files, always read and hashed**, of the bytes that were read for the check and never of a second reading. Refused: a file's size and time in place of its content, as Zig asks for, where an edit within one tick of the
  disk's clock gives a wrong program. Cost: some 35 ms for the compiler's 7 MB with one thread, and less with several, as each file has its own hash already.
- **The compiler by the build id that the linker gives every executable**, a hash of its bytes, which it reads of itself. Refused: its version, which two builds of one commit's changes share; a hash of its file at each start, 11 MB. It takes `Env.executable(heap)` in `std`, the path of the program that runs, as Rust's
  [`current_exe`](https://doc.rust-lang.org/std/env/fn.current_exe.html) and Go's [`os.Executable`](https://pkg.go.dev/os#Executable). It is read first of all; cost: on macOS and Windows, a compiler replaced between its start and that moment is taken for the new one. One with no such id, as the
  bootstrap builds the first `hype` for Linux, takes and keeps nothing.
- **An effect, an instance or a type goes into a key by its path and its arguments**, never by an id.
- **No path, name of a machine or user**, so every project has the hit, and two checkouts of one. The record of a built program alone has a path, as it is about that file. There is one for each path, written after the executable, so building another version and then the first again finds no old record.
- **The executable is known by its size and time**, unlike a source: the compiler wrote it and then the record, so only another program that writes that very path within the same tick, and as many bytes, is missed.
- **The whole key stands in the entry too**, with a hash of what follows. An entry that is cut short, damaged or of another key is a miss, is told to nobody and is written again. Refused: an error, as for a
  [fetched package](../compiler/hype/driver/AGENTS.md), where nobody can make it again without a network.

Tests:

- **A test that passed is not run again where nothing it is made of has changed and it uses no effect but `Random`**, whose numbers come from its name and the seed. Go has to watch which files and variables a test asks for. Here the head
  of a test says that it touches none, and that is so for 971 of the 1,121 tests of this repository. One that uses `Fs`, `Net`, `Clock`, `Env`, `Tasks` or `Threads`, or an effect of a package's own, runs each time. A test cannot give itself the system's in secret, as those types are private to `std`, but for a few that `std`'s own tests can name.
- **An external function is trusted to declare its effects**, as [`DESIGN.md`](DESIGN.md) has it. Cost: a test over `unsafe` code that asks the system and does not say so is taken to pass until its code changes.
- **Where all the tests asked for are recorded, nothing is built.** Else the executable is, and those alone run that are not. This is most of the gain, as the build is most of what `hype test` takes. A package with a warning has no record that it is right, so it is checked, and its warnings are told, before its tests are taken.
- **After an edit, a test is known by the code it reaches**: the keys of every function and the data that it can call, from the test on. So an edit of one function runs the tests that reach it.
- **Only what passed is kept.** One that failed runs again, with its search for a smaller case. `--seed` and `--times` are of the key, as they change the numbers.
- **The line says `(cached)`, and the summary how many**, as a person who doubts a test has to see that it did not run.
- **`hype test --rerun` runs them all the same**, and keeps what passes. Go has [`-count=1`](https://pkg.go.dev/cmd/go#hdr-Testing_flags) for it, Bazel [`--cache_test_results=no`](https://bazel.build/docs/user-manual), Turborepo [`--force`](https://turborepo.com/docs/reference/run), and Gradle this
  [word](https://docs.gradle.org/current/userguide/command_line_interface.html). Refused: `hype cache --clear` for it, which takes from every project.
- **With `--only`, the names that pass are added to those of the entry**, and a name that no test has is told from the list of the package's proof, in today's words.
- **Benches are never taken from the cache**, only their build.

The folder and its limit:

- **The folder is today's, one for all projects**: `made/` beside `repositories/`, or below `HYPE_CACHE`. It has a [`CACHEDIR.TAG`](https://bford.info/cachedir/), so a backup leaves it out. Refused: a cache in each project beside it, as Zig has, two places to
  look in and to trim.
- **5 GB, as ccache has, and `hype cache --limit` for another**, in MB or GB of 1,000, kept in a file of that folder, so it holds for every project and shell. A limit of 0 keeps nothing, which is how the cache is turned off. Refused: a variable beside
  it, a second way to say one thing; a share of the disk, as Xcode's, which nobody foresees.
- **What was fetched, packages and [files by address](proposal-package-files.md), does not count, and is never taken away by it**, as the place it came from may be gone and a build may have no network. `--clear` leaves them too. Refused: one limit for both, as what cannot be made again would leave for what can.
- **There is no index.** An entry's name is its key, so to find one is to open a file, and its size and the time of its last use are what the file system has of it. Go, ccache and Bazel's cache on disk do so. Refused: a database of what was used when, as [Cargo](https://github.com/rust-lang/cargo/blob/rust-1.80.0/src/cargo/core/global_cache_tracker.rs) has in
  SQLite for its packages, which needs a lock and a dependency, and is wrong once somebody takes a file away.
- **What was used longest ago leaves first, until four fifths of the limit are left.** Refused: an age, as Go's 5 days, by which a cache within its limit still loses what somebody comes back to.
- **The time of use is the time a file was changed, which the compiler sets itself** on a hit, where it is more than an hour old, as Go and ccache do. So a disk mounted with `noatime` or `relatime` changes nothing: the time a file was read is never asked for. It takes `File.set_modified(time)`, which `std` has.
- **One small file says when to look at the folder.** A command that wrote entries appends a line to `made/written`: how many bytes, each file's rounded up to 4 KiB, as a small one takes that on the disk. The system puts each such write [at the end](https://pubs.opengroup.org/onlinepubs/9799919799/functions/write.html),
  so none is lost between two commands. Where the lines add up to more than the limit, a line cannot be read, or the file is over 64 KiB, the command lists the folder, takes away, and writes the file anew with the one number it found. A line that is added at that moment is lost, and the next look finds what it was for. Refused: a number that is read, added to and written back,
  which two commands at once lose; every folder listed after each build, 27 ms for 20,000 files.
- **It is done last, when the executable is there and the program of `hype run` has ended.** The command itself ends later by it: some 1.4 ms for each thousand entries, so 30 ms for 20,000, and up to 1.7 s at the most that 5 GB can hold, 1.2 million files of 4 KiB. After one that took away, a fifth of the limit has to be written before the next.
  Refused: a process left behind, which outlives the command that a person sees end. The limit may be passed by what the commands that run at that moment write.
- **An entry is written beside its place and moved there, and nothing is locked**, as with fetched packages. Two commands may make one entry twice, and it is the same. One that is taken away under another command is a miss; on Windows one that
  is open stays until the next time.
- **Functions lie together, a file a build for each package**: what of a package's functions the build made anew. A function is of the package that depends on the others among those of its definition and its type arguments: `Vec<World>` is `app`'s, `Vec<u8>` is `std`'s or `core`'s, whoever asks for it. Where neither depends on the other, it is of its definition's.
  So what projects share lies in the shared files, and they do not fill with what is one project's.
- **A package has 8 such files at most, of 16 MB together**: the next build that adds one joins them, first what it used, then the newest, until 16 MB are full. Refused: a file a function, 4,155 to open for the compiler; one file for all, as a database, which needs a lock and gives no room back as entries leave.
- **Such a file begins with the list of its functions**: each one's key, place and hash, and a hash of the list. Only the list and what is taken are hashed, as 16 MB would take 80 ms.
- **Nothing is compressed**, as reading and a hash are most of what a hit costs. To look at again when there is a `zstd` in the library.
- **A cache that cannot be written is no error**: a full disk, a folder with no right to write. The command does its work without it. Fetching goes on to report it, as there nothing works without.

What is not in it:

- **The editor keeps what it has in memory, and takes nothing from here**: it wants what each name stands for in every body, which no entry has.
- **The bootstrap has none**, as it has no tool of the language. `check --dump` and `build --verify`, which hold the two compilers together, take nothing from it either.
- **No cache over a network**, for a team or for CI. Keys have nothing of a machine, so one can come. What it takes is trust in who writes to it, a question of its own.

## How it is held to be right

A wrong hit gives a wrong program and says nothing, which is why Rust had to turn its own off. So:

- **A build with everything kept gives the bytes of a build with nothing kept**, for each program of the repository, the compiler among them, and each case of `tests/run/`.
- **So does a build with what was kept of another version**: the harness has [changed copies](../tests/harness/AGENTS.md) of the cases, and each is built after the one it was made from, in one cache, and compared with a build of its own in an empty one. What is
  told of the ones that are refused is compared too.
- **Each part of a key is shown to matter**: two builds that differ in it alone, the target, an option, `test`, a dependency's text, the compiler, have two keys, and two folders with the same text have one.
- **A change to the order of the checks is held by the same comparison**, with the records of some dependencies and not of others: none, all, and each one alone missing.
- **The gate starts with an empty cache of its own**, which its tests then share. So it never reads a person's cache, and `std` is checked once for the many cases that check it in each run now.

## Decisions

Taken as the steps were built:

- **What the backend starts at is a root of the program**: the start, the lock of a panic and the two of a linked thread are checked with it, as code generation asks for them by their `@lang` and no body calls them. They come after all that the program reaches, in the bootstrap too, or which call is past the bound on instances would depend on what they have of `core`.
- **An entry ends with the hash of its bytes and its key**, so what is taken is the file's own bytes, cut off there. Refused: both at its start, by which the bytes are copied.
- **The store has the limit and the files, and no build id**, as `hype cache` works with a compiler that has none. Whoever makes a key asks for the id.
- **`made/` has the `CACHEDIR.TAG`, not the folder above it**, as what was fetched may not be there to fetch again, which a backup is for.
- **A limit that cannot be read is an error of `hype cache`, and keeps nothing for the other commands**: a person may have set it to 0.
- **All that is asked for has one key together**, and its record says that nothing is told of it. Refused, for now: a record for each member of a workspace, by which an edit of one leaves the others unchecked, as what a member is told depends on who asks for it.
- **A package's key has that of `core`, and what `core` itself depends on has it made without it**, as `core` is seen there too and a key cannot be made of itself.
- **An option is in the key by the text that sets it**, where a file does, as the manifest of the package has the other. So the same value from two files is one, and `2` and `0x2` are two.
- **An executable that is as it was written is left alone, whoever may run it by now**: the mask of this command is not that of the one before, and `std` tells no mode of a file. To take it away builds it anew.
- **What is wrong with a program does not keep its dependencies from being recorded, but where it keeps them from being checked**: with an error of syntax none is, and an error that leaves out the frames of `async` functions leaves out the packages of these.
- **The list of the tests is kept with what is asked for, and not with each package's proof**, as `hype test` needs those of the packages it is asked for, and these have no proof. So a run that is asked for again takes the list, runs what uses an effect by the executable that is there, and checks nothing.
- **The tests that passed are kept by their package's key alone**, so `hype test` of a workspace takes what a run of one member kept. One that fails under `--rerun` leaves the list.

## The plan

Each step leaves the gate green. Those marked *shape* change nothing that a person sees. The numbers of the table above are measured again after 6, 7 and 8, and a step that does not pay is not taken further. Steps 6 and 7 come after steps 3 and 4 of the
[optimizer](proposal-optimizer.md), as both change the same files.

6. **Machine code by the function.** First, as *shape*, `SealedFunction`, with code generation reading nothing else; then the stencils, their files and how they join. It saves up to 0.7 s of the compiler's build.
7. **The optimizing.** A function's key before it is made of its first form, of whether each callee is called once or is part of a ring, of its size, and of the finished keys of those callees that may go into it. These come first already, and still do where the [optimizer](proposal-optimizer.md) has no layer wait for another. That is up to 1.4 s more.
8. **Tests that passed, by the code they reach**: the keys of every function and the contents of all data and tables from the test on. After 6.
9. **The checked form of a package.** Before it is built, what of the 1.5 s of checks and the 0.3 of parsing and declarations it saves is measured on `std` alone, with the time to decode it, and its shape is proposed then. Files parsed by several threads are tried first, as that needs no cache.

When it lands, the decisions go to [the driver's notes](../compiler/hype/driver/AGENTS.md), `hype cache`, `--rerun` and the word `(cached)` to `DESIGN.md`, and the line of `ARCHITECTURE.md` on incremental rebuilds is written anew.
