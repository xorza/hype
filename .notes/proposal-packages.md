# Packages: fetching, `hype add`, `hype update`

A dependency may be a git repository. A command that compiles fetches what is missing. Facts are in
[`research/`](research/2026-12-22-workspaces-packages-lsp.md). It is written in the compiler in Hype alone, and goes on with
its package `manifest`, which reads both manifests. It comes after `run` and `test` there, which bring the child process
that `git` is.

```
$ hype add https://example.org/mona/json
added json: mona.json v1.4.0
$ hype add https://github.com/xorza/hype library/std
$ hype update
json: v1.4.0 -> v1.5.2
```

```
dependencies = (
    json: (git: "https://example.org/mona/json", tag: "v1.4.0", hash: "h1:9f2c…"),
    std: (git: "https://github.com/xorza/hype", path: "library/std", tag: "v0.1.0", hash: "h1:77ab…")
)
```

## Decisions

Settled before, and staying in `DESIGN.md`: a package is the name it declares; the highest of the minimums asked, with no lock
file; pins only in what is being built; the machine's `git`; no registry. The reasons, from `unbuilt.md`:

- **A package is the name it declares**, as Zig's. Refused: the repository's address, as Go's, where a repository moved is
  a package renamed. Cost: two packages may declare one name, and a build that meets both fails, as the next says.
- **A part of a name is lowercase letters, digits and `_`.** Refused: capitals, two packages in one folder where a file
  system does not tell the cases apart; `-`, by which `my-game` and `my_game` read as one.
