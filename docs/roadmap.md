# Roadmap

The order the work is taken in. What each item decides is in `DESIGN.md` and [`unbuilt.md`](unbuilt.md);
an item gets a proposal when it is next, and leaves this list when it lands.

1. **The forms the compiler does not check yet**, those of [`Unbuilt`](../compiler/hype/sema/src/program/unbuilt.hype): each is
   built, or refused in `DESIGN.md`, by [its proposal](proposal-unchecked-forms.md). The answers come before the release, as "yet"
   promises a program something; what is built may come after it.
2. **The first release**, the tag `v0.1.0` by which a program elsewhere takes the library, with a rule for a version before
   `1.0.0` that breaks, and executables of `hype` to download. Whether a parameter may have a default value is
   [decided](DESIGN.md#not-decided-yet) before it.
3. **VS Code starts `hype lsp`**, as Zed does.
4. **Documentation made from a package**, in Markdown, of what it exports.
5. **Locals and their types in the debug info.**
6. **Dynamic linking on Linux**, and on macOS of a library other than the system's.
7. **A type for memory changed behind a shared reference**, then tags hidden in a payload and fields moved within a struct.
8. **The compiler in Rust, cut down.**

What waits for a program that needs it has no place in the order: random numbers, what the network lacks, benches and long
paths on Windows.
