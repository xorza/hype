<p align="center"><img src="assets/logo.svg" alt="Hype logo" width="196" height="196"></p>

# Hype

A safe, strictly typed, compiled programming language with effects in every signature, no global
state and comptime metaprogramming. Its compiler, `hype`, is one executable with its own backend.

[`DESIGN.md`](docs/DESIGN.md) describes the language, [`compiler/rust/ARCHITECTURE.md`](compiler/rust/ARCHITECTURE.md) the compiler.

## Build

The compiler is written in Hype. The one in Rust, `bootstrap`, builds a first one, whose code is slow,
and that builds the one to keep:

```
cd compiler/rust
cargo run --bin bootstrap -- build ../hype/driver --output ../hype/driver/build/first.exe
../hype/driver/build/first.exe build ../hype/driver
```

writes `hype` to `compiler/hype/driver/build/<arch>-<os>/`. `rust-toolchain.toml` pins the Rust
compiler; rustup installs it on first use.

## Use

```
hype check [package]
```

reports every error in a package: a folder with a `package.hype` and a `src`, the current folder
where none is named. A part of the language it does not check yet is reported as that.

```
hype build [package] [--target <arch>-<os>] [--output <path>]
```

checks a package and writes its program as an executable, to `build/<target>/<name>` in the
package's folder unless `--output` names a path. The name is the manifest's `executable`, or `game`
for `name = "mona.game"`. The targets so far are `aarch64-linux` and `x86_64-linux`, a static
executable that links nothing; `aarch64-macos`, signed as a linker signs and ready to run on Apple
silicon; and `x86_64-windows`, whose executable ends in `.exe`. `--target` is needed on any other
machine.

```
hype run [package] [-- <arguments>]
```

builds the program for the machine it runs on, runs it, and ends with its status.

```
hype test [package] [--only <text>] [--jobs <count>]
```

runs each function marked `@test` of the package, for the machine it runs on, and ends with status
1 where one fails. `--only` runs those whose name holds the text.

```
hype fmt [package] [--check]
```

writes a package's files in the one style. `hype fmt --stdin` formats a text from the standard input
to the standard output, for an editor.

```
hype add <address> [folder] [--as <name>] [--at <tag or commit>]
hype update [name]...
```

`add` makes a package of a git repository a dependency of the package or the workspace in the current
folder, at its newest version, and `update` moves such dependencies to theirs. A program starts with the
library, which has no version yet, so it is named by the commit the compiler was built from, as
`git rev-parse HEAD` tells it in this repository:

```
hype add https://github.com/xorza/hype library/std --at <commit>
```

The library has `unsafe` code, which the program's `package.hype` allows by a line of its own:

```
allow_unsafe = ["hype.std"]
```

```
hype lsp
```

answers an editor by the [language server protocol](https://microsoft.github.io/language-server-protocol/).
[`editors/zed`](editors/zed) is an extension for Zed that starts it. Zed shows exact colors and the types that are
not written once its settings say `"semantic_tokens": "combined"` and `"inlay_hints": { "enabled": true }`.

[`examples/tour`](examples/tour) is a package to try them on: a manifest, a `main`, a module,
and a comment for each thing it shows.

## License

Licensed under either of

- [Apache License, Version 2.0](LICENSE-APACHE)
- [MIT license](LICENSE-MIT)

at your option.

The widths of characters in `compiler/rust/crates/source/src/width/table.rs` are derived from the Unicode
Character Database, under the [Unicode License v3](LICENSE-UNICODE).
