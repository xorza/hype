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
    json: (git: "https://example.org/mona/json", name: "mona.json", tag: "v1.4.0", hash: "h1:9f2c…"),
    std: (git: "https://github.com/xorza/hype", path: "library/std", name: "hype.std", tag: "v0.1.0", hash: "h1:77ab…")
)
```

## Decisions

What is fetched, and how a release is chosen, is in `DESIGN.md`, "Packages", and in
[`driver/AGENTS.md`](../compiler/hype/driver/AGENTS.md). What is left:

- **`add` writes one entry and `update` moves what is there.** The label is the package's part of its name, or `--as`. In a
  workspace's folder it is the workspace's entry; in a member's, its own, or the word `workspace` where the workspace has
  the package already. Of a repository with several packages, `add` without a folder names them and writes nothing.
- **`update` moves the entries with a tag, in every manifest of the workspace**, or those named after it. An entry with a
  commit, and a pin, stay, and it says so. A tag that is no version is passed over by both.
- **A manifest is changed as text**, at the place the tree gives, then formatted, so comments stay.

Taken while the items were done:

- **An entry has the package's `name`.** Without it, whether a folder or a pin takes the place of a package is known only
  once it is fetched, also of one whose repository is gone.
- **A child's environment is this program's and what is added**, `Command.vars`, as
  [Rust's `env`](https://doc.rust-lang.org/std/process/struct.Command.html#method.env). Refused: one written whole.
- **`Fs.rename` puts a file in the place of a file, and nothing in that of a folder**, on every system, where POSIX
  [replaces an empty folder](https://pubs.opengroup.org/onlinepubs/9799919799/functions/rename.html) and Windows does not.
- **The gate's tests reach repositories of their own through git's `insteadOf`**, so none needs a network.

## Changed

- **3. Fetching**: `git show` of the objects' ids in place of `cat-file --batch`, as `Child` has no input to write to.
- **4. Commits**: no bare repository is kept for history, but the answers, as two runs would write to one at once.

## Plan

- [ ] **5. `hype add`**, then **6. `hype update`**: the tags, the edit, each test the manifest before and after. About 500 lines.
- [ ] **7. The library from its repository**: a program outside this repository names `std` by `git`. The first tag, `v0.1.0`,
  is the user's to push. `examples/` stays on the workspace.

Done when a program in an empty folder is written with `hype add` and `hype run` alone, on each system.

## Risks

- **Two repositories declare one name**, which stops a build that meets both until the root pins one: each error names both
  sources. `add` and `update` name the repository of each package they write.
