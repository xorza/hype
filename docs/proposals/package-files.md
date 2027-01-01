# Files that a package names by address and hash

A field of the manifest, `files`: what a program needs beside it and no Hype source can give, as a C library. `hype` fetches the one for the target, holds it to its hash and puts it beside the executable. The facts are [here](../research/2026-12-26-sqlite-watch-folders-archives.md#files-of-a-package). The first package with one is [`hype.sqlite`](sqlite.md). It is a field of the struct that [a manifest is](../DESIGN.md#modules).

## Why

A build of SQLite is 1.6 to 1.9 MB for each of six targets, and every update would stay in the repository for good. Today nothing takes such a file along: the hash of a package and the cache are of its source and its [`assets/`](../DESIGN.md#files-that-become-data), which lie in the repository and go into the program, and `hype build` writes the executable and what a debugger reads.

## What it looks like

```
// library/sqlite/package.hon
Package(
    name: "hype.sqlite",
    version: "0.1.0",
    has_unsafe: true,
    files: [
        File(target: "x86_64-linux", name: "libsqlite3.so", url: "https://example.org/sqlite-3.55.0/x86_64-linux.so", hash: "sha256:..."),
        File(target: "x86_64-windows", name: "sqlite3.dll", url: "https://example.org/sqlite-3.55.0/x86_64-windows.dll", hash: "sha256:..."),
    ],
)
```

A program that depends on it says nothing. `hype build --target x86_64-windows` writes `build/x86_64-windows/notes.exe` and `build/x86_64-windows/sqlite3.dll`.

The types, beside `Package` in `manifest`, which takes `target` among its dependencies for the first:

```
/// `File(target: "x86_64-linux", …)`: what a build for one target puts beside the executable.
export struct File {
    export target: Target,
    export name: Stated<FileName>,
    export url: String,             // `https` alone
    export hash: FileHash,
}

/// One name of a file, which every system takes.
export struct FileName { text: String }

/// The SHA-256 of a file's bytes, `sha256:…`. The `h2:…` of a package is that of a list of files.
export struct FileHash { digest: Array<u8, 32> }

pub struct Package { …, pub files: Vec<File> }
```

## Decisions

- **The address and the hash stand in the manifest**, as in SwiftPM's [`binaryTarget`](https://github.com/swiftlang/swift-evolution/blob/main/proposals/0272-swiftpm-binary-dependencies.md) and Julia's [`Artifacts.toml`](https://pkgdocs.julialang.org/v1/artifacts/). The hash by which a program names a package covers its manifest, so it holds its files too, and who changes what lies at the address changes nothing but gets an error.
  - Refused: the files in the repository, as [NuGet's packages](https://learn.microsoft.com/en-us/nuget/create-packages/native-files-in-net-packages) have them, which grows with each update; a program of the package that runs as it is built, as [Dart's hooks](https://dart.dev/tools/hooks) and Rust's `build.rs`, which may do anything on the machine of whoever builds.
- **Only the file of the target is fetched, and only by what makes an executable**: `build`, `run`, `test` and `bench`. `check`, `fmt` and the language server ask no network for one, and a package that is only checked needs none.
- **It is fetched by the machine's `curl`**, as packages are by its `git`: `https` alone, through each redirect too, an end to a connection that stands still, 256 MiB at most. Where there is none, the error says so.
- **It is kept in the cache by its hash**, in `files/` beside `repositories/`, outside the limit of [what the compiler made](../../compiler/hype/driver/AGENTS.md#what-the-compiler-made), as the address may be gone. It is written beside its place and moved there, and held to the hash again as it is read, as a package is. So a second build needs no network, and two packages with one file keep it once.
- **A package with `files` has to say `has_unsafe: true`**, so the program that is built names it in `allow_unsafe`. A library's machine code can do all that `unsafe` code can. So `files` count as such code, and a package that has nothing else of the kind is not told that it [has none](../DESIGN.md#unsafe-code).
- **One file for an entry, as it lies there**, and nothing is unpacked.
  - Refused: archives, by which the compiler reads zip and tar, with their holes, before it has checked much.
- **`name` is one name of a file**, by the rule for the names in a repository. Two packages that give one name to two contents are an error that names both, and so is a file with the name of the executable or of what a debugger reads. Capitals alone make no other name.
- **A target without an entry is no error**, as a library may be needed on one system alone. The program finds it missing as it loads it.
- **`x86_64-linux-musl` is a target of its own here too**, and takes no file of `x86_64-linux`: a library made for glibc does not load there. On a machine with musl alone that is [what a build is for](../DESIGN.md#unsafe-code), so a package that is to run there has an entry for it.
- **A file that is there already with the same bytes is left alone**, as Windows writes over none that a program has open.
- **An address that is gone breaks a build where no cache has the file**, as a repository's does, and a pin of the package names another.
  - Refused: several addresses for one file, and a mirror.
- **Both compilers check the manifest.** Only `hype` [fetches files](../DESIGN.md#implementation).

## Plan

1. **The field in both compilers**: `File` beside `Package`, each error in the shared cases, and `has_unsafe` asked for. In `err_unsafe_of_nothing`, a package that has `files` alone is right.
2. **`hype` fetches and keeps it**, and puts it beside the executable. Tests against a server on this machine: the right file; another hash, whose error shows both; a redirect to `http`; one that is too large; one cut short; no network with a full and an empty cache; a build for another target; two packages with one name; a file named as the executable; tests of a package that find it; a program that is built already, whose file was taken away. The [cache's](../../compiler/hype/driver/AGENTS.md#what-the-compiler-made) record of a built program gets the size and the time of each such file, as it has them of the executable, so one that is missing is put there again.
3. **`DESIGN.md` has the field**, with "Unsafe code" saying that a file beside the executable may come by it.