- **A manifest names minimums and there is no lock file**, as
  [Go's minimal version selection](https://go.dev/ref/mod#minimal-version-selection). Refused: `latest` in a manifest beside
  a lock file, two files that state the dependencies; the newest at or above the minimum, where nobody builds what a
  manifest claims.
- **A commit is a minimum by history.** Its date is refused, as a commit states it for itself. Cost: it needs the
  repository's history, so it is of a git source alone.
- **Pins count only in what is being built**, as Go's [`replace`](https://go.dev/ref/mod#go-mod-file-replace). Refused: an
  exact version in any manifest, by which a library holds its users from a fix.
- **A command that compiles fetches what is missing.** Refused: a client of its own in place of `git`, whose TLS is a
  dependency or cryptography of its own; the network for `add` and `update` alone, by which a fresh checkout takes two
  commands.
- **`version` stands in the manifest and must match the tag.** Refused: the tag alone, unknown to a bare folder; a minimum
  compiler beside it, a guess until the language holds still.

New, which go to `DESIGN.md`:

- **One name, one source, settled before versions are compared.** A source is a repository's address as written with the
  resolved folder of the package in it, or a local folder. A `path` within a fetched repository keeps that origin. Two
  sources of one name are an error, even if one version is higher, unless the root pins one.
- **A folder the root names is a choice of the root**, in its own manifest or its workspace's, or by a `path` from
  one of these, and takes the place of a fetched package of that name with no pin, as
  [Go's main modules](https://go.dev/ref/mod#workspaces) do. Its version below one asked for is an error. Refused: a pin
  for that too, by which work on a library beside a program that fetches it starts with one. Cost: a fetched package is
  built with the local copy without a word.
- **Tie unsafe permission to a source the root chose.** Keep the short name in `allow_unsafe` when a direct
  root or workspace dependency identifies its source. For a purely transitive dependency require a root pin.
  A root pin explicitly selects the source for that name's grant. Check the effective source after pins and
  keep the existing workspace member rule. A move costs a root edit, while a version change keeps the grant.
- **One tag for a repository**: `v1.4.0` is the version of every package fetched from it, and `path` in a `git` entry is the
  package's folder from the repository's root, the root itself where there is none. Refused: a tag for each package, as
  Go's `library/std/v1.4.0`, by which neighbours name each other twice, by folder and by version; one package a
  repository, as Swift's. Cost: a package gets a new version when only its neighbour changed.
- **A fetched package reaches its neighbours by `path`**, in its own repository at the same commit; a path that leaves the
  repository is an error. Where it says `workspace`, the repository's `workspace.hype` is read for its `dependencies`,
  never for its `pins`.
- **A version is three numbers**, `1.4.0`, each up to 32 bits and without leading zeros. A tag of any other form is passed over by
  `add` and `update`. Refused: `-beta` and `+build` as SemVer has them, an order of their own to learn; what is not
  released is named by its commit.
- **The hash covers the repository's `.hype` files**, each one's path and SHA-256, in the order of the paths, as Go's `h1:`;
  the form's name stands first, so another can follow. Refused: git's own ids, which are SHA-1 in most repositories; every
  file, where a changed picture is another package. A link or a submodule is no `.hype` file, so a package that needs
  one does not check.
- **A package found by its folder is taken over any fetched one of its name**: a member of the workspace, or what one
  reaches by `path`. Where it states a version lower than one asked, that is an error, as the build would lack what somebody
  needs. As Go takes its main modules, but for the error.
- **Where one asks a commit and another a tag of a package, both must be of one repository**, and history decides.

The compiler's:

- **Two parts: `manifest` decides and `driver` fetches.** The first holds the manifests, versions, the choice, the
  hash and the edits of a manifest, and does no I/O: it says what it needs next, and is handed it. So the choice is tested
  without a network.
- **A cache of content, by hash**: `packages/<hash>/`, with the `.hype` files alone. So a package that is there needs no
  network and no question of where it came from, and nothing of a stranger's but text is written. It is written beside
  its place and renamed, so two runs at once do no harm; `Fs` gets the renaming with it. It lies where the system keeps
  caches (`$XDG_CACHE_HOME/hype` or `~/.cache/hype`, `~/Library/Caches/hype`, `%LOCALAPPDATA%\hype`), or in
  `HYPE_CACHE`. Bare repositories lie beside it, for history. Cost: nothing is removed; the folder may be deleted at any
  time.
- **Bytes come from `cat-file --batch`**, never from a checkout or an archive, whose bytes depend on the machine.
- **`git` runs with a short list of what it may do**: transports `https` and `ssh`, unless the user's
  `GIT_ALLOW_PROTOCOL` says otherwise; no prompt; no submodules; an address or a tag that starts with `-` is refused. A build
  never waits for a password: the error says to set up git's credential helper.
- **Bounds**: 1,024 packages in a build, 64 MiB of `.hype` files in a repository. Past one is an error.
- **A fetched file is named `mona.json@v1.4.0/src/parse.hype`**, in an error and in a panic, so an executable says nothing of
  the machine's folders. Cost: a terminal cannot open it by a click; the language server knows the real path.
- **`add` writes one entry and `update` moves what is there.** The label is the package's part of its name, or `--as`. In a
  workspace's folder it is the workspace's entry; in a member's, its own, or the word `workspace` where the workspace has
  the package already. Of a repository with several packages, `add` without a folder names them and writes nothing.
- **`update` moves the entries with a tag, in every manifest of the workspace**, or those named after it. An entry with a
  commit, and a pin, stay, and it says so.
- **A manifest is changed as text**, at the place the tree gives, then formatted, so comments stay.
- **The compiler in Rust reports a `git` entry as not supported**, as it builds what lies in folders. So the packages of this
  repository name each other, and `std`, by `path`.

## Plan

- [ ] **1. Entries**: `git`, `path`, `tag`, `commit`, `hash`, `version` and `pins` read and held to their forms, a case an
  error. About 500 lines.
- [ ] **2. The choice**: versions, one package a name, folders over fetched ones, pins, as a machine that asks for
  manifests. Unit tests by hand-made graphs, Go's own examples among them, and a second
  repository of one name, a package whose folder changed, and a pin that names its source. About 700 lines.
- [ ] **3. Fetching**: `git`, the hash, the cache. Tests make repositories in a temporary folder and reach them through git's
  `insteadOf`, so none needs a network: a tag that moved, another content, CRLF, a link, a package in a folder. On all
  systems. About 700 lines.
- [ ] **4. Commits**: history without files, and which commit holds which.
- [ ] **5. `hype add`**, then **6. `hype update`**: the tags, the edit, each test the manifest before and after. About 500 lines.
- [ ] **7. The library from its repository**: a program outside this repository names `std` by `git`. The first tag, `v0.1.0`,
  is the user's to push. `DESIGN.md` gets the rules above, and `examples/` stays on the workspace.

Done when a program in an empty folder is written with `hype add` and `hype run` alone, on each system.

## Risks

- **A server may refuse a commit by its id.** GitHub gives it. Where one does not, the whole history is fetched.
- **Two repositories declare one name**, which stops a build that meets both until the root pins one: each error names both
  sources. `add` and `update` name the repository of each package they write.
