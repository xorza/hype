<p align="center"><img src="assets/logo.svg" alt="Hype logo" width="196" height="196"></p>

# Hype

A safe, strictly typed, compiled programming language with effects in every signature, no global
state and comptime metaprogramming. Its compiler, `hype`, is one executable with its own backend.

[`DESIGN.md`](docs/DESIGN.md) is the language, [`compiler/rust/ARCHITECTURE.md`](compiler/rust/ARCHITECTURE.md) the shape
its compilers share, and the [roadmap](docs/roadmap.md) what comes next.

## Build

The compiler is written in Hype. Start with either C or Rust, then have the first `hype` build
itself. Both routes produce the same optimized `hype` in `build/<arch>-<os>/`. Run one set of
commands from the repository root.

### From C

The [C bootstrap](compiler/c/AGENTS.md) uses only the host C library and system APIs. With
CMake 4.5 or newer, TinyCC and Make, run

```sh
cd compiler/c
cmake --preset tcc
cmake --build --preset tcc --target bootstrap-c
build/tcc/bootstrap-c build ../hype/driver --output ../../build/first.exe
../../build/first.exe build ../hype/driver
```

On Windows, use `cmake --preset tcc -G Ninja` for the configure step. The `native` preset
uses the platform compiler instead. See the [C workflows](compiler/c/AGENTS.md#verification)
for other compilers and tests.

### From Rust

`rust-toolchain.toml` pins the Rust compiler. Rustup installs it on first use.

```sh
cd compiler/rust
cargo run --bin bootstrap -- build ../hype/driver --output ../../build/first.exe
../../build/first.exe build ../hype/driver
```

## Use

`hype help` lists the commands: they check, build, run, test and format a package, add and update what it depends on, and
answer an editor. A package is a folder with a `package.hype` and a `src`; [`examples/tour`](examples/tour) is one to try
them on, with a comment for each thing it shows.

`hype build` writes an executable for Linux on aarch64 and x86-64, for macOS on Apple silicon and for Windows on x86-64, from
any of them.

The compiler holds `core`, with `Option`, `Vec` and what else needs no system. What asks the system, as printing does, is in
`std`, which has no release yet, so it is named by the commit the compiler was built from, as `git rev-parse HEAD` tells it
in this repository:

```
hype add https://github.com/xorza/hype library/std --at <commit>
```

`std` has `unsafe` code, which the program's `package.hype` allows by a line of its own:

```
allow_unsafe = ["hype.std"]
```

A package that uses an effect of another one, as the network, is allowed that by name too, `allow_effects = (Net: ["mona.http"])`.

`hype lsp` answers an editor by the [language server protocol](https://microsoft.github.io/language-server-protocol/).
[`editors/zed`](editors/zed) is an extension for Zed that starts it. Zed shows exact colors and the types that are
not written once its settings say `"semantic_tokens": "combined"` and `"inlay_hints": { "enabled": true }`.

## License

Licensed under either of

- [Apache License, Version 2.0](LICENSE-APACHE)
- [MIT license](LICENSE-MIT)

at your option. What is translated of other projects has their licenses, beside it: [`library/crypto`](library/crypto) is
[Go's](library/crypto/LICENSE), and [`library/tls`](library/tls) is [rustls' and webpki's](library/tls/LICENSE).

The widths of characters in `compiler/rust/crates/source/src/width/table.rs` are derived from the Unicode
Character Database, under the [Unicode License v3](LICENSE-UNICODE).
