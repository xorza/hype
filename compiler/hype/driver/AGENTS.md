# The driver

The command line, the files, the processes, and the packages of repositories. What a manifest means and which release
of a package is taken is [`manifest`](../manifest/)'s, which does no I/O: it says what it has to read next, and is given it.

- **The graph is made of manifests alone, before a module is read**: which release of a package is taken is known once
  all are. Where no package is of a repository, a manifest that cannot be read is told in the order the bootstrap tells
  it, when its turn to be loaded comes.
- **A cache of content, by its hash**: `repositories/<hash>/`, with the `.hype` files alone. A package that is there needs no
  network, no `git` and no question of where it came from, and nothing of a stranger's but text is written. It lies where
  the system keeps what may be lost, by `std.folder`, or in `HYPE_CACHE`. Refused: a folder a repository and version, as Go's. Cost: nothing
  is taken away; the folder may be deleted at any time.
- **A kept package is held to its hash as it is read, and one that was changed is an error that names the file**, and says
  which folder to delete: the list that the hash is of lies beside the files, as the
  [`.cargo-checksum.json`](https://doc.rust-lang.org/cargo/reference/source-replacement.html) of a vendored folder. SHA-256 of
  4.5 MB takes 23 ms on a high-end laptop processor. Refused: to fetch it again unasked, which needs a network and loses an
  edit made there without a word; files that are only read, as [Go's](https://go.dev/ref/mod#module-cache), which stops an
  editor and neither a file taken away nor one cut short.
- **A source, a manifest and an executable are written beside their place and moved there**, so whoever opens one has what was
  there or all of the new one, and a full disk loses nothing. A source that another program wrote since it was read stays.
  Refused: written over in place, as `rustfmt` does, where a write that fails leaves a file cut. What a person writes goes by
  `Fs.replace`, which keeps its mode and flushes it; an executable can be made again and is not flushed.
- **What is kept is written beside its place and moved there**, so two runs at once do no harm. Refused: a lock, which the
  library has none of, and which a run that was killed leaves.
- **What the system refuses is an error at once**, as a wait hides what is wrong. Refused: to ask again for a while, as
  [Go](https://tip.golang.org/src/cmd/internal/robustio/robustio_flaky.go) does on Windows. Cost: a program that looks for
  viruses may hold a new package open there, and what fetched it is then run again.
- **What is written beside a place has a name no other run had**, by the clock. Refused: names counted from 0, where runs at
  once take away and make the same one: Windows
  [keeps a folder](https://learn.microsoft.com/windows/win32/api/fileapi/nf-fileapi-removedirectoryw) that is taken away until
  every program has closed it.
- **No repository is kept**, but the answers to which commit has which in its history, by the ids of both, which are true for ever, and which commit a tag named when
  what it held was fetched, as a tag may be moved. Refused: a history asked by the name of a tag, which may be another commit than the one whose files are kept; a bare
  repository beside the packages, which two runs would write to at once. Cost: commits of one repository are fetched anew
  for each new question.
- **Bytes come from `git show` of the objects' ids**, never from a checkout or an archive, whose bytes depend on the
  machine. Refused: `cat-file --batch`, which has to be written to, as `Child` cannot.
- **`git` runs with a short list of what it may do**: transports `https` and `ssh`, unless the user's
  [`GIT_ALLOW_PROTOCOL`](https://git-scm.com/docs/git#Documentation/git.txt-GITALLOWPROTOCOL) says otherwise; no
  prompt, `ssh`'s among them and a window for a password, no hook, a person's own among them, no submodule, and an end to a connection that stands still. Its words are printed whole, in the
  person's language, with what would move a terminal's cursor shown by its number, as a server's are among them. Refused: `LC_ALL=C`, which takes that language. Cost: a `GIT_ASKPASS` that gives a password with no window is not run; a
  [credential helper](https://git-scm.com/docs/gitcredentials) is.
- **`git` gets none of the variables of a repository, and those of a person**: the first are [what it lists itself](https://git-scm.com/docs/git-rev-parse#Documentation/git-rev-parse.txt---local-env-vars),
  held by a test, with `GIT_NAMESPACE` and `GIT_QUARANTINE_PATH`; but `GIT_CONFIG_PARAMETERS` and `GIT_CONFIG_COUNT` stay, as a person's `insteadOf` comes by them too. Refused: every `GIT_*` taken away but a short
  list, as [pre-commit](https://github.com/pre-commit/pre-commit/blob/main/pre_commit/git.py) does, which loses what a person set up.
- **A commit that a server does not give by its name is looked for in all there is, and after no other failure**: a refusal is an error of `git` that names the
  commit. Refused: the words of each server, which differ, and which `git` prints in the person's language.
- **A name of a file is printed with its hidden characters as escapes, to a file or a pipe too**, as a control character
  moves the cursor of a terminal. Refused: escaped for a terminal alone, by which one command prints two things.
- **A command changes a manifest as text**, at the places its tree gives, and `fmt` lays it out, so what a person wrote
  beside an entry stays. Refused: a manifest printed anew from what it states, which has no comments. Every text of an
  `update` is made, and each release read, before a file is written, so one that cannot be used changes nothing.
- **Bounds**: 1,024 packages in a build, 64 MiB of `.hype` files in a repository.

## What the compiler made

It keeps what it found right, built and saw pass, and takes it again where nothing that was made of has changed, in `made/` beside `repositories/`. `Made` says what a command takes and leaves, `MadeStore` has the files, and
`package_key.hype` the keys. The numbers and what others do are in [the research](../../../docs/research/2026-12-26-compiler-cache.md).

What is kept:

- **A dependency that is known to be right has its bodies checked as they are reached**, as those of `core` are, and its defaults that reflect too, so instances, layouts and errors have one rule. That takes off [a quarter to four fifths](../../../docs/research/2026-12-26-compiler-cache.md#with-what-was-checked-and-built) of a build.
- **A package is recorded only where its check is whole and tells nothing**: every body, every default and every instance its own bodies reach, with no error and no warning. So nothing is kept of what was told, and what is wrong is told each time.
- **One that is asked for and one that is a dependency have two records**, as the warnings of a dependency are told to nobody. All that is asked for has one key together, as what a member of a workspace is told depends on who asks for it. Cost: an edit of one checks them all.
- **The record of a dependency has the effects it uses**, as `allow_effects` is held to every body, reached or not.
- **A dependency is recorded though the program has an error**, where its own check and those of what it depends on have none. Refused: to record at the end of a check with no error, by which `std` is checked anew at each run while a person mends a mistake.
- **The list of the tests is kept with what is asked for**, so a run that is asked for again takes it, runs what uses an effect by the executable that is there, and checks nothing.
- **An executable is known by its size and time**, unlike a source: the compiler wrote it and then the record, so only a program that writes that path within the same tick, and as many bytes, is missed. There is one record a path, so building another version and then the first again finds no old one. One that is as it was written is left alone, whoever may run it by now.
- **No other entry has a path, or a name of a machine or a user**, so two checkouts share all.
- **There is no framework of queries**, as [`ARCHITECTURE.md`](../ARCHITECTURE.md) has it: an entry is of a package, a program or a list of tests, which the language keeps apart.

What a key is made of:

- **The content of the files, always read and hashed**, of the bytes that the check gets. Refused: a file's size and time, as Zig asks for, where an edit within one tick of the disk's clock gives a wrong program.
- **The compiler by the build id that the linker gives every executable**, which it reads of itself, first of all. Refused: its version, which two builds of one commit's changes share; a hash of its file at each start. Cost: on macOS and Windows one that is replaced between its start and that moment is taken for the new
  one. One with no such id, as the bootstrap builds the first `hype` for Linux, takes and keeps nothing.
- **The target, whether a program, tests or benches are built, the value of each option by the text that sets it, and the keys of the package's dependencies**, `core`'s among them, which itself is made without its own.
- **The whole key stands in the entry too, and a hash of it with the bytes ends it.** An entry that is cut short, damaged or of another key is a miss, told to nobody and written again. Refused: an error, as for a fetched package, which nobody can make again without a network.

Tests:

- **A test that passed is not run again where nothing it is made of has changed and it uses no effect but `Random`**, whose numbers come from its name and the seed. Go has to watch which files a test asks for; here its head says that it touches none. Cost: a test over `unsafe` code that asks the system and does not say so is taken to pass until
  its code changes.
- **Only what passed is kept**, by the package's key, `--seed` and `--times`. One that failed runs again, with its search for a smaller case, and one that fails under `--rerun` leaves the list. Benches are never taken, only their build.
- **The line says `(cached)`, and the summary how many**, as who doubts a test has to see that it did not run. `--rerun` runs them all the same, Gradle's [word](https://docs.gradle.org/current/userguide/command_line_interface.html). Refused: Go's [`-count=1`](https://pkg.go.dev/cmd/go#hdr-Testing_flags), a trick with another option;
  `hype cache --clear` for it, which takes from every project.

The folder:

- **5 GB, as ccache has, and `hype cache --limit` for another**, kept in a file of the folder, so it holds for every project and shell. 0 keeps nothing, which is how the cache is turned off, and a limit that cannot be read keeps nothing too. Refused: a variable beside it, a second way to say one thing; a share of the disk.
- **What was fetched does not count, and is never taken away by it**, nor by `--clear`, as the place it came from may be gone. So `made/` has the [`CACHEDIR.TAG`](https://bford.info/cachedir/), and the folder above it none.
- **There is no index**: an entry's name is its key, and its size and the time of its last use are what the file system has of it. Refused: a database, as [Cargo's](https://github.com/rust-lang/cargo/blob/rust-1.80.0/src/cargo/core/global_cache_tracker.rs), which needs a lock and is wrong once somebody takes a file away.
- **The time of use is the time a file was changed, set by the compiler on a hit** where it is more than an hour old, as Go and ccache do, so a disk mounted with `noatime` changes nothing.
- **What was used longest ago leaves first, until four fifths of the limit are left.** Refused: an age, as Go's 5 days, by which a cache within its limit still loses what somebody comes back to.
- **One small file says when to look at the folder**: a command that wrote entries appends to it how many bytes, and where the lines pass the limit the folder is listed and the file written anew. Refused: a number that is read, added to and written back, which two commands at once lose; every folder listed after each build, 27 ms for 20,000 files.
- **It is done last, once the program of `hype run` has ended.** Refused: a process left behind, which outlives the command that a person sees end.
- **Nothing is compressed**, as reading and a hash are most of what a hit costs, and **a cache that cannot be written is no error**: the command does its work without it.

What takes nothing from it: the editor, which wants what each name stands for in every body; the bootstrap; `check --dump` and `build --verify`, which hold the two compilers together. The bytes of what is built are those of a build with nothing kept, which
[the harness](../../../tests/harness/AGENTS.md) holds for the programs of the repository and for changed copies of the cases.

## `hype test`

The tests of the packages it is given are compiled into one executable a package, for the machine it runs on, and it prints a
line a test. What a test is, is [`DESIGN.md`](../../../docs/DESIGN.md#attributes)'s.

- What a test writes is hidden, and printed under its name where it fails, as Cargo does. Refused: all of it shown as it
  comes, where the one failure is lost among what passed.
- As many tests run at once as the machine has processors, or as `--jobs <count>` says where that is less, and are
  reported in the order they are declared: 1 is for tests that share a file or a port. Refused: one at a time, as Go's
  default within a package, where the slowest tests add up. Cost: two tests that write one file fail now and then, and
  tests that mostly wait gain nothing from more jobs than processors.
- **A test is named by its module and its text, and in a run of several packages printed after its package's name**,
  `mona.app/world.map: a row is read`. The executable is asked by the first alone, which its numbers come from too, so a failure
  in the workspace is the same one in the package alone. Refused: the printed name for all three, by which each run has cases of its own.
- `--only <text>` runs the tests whose name, as it is printed, `world.map: a row is read`, holds the text. A text no
  name holds is an error, as a misspelled one would pass; a package with no tests is none. Refused: a regular
  expression, an engine for what a part of a name does.
- Each runs in a process of its own, as [nextest](https://nexte.st/docs/design/why-process-per-test/)'s, in the
  package's folder, so its output, its status and its crash are its own. Refused: one process started again after a
  panic, whose tests' outputs a protocol must part. Cost: 3 ms a test on Windows.
- **A failure of a test with `@cases` is made smaller, by the numbers it was made of and not by its type**: a run of them is left out or one is lowered,
  and the case runs again, until nothing less that is tried fails, as in
  [Hypothesis](https://hypothesis.works/articles/compositional-shrinking/). The line names the case, `failed at case 4 of 100`, and under it stands
  what the smallest one wrote, its values first. [Five wrong rules](../../../docs/research/2026-12-25-addresses-tests-editor-debug.md#tests-by-properties) end at the least
  value in 34 to 299 tries, none of them twice. Refused: a `shrink` for each type, which gives values that break the type's own rule; the test
  that makes itself smaller, which a panic ends. Cost: one that passes finds nothing smaller to say of a hand-picked value.
- **All the cases of a test run in one process, and the one that failed is found by halving them.** Which it is no process tells. Refused: a third
  output that says it, a new kind of file for a child on each system. Cost: the cases run once more at most.
- **A try is a process that is handed its numbers as its input**, so a crash and a full stack are made smaller too. Two failures are the same where
  the process ends alike, by one status or signal, and where that is a panic's, at the place it prints.
- **Tries run once all the tests have**, one test after another in the order they are declared, 16 at once at most and no more than `--jobs`. Of those the first in order that
  fails counts, not the first to end, so the end is the same on every machine. A test that uses an effect beside `Random` has one
  at a time, as two would share a file or a port. Cost: what follows a failure in the list is printed after its search.
- **A failure is told with what it wrote also where no more is found of it**: the system may start none of the runs that look for the case, and says why
  under it. Refused: the error in its place, by which a test that failed is told as one that did not run.
- **A try ends after ten times what the case alone takes, a second at least, and is then taken to pass.** The least numbers end no loop that waits for
  another one, so one such try would take the time of all. The failure says that one was stopped. Refused: the limit of all alone, by which nothing is made
  smaller after it. Cost: a smaller one that fails after a longer time is not found.
- **The tries of a run take 10 seconds at most, all the failures together, and one that is cut off says so.** Refused: 10 s for each, five minutes where one
  broken function fails 30 tests; a number of tries, by which a slow test takes far longer.
- **A test with no `@cases` is printed as it was found**, though its `Random` repeats. So is a case that asks `Random` for more than 4,095 numbers
  itself and fails for one past them, which are what an input has room for, and it says so; and one that does not fail each time.
- **`--seed <number>` begins the numbers of every test elsewhere, and a failure names it; `--times <count>` runs that many times the cases each test
  states.** Refused: `--cases <count>`, one number in the place of those that were chosen. Nothing is kept in a file: the numbers are the same, so a run repeats
  the failure, and what is worth keeping is written as a test with the value in it. Refused: a folder of failures to commit, as
  [Proptest](https://proptest-rs.github.io/proptest/proptest/failure-persistence.html)'s and Go's.
- The status is 0 where every test passed and 1 where one failed.
- No test is stopped for its time; one that runs for 60 s is named, once. Refused: a limit, which a slow machine passes
  with nothing wrong.
- The executable is `build/<target>/<name>.test`, in the folder where the package's program goes, by the whole name of the
  package, `mona.app.test`, and its first argument is the name of the test to run, so a debugger is given the same. By the name alone it runs every case,
  by `<seed> <first> <end>` after it those cases of a seed, and by `numbers` one case of its input's. No
  executable is named with a `.`, so no program is written over. Cost: a test that reads `Env.args()` finds these there.

## `hype bench`

The benches of a package are compiled into one executable, as its tests are, and it prints a line a bench. What a bench is,
is [`DESIGN.md`](../../../docs/DESIGN.md#attributes)'s, and what others do is in
[the research](../../../docs/research/2026-12-24-c-musl-paths-case-bench.md#benches). `--only` is as for a test, and there is no `--jobs`: one runs at a time.

```text
world.map: a key is found     3.61 ns ±3%     0 allocations     was  4.40 ns ±2%     0 allocations     -18.0%
world.map: a map is filled    1.49 us ±2%     12 allocations    was  1.49 us ±1%     12 allocations    no change that shows
```

- **A bench is ten turns, each a process of its own**: a tenth of a second not counted, then a tenth of runs, 1,000 at most, each of as many calls
  as take a millisecond. So it takes 2 s, and 4 with `--against`. One that runs for 60 s is named, as a test is.
- **A turn counts as one number, its median**, and what is printed is the median of the ten. Refused: the mean, which another program moves; the
  least alone, which hides a bench that varies by itself; every run as a number, by which what differs between two processes reads as a change.
- **Each number has its spread, `±1%`**: the median of ten lies between the second and the ninth 98 times in 100, and the farther of the two is
  told, rounded up. As [benchstat](https://pkg.go.dev/golang.org/x/perf/cmd/benchstat), so one sees whether "no change that shows" says much. Refused:
  the largest change that is not ruled out, one number where none is found. Cost: a wider table.
- **Beside the time stands how many blocks a call asked the heap for**, more room for one counted too, by a counter that `std`'s heap has in this build
  alone. Refused: an option, as Go's [`-benchmem`](https://pkg.go.dev/cmd/go#hdr-Testing_flags), by which who does not ask does not see it; how many bytes,
  until someone wants it. Cost: a bench that allocates takes a little longer than the program does.
- **`--against <executable>` runs an older build and this one in turns**, as old, new, new, old, so what grows warm in between is of both. Refused:
  numbers kept from the last run, as [Criterion](https://bheisler.github.io/criterion.rs/book/user_guide/command_line_output.html)'s, by which a warm processor
  reads as a slower program; no comparison, by which people read noise. Cost: the older executable is kept by whoever wants it.
- **A change is told where the Mann-Whitney test of ten turns against ten finds one at 1 in 1,000**, and is else "no change that shows". benchstat
  asks for ten at least. At its 1 in 20, a suite of 40 benches tells two changes that are none. Cost: a function that only moved in the
  executable may be told as changed, as it did change its time.
- **`--against` is of one package**, and several that have benches are an error that names them. So is the file that this build writes, before it is written.
- **A bench that the older build has not is printed with `new`, and those only it has are named in a line at the end**, so a renamed one is both.
- **The closure is hidden from the compiler**, so it is called through its table, and nothing of it is computed once for all calls. That call and the
  end of what it returns are in the time, 1 ns on a high-end laptop processor. Refused: the call's time taken away, which can give less than nothing.
- **`Bench` reads the system's clock itself**, so no bench declares `Clock` for it, and one with a clock of its own is timed right.
- The executable is `build/<target>/<name>.bench`. Its one argument is a bench's name, and with none it prints its names. Those and what a turn found
  are lines that start with a zero byte, so what a bench prints is no part of them. One that ends without such a line has failed: it has timed nothing.
- The status is 1 where a bench failed, and 0 else, where one is slower too.
