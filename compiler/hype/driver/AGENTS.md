# The driver

The command line, the files, the processes, and the packages of repositories. What a manifest means and which release
of a package is taken is [`manifest`](../manifest/)'s, which does no I/O: it says what it has to read next, and is given it.

- **The graph is made of manifests alone, before a module is read**: which release of a package is taken is known once
  all are. Where no package is of a repository, a manifest that cannot be read is told in the order the reference tells
  it, when its turn to be loaded comes.
- **A cache of content, by its hash**: `packages/<hash>/`, with the `.hype` files alone. A package that is there needs no
  network, no `git` and no question of where it came from, and nothing of a stranger's but text is written. It lies where
  the system keeps what may be lost, or in `HYPE_CACHE`. Refused: a folder a repository and version, as Go's. Cost: nothing
  is taken away; the folder may be deleted at any time.
- **A kept package is held to its hash as it is read, and one that was changed is an error that names the file**, and says
  which folder to delete: the list that the hash is of lies beside the files, as the
  [`.cargo-checksum.json`](https://doc.rust-lang.org/cargo/reference/source-replacement.html) of a vendored folder. SHA-256 of
  4.5 MB takes 23 ms on a high-end laptop processor. Refused: to fetch it again unasked, which needs a network and loses an
  edit made there without a word; files that are only read, as [Go's](https://go.dev/ref/mod#module-cache), which stops an
  editor and neither a file taken away nor one cut short.
- **A source, a manifest and an executable are written beside their place and moved there**, so whoever opens one has what was
  there or all of the new one, and a full disk loses nothing. A source that another program wrote since it was read stays.
  Refused: written over in place, as `rustfmt` does, where a write that fails leaves a file cut. Cost: the new file has the mode of a
  new one.
- **What is kept is written beside its place and moved there**, so two runs at once do no harm. Refused: a lock, which the
  library has none of, and which a run that was killed leaves.
- **What the system refuses is an error at once**, as a wait hides what is wrong. Refused: to ask again for a while, as
  [Go](https://tip.golang.org/src/cmd/internal/robustio/robustio_flaky.go) does on Windows. Cost: a program that looks for
  viruses may hold a new package open there, and what fetched it is then run again.
- **What is written beside a place has a name no other run had**, by the clock. Refused: names counted from 0, where runs at
  once take away and make the same one: Windows
  [keeps a folder](https://learn.microsoft.com/windows/win32/api/fileapi/nf-fileapi-removedirectoryw) that is taken away until
  every program has closed it.
- **No repository is kept**, but the answers to which commit has which in its history, by the hashes of what they hold as
  well as their names, as a tag may be moved. Refused: a bare
  repository beside the packages, which two runs would write to at once. Cost: commits of one repository are fetched anew
  for each new question.
- **Bytes come from `git show` of the objects' ids**, never from a checkout or an archive, whose bytes depend on the
  machine. Refused: `cat-file --batch`, which has to be written to, as `Child` cannot.
- **`git` runs with a short list of what it may do**: transports `https` and `ssh`, unless the user's
  [`GIT_ALLOW_PROTOCOL`](https://git-scm.com/docs/git#Documentation/git.txt-GITALLOWPROTOCOL) says otherwise; no
  prompt, `ssh`'s among them, no hook, no submodule, and an end to a connection that stands still. Its words are printed less what would move
  a terminal's cursor, as a server's are among them.
- **A command changes a manifest as text**, at the places its tree gives, and `fmt` lays it out, so what a person wrote
  beside an entry stays. Refused: a manifest printed anew from what it states, which has no comments. Every text of an
  `update` is made, and each release read, before a file is written, so one that cannot be used changes nothing.
- **Bounds**: 1,024 packages in a build, 64 MiB of `.hype` files in a repository.

## `hype test`

The tests of the packages it is given are compiled into one executable a package, for the machine it runs on, and it prints a
line a test. What a test is, is [`DESIGN.md`](../../../docs/DESIGN.md#attributes)'s.

- What a test writes is hidden, and printed under its name where it fails, as Cargo does. Refused: all of it shown as it
  comes, where the one failure is lost among what passed.
- As many tests run at once as the machine has processors, or as `--jobs <count>` says where that is less, and are
  reported in the order they are declared: 1 is for tests that share a file or a port. Refused: one at a time, as Go's
  default within a package, where the slowest tests add up. Cost: two tests that write one file fail now and then, and
  tests that mostly wait gain nothing from more jobs than processors.
- `--only <text>` runs the tests whose name, as it is printed, `world.map: a row is read`, holds the text. A text no
  name holds is an error, as a misspelled one would pass; a package with no tests is none. Refused: a regular
  expression, an engine for what a part of a name does.
- Each runs in a process of its own, as [nextest](https://nexte.st/docs/design/why-process-per-test/)'s, in the
  package's folder, so its output, its status and its crash are its own. Refused: one process started again after a
  panic, whose tests' outputs a protocol must part. Cost: 3 ms a test on Windows.
- The status is 0 where every test passed and 1 where one failed.
- No test is stopped for its time; one that runs for 60 s is named, once. Refused: a limit, which a slow machine passes
  with nothing wrong.
- The executable is `build/<target>/<name>.test`, in the folder where the package's program goes, by the whole name of the
  package, `mona.app.test`, and its one argument is the name of the test to run, so a debugger is given the same. No
  executable is named with a `.`, so no program is written over. Cost: a test that reads `Env.args()` finds the name there.
