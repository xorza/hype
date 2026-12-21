<p align="center"><img src="assets/logo.svg" alt="Hype logo" width="196" height="196"></p>

# Hype

A safe, strictly typed, compiled programming language with effects in every signature, no global
state and comptime metaprogramming. Its compiler, `hype`, is one executable with its own backend.

[`DESIGN.md`](DESIGN.md) describes the language.

## Build

```
cargo build --bin hype
```

`rust-toolchain.toml` pins the Rust compiler; rustup installs it on first use.

## Use

```
hype check [package]
```

reports every error in a package: a folder with a `package.hype` and a `src`, the current folder
where none is named. So far it checks the manifest, the syntax of every file and, in a package
that parses, numbers, `bool`, structs and their methods, references, what is copied and what is
moved, functions, modules and the control flow between them. A part of the language it does not
check yet is reported as that.

```
hype interpret [package]
```

checks a package and runs its program in the compiler, from the `fn main` of `src/main.hype`. A
panic prints where it happened and ends the run with status 101. Until a library can print, a
program prints a number through `unsafe extern fn debug_i64(x: i64)`, which the interpreter and an
executable both answer. A program that holds a reference is checked and not run yet: `interpret`,
`build` and `run` say where the first one is.

```
hype build [package] [--target <arch>-<os>] [--output <path>]
```

checks a package and writes its program as an executable, to `build/<target>/<package>` in the
package's folder unless `--output` names a path: `game` for a manifest's `name = "mona.game"`.
The targets so far are `aarch64-linux`, a static executable that links nothing, and
`aarch64-macos`, signed as a linker signs and ready to run on Apple silicon; `--target` is
needed on any other machine.

```
hype run [package]
```

builds the program for the machine it runs on, runs it, and ends with its status.

[`examples/tour`](examples/tour) is a package to try them on: a manifest, a `main`, two modules,
and a comment for each thing it shows.

## License

Licensed under either of

- [Apache License, Version 2.0](LICENSE-APACHE)
- [MIT license](LICENSE-MIT)

at your option.

The widths of characters in `crates/hype_source/src/width/table.rs` are derived from the Unicode
Character Database, under the [Unicode License v3](LICENSE-UNICODE).
