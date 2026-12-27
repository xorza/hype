# To the first release

The first release of Hype, and what who takes it needs, in the order it is recommended to be taken in. What comes before it and after is in the
[roadmap](roadmap.md), whose rules hold here too: an item leaves when it lands.

## The release

1. **Executables of `hype` to download**, which CI builds on each system.
2. **A command that makes a new package**, whose manifest a person writes by hand now, the line that allows `std` its `unsafe` code among it.
3. **Documentation made from a package**, in Markdown, of what it exports. Whoever takes the library from elsewhere reads its source until then.
4. **A guide for who starts**: how to install it, a first program, and what is unlike other languages, as effects, a `defer` and a value that must be
   closed. There are `DESIGN.md`, which gives reasons, and the packages of `examples/`.
5. **The tag `v0.1.0`**, by which a program elsewhere takes the library.

## Right after it

6. **The released `hype` builds the next one too**, and what that builds is held to what the bootstrap leads to, byte for byte. It is a way that no C compiler
   has a part in, by [diverse double compiling](https://dwheeler.com/trusting-trust/). Until then the ways are the C compilers that CI has: TinyCC, GCC, Clang and Visual Studio's.
7. **VS Code starts `hype lsp`**, as Zed does, by the `hype` that a release has.
8. **LLDB shows an enum right, with no script.** It lists every variant of the form that gdb shows well, and may take the wrong tag where that is not
   the first field. That is by its source, not tried, and matters once the types are written. What is looked into: a form
   that both read, one of its own for a `dSYM`, a script that comes with `hype`, and a change of LLDB.
