<p align="center"><img src="assets/logo.svg" alt="Hype logo" width="196" height="196"></p>

# Hype

A safe, strictly typed, compiled programming language with effects in every signature, no global
state and comptime metaprogramming. Its compiler, `hype`, is one executable with its own backend.

[`DESIGN.md`](docs/DESIGN.md) is the language, [`compiler/hype/ARCHITECTURE.md`](compiler/hype/ARCHITECTURE.md) the shape
of its compiler, and the [roadmap](docs/roadmap.md) what comes next.

## No promises

Hype is a hobby project. No version promises anything about the next: the language, the library, the manifests, the file formats and the commands
change whenever a better way is found, with no notice and no way to keep the old one. Expect an update to break your program.

## Build

Both compilers implement [one language](docs/DESIGN.md#implementation). The C compiler supports only `build` and `check` on local sources. Use `hype` for the rest of the toolchain.
The C compiler builds the first `hype`, which then builds itself into
`build/<arch>-<os>/`. The [bootstrap](compiler/c/AGENTS.md) uses only the host C library and system APIs. With
CMake 4.5 or newer, TinyCC and Make, run from the repository root

```sh
cd compiler/c
cmake --preset tcc
cmake --build --preset tcc --target bootstrap-c
../../build/c/tcc/bootstrap-c build ../hype/driver --output ../../build/first.exe
../../build/first.exe build ../hype/driver
```

On Windows, use `cmake --preset tcc -G Ninja` for the configure step. The `native` preset
uses the platform compiler instead. See the [C workflows](compiler/c/AGENTS.md#verification)
for other compilers. The [tests](tests/harness/AGENTS.md#verification) of both compilers need Rust too, whose
version `tests/harness/rust-toolchain.toml` pins.

## Use

`hype help` lists the commands: they check, build, run, test and format a package, add and update what it depends on, and
answer an editor. A package is a folder with a `package.hon` and a `src`; [`examples/tour`](examples/tour) is one to try
them on, with a comment for each thing it shows.

`hype build` writes an executable for Linux on aarch64 and x86-64, for macOS on Apple silicon and for Windows on x86-64, from
any of them.

The compiler holds `core`, with `Option`, `Vec` and what else needs no system, and `std`, which asks the system, as printing
does. Every package has `core`, and one that uses `std` says so in its manifest, `dependencies: (std: Compiler)`. The other packages of [`library`](library) are named by the commit the compiler was built from,
as `git rev-parse HEAD` tells it in this repository:

```
hype add https://github.com/xorza/hype library/linear --at <commit>
```

One that has `unsafe` code is allowed it by a field of the program's `package.hon`, `allow_unsafe: ["hype.platform"]`.
A package that uses an effect of another one, as the network, is allowed that by name too, `allow_effects: (Net: ["mona.http"])`.

`hype lsp` answers an editor by the [language server protocol](https://microsoft.github.io/language-server-protocol/).
[`editors/zed`](editors/zed) is an extension for Zed that starts it. Zed shows exact colors and the types that are
not written once its settings say `"semantic_tokens": "combined"` and `"inlay_hints": { "enabled": true }`.

## License

Licensed under either of

- [Apache License, Version 2.0](LICENSE-APACHE)
- [MIT license](LICENSE-MIT)

at your option. What is translated of other projects has their licenses, beside it: [`library/crypto`](library/crypto) is
[Go's](library/crypto/LICENSE), and [`library/tls`](library/tls) is [rustls' and webpki's](library/tls/LICENSE).

The functions of an `f32` in `library/core/src/elementary.hype`, and so in each `hype`, are ported from
[CORE-MATH](https://core-math.gitlabpages.inria.fr/), under the MIT license that stands in that file.

The widths of characters in `library/std/src/terminal/width/table.hype` and `compiler/c/src/source/width.inc`, and the upper and lower
cases in `library/core/src/unicode.hype`, are derived from the Unicode Character Database, under the
[Unicode License v3](LICENSE-UNICODE). What `library/platform` declares of GameInput is from Microsoft's header, under [its license](library/platform/LICENSE-GameInput).
