# To the first release

The first release of Hype, and what who takes it needs, in the order it is recommended to be taken in. What comes before it and after is in the
[roadmap](roadmap.md), whose rules hold here too: an item leaves when it lands.

## The release

1. **A rule for a version before `1.0.0` that breaks**.
2. **Executables of `hype` to download**, which CI builds on each system.
3. **A command that makes a new package**, whose manifest a person writes by hand now, the line that allows `std` its `unsafe` code among it.
4. **Documentation made from a package**, in Markdown, of what it exports. Whoever takes the library from elsewhere reads its source until then.
5. **A guide for who starts**: how to install it, a first program, and what is unlike other languages, as effects, a `defer` and a value that must be
   closed. There are `DESIGN.md`, which gives reasons, and the packages of `examples/`.
6. **The tag `v0.1.0`**, by which a program elsewhere takes the library.

## Right after it

7. **VS Code starts `hype lsp`**, as Zed does, by the `hype` that a release has.
8. **LLDB shows an enum right, with no script.** It lists every variant of the form that gdb shows well, and may take the wrong tag where that is not
   the first field. That is by its source, not tried, and matters once the types are written. What is looked into: a form
   that both read, one of its own for a `dSYM`, a script that comes with `hype`, and a change of LLDB.

## Before `1.0.0`

9. **How an exported effect gains an operation.** One that is added breaks each implementation in another package, as every fake of `Fs` in a test,
   which is taken until `1.0.0` and no longer after it. The options found: an impl of a foreign effect ends in `..`, and what it lacks panics as it is
   called; an operation may have a body, as [Rust's provided methods](https://doc.rust-lang.org/reference/items/traits.html), against `DESIGN.md`,
   which has none in an effect; or an effect never grows, and an addition is a second effect.
