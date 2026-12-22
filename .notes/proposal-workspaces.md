# Workspaces, and the compiler in Hype as ten packages

One file at the root of a repository, `workspace.hype`, names the packages in it, what they share and what is pinned.
Then `compiler/hype` becomes ten packages. Facts are in
[`research/`](research/2026-12-22-workspaces-packages-lsp.md). It needs no network, so it comes before fetching.

```
// workspace.hype
members = [
    "compiler/hype/collections",
    "compiler/hype/syntax",
    "library/std",
    "examples/tour"
]
dependencies = (
    std: (path: "library/std"),
    collections: (path: "compiler/hype/collections")
)

// compiler/hype/syntax/package.hype
name = "hype.syntax"
dependencies = (std: workspace, collections: workspace)
```

```
$ hype check                    # in the root: every member
$ hype test compiler/hype/syntax
```

## Decisions

The language's, which go to `DESIGN.md`:

- **A workspace is a file of its own, `workspace.hype`**, in the manifest's form, with the keys `members`, `dependencies`
  and `pins`, and no other. Refused: these keys in a `package.hype`, as
  [Cargo's root](https://doc.rust-lang.org/cargo/reference/workspaces.html), where a root that is no package has a
  manifest without a `name`.
- **`dependencies` there are what members share**, and a member takes one by the word `workspace` in its entry's place, as
  Cargo's `workspace = true`. So a version and its hash are written once. Paths in it start at the workspace's folder.
  Refused: each member stating its own, where a shared entry is repeated in every manifest.
- **A label the workspace has is taken from it**: a member that gives that label an entry of its own is an error. Refused:
  the member's winning, where one name means two things in one repository.
- **`members` lists every member, by its folder.** Refused: globs, which take in packages that are wrong on purpose, as
  those of `tests/packages/`; members found through paths, as Cargo's, where half of the list is written and half is not.
- **A package finds its workspace upwards**: the nearest `workspace.hype` in the folders above, or its own, governs it if
  it lists it. A package not listed stands alone, and `workspace` in its manifest is an error. A workspace lists no folder
  outside its own, and none lies within another.
- **A folder may hold both files**, as a library with its examples has: the package is then the member `"."`.
- **Pins of a workspace are the workspace's**: `pins` in a member is an error. In a package that stands alone they stay in
  its manifest.
- **Versions are chosen over all members**, whichever is built, as Go does. So a member is the same alone and among the
  others.

The compiler's:

- **A command given a workspace's folder takes every member.** `check` makes one program of them, so a package they share is
  checked once. `fmt` and `test` go through them in order, and `build` through those with a `main`. `run` and
  `interpret` take the one member with a `main`, and name them where there are several. In a folder with both files a
  command takes the workspace.
- **An executable stays in its package's `build`.** Refused: one folder for the workspace, as Cargo's `target`: nothing is
  shared between builds yet.
- **A file is named by its path from the workspace's folder**, joined to the folder as the command names it, however many
  manifests lead there. Today it is `driver/../base/../syntax/src/…`, and a panic prints it. So an executable is the same
  bytes whichever package reached a file first. A package that stands alone keeps today's form, with `..` taken out.

The split's:

- **Ten packages, the crates of `compiler/rust/` by name and by edge**: `collections`, `source`, `target`, `syntax`,
  `manifest`, `fmt`, `link`, `sema`, `codegen`, `driver`. A change is carried from one compiler to the other by reading, as now. `driver` keeps the
  name `hype.compiler`, which names the executable; the others are `hype.<folder>`. Refused: fewer, larger packages,
  which the crates would not match; `sema` in parts, as 41,000 lines of it are one cycle.
- **They stay in `compiler/hype/`, a folder each**, as `crates/` is flat.
- **A module drops the folder its package now is**: `link.macho` is `src/macho.hype` of `link`, used as `link.macho`. A
  module with the package's own name is renamed for what it holds: `codegen` to `compile`, `format` to `format_tree`.
- **The edges need no test**: each manifest states them, and a package that names another without it does not check.
  Cost: an edge added to a manifest is seen by review alone, where Rust's is stated twice.

## Plan

Each batch ends green, in both compilers.

- [ ] **1. The file read**, in both: `workspace.hype` parsed as a manifest, its keys, the word `workspace`, and each error above
  with a case. The reader of both files moves out of `hype_sema` to a crate of its own, `hype_manifest`, after `hype_syntax`
  and with no I/O. In Hype it is the folder `manifest` until batch 5 makes it a package, as it needs `syntax`, which is
  none before. About 700 lines of Rust.
- [ ] **2. The workspace loaded**: the search upwards, a program with several packages asked for, names of files from the
  workspace's folder. The suite `packages/` gets workspaces. About 400 lines.
- [ ] **3. The commands** over a workspace: `check`, `fmt`, `build` in both, `test`, `run`, `interpret` in Rust.
- [ ] **4. Edges put right in place**, before anything moves: `derive_list` to `syntax`, in Rust as well, where the formatter
  then drops its own; `number`, `scan`, `number_type` and `variant_index` as the research has them; SHA-256 to
  `collections`, which fetching needs.
- [ ] **5. The split**: a script moves the files and rewrites the `use` lines, `hype fmt` sorts them, and the ten manifests and
  the root's `workspace.hype` are written. `gate-self`, the corpus's list of folders and `width/table.py` name the new folders.
- [ ] **6. The rest of the repository**: `library/std` and `examples/tour` are members. The gate checks and tests the root. The
  documents say so, and `DESIGN.md` gets the rules above.

Done when `hype check` and `hype test` in the root pass on every lane of CI, and the compiler in Hype still builds itself
into the same bytes the reference makes.

## Risks

- **A fetched package may say `workspace`**, so its repository's `workspace.hype` is read for its `dependencies`. That is
  fetching's, and stated there.
- **The split touches some 200 files**, so nothing else is under way in `compiler/hype` during batch 5.
- **`gate-self` checks the packages one by one**, each with the library. It is timed in batch 5, and checks the workspace as
  one program if it passes its limit.
