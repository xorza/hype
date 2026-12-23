# The driver

The command line, the files, the processes, and the packages of repositories. What a manifest means and which release
of a package is taken is [`manifest`](../manifest/)'s, which does no I/O: it says what it has to read next, and is given it.

- **The graph is made of manifests alone, before a module is read**: which release of a package is taken is known once
  all are. Where no package is of a repository, a manifest that cannot be read is told in the order the reference tells
  it, when its turn to be loaded comes.
- **A cache of content, by its hash**: `packages/<hash>/`, with the `.hype` files alone. A package that is there needs no
  network, no `git` and no question of where it came from, and nothing of a stranger's but text is written. It lies where
  the system keeps what may be lost, or in `HYPE_CACHE`. Refused: a folder a repository and version, as Go's, which has to
  be held to a hash again. Cost: nothing is taken away; the folder may be deleted at any time.
- **What is kept is written beside its place and moved there**, so two runs at once do no harm. Refused: a lock, which the
  library has none of, and which a run that was killed leaves. On Windows the move is tried again for 2 seconds, as a
  program that looks for viruses holds new files open, which
  [Go met](https://github.com/golang/go/issues/36568).
- **No repository is kept**, but the answers to which commit has which in its history, which never change. Refused: a bare
  repository beside the packages, which two runs would write to at once. Cost: commits of one repository are fetched anew
  for each new question.
- **Bytes come from `git show` of the objects' ids**, never from a checkout or an archive, whose bytes depend on the
  machine. Refused: `cat-file --batch`, which has to be written to, as `Child` cannot.
- **`git` runs with a short list of what it may do**: transports `https` and `ssh`, unless the user's
  [`GIT_ALLOW_PROTOCOL`](https://git-scm.com/docs/git#Documentation/git.txt-GITALLOWPROTOCOL) says otherwise; no
  prompt, no hook, no submodule, and an end to a connection that stands still. Its words are printed less what would move
  a terminal's cursor, as a server's are among them.
- **A command changes a manifest as text**, at the places its tree gives, and `fmt` lays it out, so what a person wrote
  beside an entry stays. Refused: a manifest printed anew from what it states, which has no comments. Every text of an
  `update` is made, and each release read, before a file is written, so one that cannot be used changes nothing.
- **Bounds**: 1,024 packages in a build, 64 MiB of `.hype` files in a repository.
