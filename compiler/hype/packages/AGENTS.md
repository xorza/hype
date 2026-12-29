# The packages of a build

Which files a build has, the graph of its packages, what is fetched from a repository, and the folder where what was made is kept. It checks nothing, so it stands below [`sema`](../sema/AGENTS.md). What a manifest means and which release
of a package is taken is [`manifest`](../manifest/)'s, which does no I/O: it says what it has to read next, and is given it.

- **The graph is made of manifests alone, before a module is read**: which release of a package is taken is known once
  all are. Where no package is of a repository, a manifest that cannot be read is told in the order the bootstrap tells
  it, when its turn to be loaded comes.
- **`GivenFs` is an `Fs` that reads the files of the standard input**, by which `check --stdin`, which no help names, has what the harness gives it, as [the bootstrap](../../c/AGENTS.md) does: they are all
  that the current folder holds, and what lies outside it is read of the disk. It writes nothing, and holds what it opened in memory. So what reads a package knows nothing of it. Refused: `Fs.open` and its like seen outside `std`, by which it
  would hand on each call, a wider library for a test alone. Cost: what reads packages is compiled for a second `Fs`, 3% of the compiler.
- **A cache of content, by its hash**: `repositories/<hash>/`, with the `.hype` and `.hon` files alone. A package that is there needs no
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
- **Bytes come from `git cat-file --batch` by the objects' ids**, never from a checkout or an archive, whose bytes depend on the
  machine. Refused: `git show`, which says no sizes, so that `ls-tree` is asked for them, of all files, and fetches those that were left out.
- **A file of over 1 MiB is left out of what is fetched**, by `git`'s [`--filter=blob:limit`](https://git-scm.com/docs/git-rev-list#Documentation/git-rev-list.txt---filterltfilter-specgt) and where the server
  can: no source is as large, and [a repository with 350 MB of models and pictures](../../../docs/research/2026-12-29-fetching-a-release.md) takes 2 s for 17. A source that is as large is fetched as it is read. Refused: every file, as before;
  none, and then the sources by their ids, a second question to the server for each release, 0.8 s.
- **`git` runs with a short list of what it may do**: transports `https` and `ssh`, unless the user's
  [`GIT_ALLOW_PROTOCOL`](https://git-scm.com/docs/git#Documentation/git.txt-GITALLOWPROTOCOL) says otherwise; no
  prompt, `ssh`'s among them and a window for a password, no hook, a person's own among them, no submodule, and an end to a connection that stands still. The last 4 KB of its words are printed, as why a server refuses comes after what it greets by, in the
  person's language, with what would move a terminal's cursor shown by its number, as a server's are among them. Refused: `LC_ALL=C`, which takes that language. Cost: a `GIT_ASKPASS` that gives a password with no window is not run; a
  [credential helper](https://git-scm.com/docs/gitcredentials) is.
- **`git` gets none of the variables of a repository, and those of a person**: the first are [what it lists itself](https://git-scm.com/docs/git-rev-parse#Documentation/git-rev-parse.txt---local-env-vars),
  held by a test, with `GIT_NAMESPACE` and `GIT_QUARANTINE_PATH`; but `GIT_CONFIG_PARAMETERS` and `GIT_CONFIG_COUNT` stay, as a person's `insteadOf` comes by them too. Refused: every `GIT_*` taken away but a short
  list, as [pre-commit](https://github.com/pre-commit/pre-commit/blob/main/pre_commit/git.py) does, which loses what a person set up.
- **A commit that a server does not give by its name is looked for in all there is, and after no other failure**: a refusal is an error of `git` that names the
  commit. Refused: the words of each server, which differ, and which `git` prints in the person's language.
- **A name of a file is printed with its hidden characters as escapes, to a file or a pipe too**, as a control character
  moves the cursor of a terminal. Refused: escaped for a terminal alone, by which one command prints two things.
- **Bounds**: 1,024 packages in a build, 64 MiB of `.hype` and `.hon` files in a repository, 255 bytes in a name of a file, which is what ext4, APFS and NTFS take, and 1,024 in a path, as each folder of one is kept to hold names apart.
- **What a run that was killed left is taken away by a later one that writes there**, once it is older than any run takes: an hour for what was made, and a day for what is fetched, as the time of a folder does not move while `git` writes below it.
  Refused: a handler of signals, which nothing calls where a process is killed; a sweep beside a file of a person, where such a folder is small and nobody asked for it.

## The folder of what was made

What is kept there, and by which key, is [the driver's](../driver/AGENTS.md#what-the-compiler-made).

- **5 GB, as ccache has, and `hype cache --limit` for another**, kept in a file of the folder, so it holds for every project and shell. 0 keeps nothing, which is how the cache is turned off, and a limit that cannot be read keeps nothing too. Refused: a variable beside it, a second way to say one thing; a share of the disk.
- **What was fetched does not count, and is never taken away by it**, nor by `--clear`, as the place it came from may be gone. So `made/` has the [`CACHEDIR.TAG`](https://bford.info/cachedir/), and the folder above it none.
- **There is no index**: an entry's name is its key, and its size and the time of its last use are what the file system has of it. Refused: a database, as [Cargo's](https://github.com/rust-lang/cargo/blob/rust-1.80.0/src/cargo/core/global_cache_tracker.rs), which needs a lock and is wrong once somebody takes a file away.
- **The time of use is the time a file was changed, set by the compiler on a hit** where it is more than an hour old, as Go and ccache do, so a disk mounted with `noatime` changes nothing.
- **What was used longest ago leaves first, until four fifths of the limit are left.** Refused: an age, as Go's 5 days, by which a cache within its limit still loses what somebody comes back to.
- **One small file says when to look at the folder**: a command that wrote entries appends to it how many bytes, and where the lines pass the limit the folder is listed and the file written anew. Refused: a number that is read, added to and written back, which two commands at once lose; every folder listed after each build, 27 ms for 20,000 files.
- **It is done last, once the program of `hype run` has ended.** Refused: a process left behind, which outlives the command that a person sees end.
- **Nothing is compressed**, as reading and a hash are most of what a hit costs, and **a cache that cannot be written is no error**: the command does its work without it.
