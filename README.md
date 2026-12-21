<p align="center"><img src="assets/logo.svg" alt="Hyperion logo" width="196" height="196"></p>

# Hyperion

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
where none is named. So far it reads the manifest and the syntax of every file.

## License

Licensed under either of

- [Apache License, Version 2.0](LICENSE-APACHE)
- [MIT license](LICENSE-MIT)

at your option.
