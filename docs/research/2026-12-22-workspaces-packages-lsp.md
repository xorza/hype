# Workspaces, fetching and a language server: facts (2026-12-22)

Facts the three proposals rest on. Each names its source; nothing here is a decision.

## Workspaces elsewhere

- **Go's `go.work` lists modules and replaces some, and nothing else.** It is found by searching "the current working
  directory, and then successive parent directories", and versions are chosen with every module of it as a main one.
  Committing it is "generally inadvisable", but for modules "developed exclusively with each other"
  ([Go modules](https://go.dev/ref/mod#workspaces)).
- **Cargo's virtual workspace is a manifest with no package**, with `members`, which take globs. "All path dependencies
  residing in the workspace directory automatically become members". `[patch]` is read at the root alone.
  `[workspace.dependencies]` holds what a member takes with `workspace = true`
  ([Cargo](https://doc.rust-lang.org/cargo/reference/workspaces.html)), added to state shared requirements once
  ([RFC 2906](https://rust-lang.github.io/rfcs/2906-cargo-workspace-deduplicate.html)).
- **pnpm's catalogs do the same** with `catalog:`, and write the version itself into what is published
  ([pnpm](https://pnpm.io/catalogs)).
- **uv** writes `{ workspace = true }` for a member, and keeps one lock file for the workspace
  ([uv](https://docs.astral.sh/uv/concepts/projects/workspaces/)).
- **Deno** refuses a workspace within a workspace, and reports a `catalog` in a member
  ([Deno](https://docs.deno.com/runtime/fundamentals/workspaces/)).

## The compiler in Hype, as packages

- **A scratch copy split into nine packages checks with no error**, and no item had to be made `pub`: `pub` already
  means outside the module.

  | Package | Modules | Lines | Uses |
  |---|---|---|---|
  | `collections` | 6 | 728 | |
  | `source` | 5 | 1,090 | `collections` |
  | `target` | 1 | 66 | `collections` |
  | `syntax` | 16 | 5,724 | `collections`, `source` |
  | `fmt` | 11 | 2,654 | `source`, `syntax`, and `sema` for one function |
  | `link` | 15 | 3,727 | `collections`, `target` |
  | `sema` | 106 | 42,934 | `collections`, `source`, `syntax`, `target` |
  | `codegen` | 33 | 7,581 | all but `fmt` |
  | `driver` | 9 | 1,120 | all |

- **What stood in the way**: `number`, `scan` and `number_type` are used by the lexer, so they are `syntax`'s;
  `variant_index` is `collections`'; `derive_list` reads a tree, stands in `resolve.collect`, and is all that `fmt`
  takes from `sema`. The formatter in Rust has code of its own for that.
- **`sema` cannot be cut**: 89 of its modules, 41,000 lines, are one cycle, as checking a type may run a function.
- **A path through several manifests is shown as it was walked**: `driver/../base/../syntax/src/…`.

## Fetching with `git`

Tried with git 2.98 on a public repository of 168 files, 243 commits.

- **One tag, into a bare repository**: `git fetch --depth 1 --no-tags <url> refs/tags/<tag>`, 1.3 s. One commit by its id
  works the same way on GitHub, 2.8 s.
- **The tags, with no clone**: `git ls-remote --tags --refs <url>`, 0.6 s.
- **The history without its files**: `--filter=tree:0`, 0.6 s and 212 KiB, which is enough to ask whether one commit
  holds another.
- **`cat-file --batch` gives the bytes as stored.** A checkout changes them by `text`, `eol`, `ident` and `filter`, and
  by the machine's settings ([gitattributes](https://git-scm.com/docs/gitattributes)); an archive leaves out what
  `export-ignore` names ([git-archive](https://git-scm.com/docs/git-archive)).
- **An address may run a command**: `ext::` is a transport that starts a program.
  [`GIT_ALLOW_PROTOCOL`](https://git-scm.com/docs/git) lists the transports allowed; tools without it were attacked that
  way ([CVE-2015-7545](https://bugzilla.redhat.com/show_bug.cgi?id=1269794)).
- **Go's `h1:` hash** is SHA-256 over a sorted list of each file's SHA-256 and name
  ([dirhash](https://pkg.go.dev/golang.org/x/mod/sumdb/dirhash)). The name of the form comes first, so another can follow.
- **SHA-256 is written already**, in `hype_link` and in its port, for the signature of a macOS executable.

## Several packages in one repository

- **Go** tags each: "the version v0.4.0 of that module must have the tag named gopls/v0.4.0"
  ([Go modules](https://go.dev/ref/mod#vcs-version)).
- **Cargo** has one tag or commit for the repository, and searches it for the crate by name
  ([Cargo](https://doc.rust-lang.org/cargo/reference/specifying-dependencies.html#specifying-dependencies-from-git-repositories)).
- **Swift** takes a package at the root of its repository alone, by users' accounts
  ([forum](https://forums.swift.org/t/allow-package-swift-to-not-be-at-the-root-of-the-repository/60431)).

## A check, by its parts

The compiler in Rust, a release build, x86-64 Linux, a high-end laptop CPU.

| Program | Read and parsed | Declarations | Bodies | Reflecting defaults | Instances | Whole |
|---|---|---|---|---|---|---|
| The compiler in Hype, 65,600 lines | 35 ms | 14 ms | 665 ms | 483 ms | 77 ms | 1.28 s |
| The library | 5 ms | 1.4 ms | 25 ms | 0.5 ms | 2.3 ms | 35 ms |

- **A body takes 3 ms a module on average** (665 ms over 203). So a program read afresh, with every declaration and the
  bodies of one file, takes about 55 ms where the whole takes 1.28 s.
- **The check of the compiler in Hype takes 69 MiB at its peak.**

## Language servers

- **An IDE is fast by what it leaves out**: "it's not the incrementality that makes an IDE fast. Rather, it's laziness"
  ([Three architectures](https://rust-analyzer.github.io/blog/2020/07/20/three-architectures-for-responsive-ide.html)).
  An index of the files alone is enough where names are declared explicitly and no macro adds any.
- **Against a framework of queries**: "The effectiveness of query-based compiler is limited by the dependency structure of
  the source language", and the advice is to cut the work by hand into coarse pieces
  ([matklad, 2026](https://matklad.github.io/2026/02/25/against-query-based-compilers.html)).
- **For Zig he proposes no cancelling**: edits go to a state of trees at once, and one analysis at a time brings the
  state of types after them ([2023](https://matklad.github.io/2023/05/06/zig-language-server-and-cancellation.html)).
- **gopls keeps each package's result in a file** and checks again what an edit reaches
  ([Go blog](https://go.dev/blog/gopls-scalability)). It is made for programs far larger than any in Hype.
- **Gleam's server** is a command of its compiler and has diagnostics, formatting, hover, definitions, references,
  completion, rename, symbols, signature help and folding
  ([Gleam](https://gleam.run/documentation/language-server-reference/)).
- **Positions**: "the only mandatory encoding is UTF-16"; a client may offer UTF-8, and the server picks. A request that
  is cancelled still gets an answer
  ([LSP 3.17](https://microsoft.github.io/language-server-protocol/specifications/lsp/3.17/specification/)). A server
  may ask for the whole text at each change; this was read in a summary of the specification, and is to be checked there.
- **Zed starts a server only from an extension's Rust code**, `language_server_command`, and an extension may not carry
  the server itself. It shows semantic tokens once a user turns them on
  ([Zed](https://zed.dev/docs/extensions/languages), [developing](https://zed.dev/docs/extensions/developing-extensions)).
- **VS Code's guide uses `vscode-languageclient`**, a package of npm's
  ([guide](https://code.visualstudio.com/api/language-extensions/language-server-extension-guide)).
