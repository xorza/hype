# Roadmap

The order the work is taken in. What each item decides is in `DESIGN.md` and [`unbuilt.md`](unbuilt.md);
an item gets a proposal when it is next, and leaves this list when it lands.

1. **The first release**, the tag `v0.1.0` by which a program elsewhere takes the library, with a rule for a version before
   `1.0.0` that breaks, and executables of `hype` to download. Whether a parameter may have a default value is
   [decided](DESIGN.md#not-decided-yet) before it.
2. **VS Code starts `hype lsp`**, as Zed does.
3. **Documentation made from a package**, in Markdown, of what it exports.
4. **Locals and their types in the debug info.**
5. **Dynamic linking on Linux**, and on macOS of a library other than the system's.

What waits for closer research has no place in the order: a type for memory changed behind a shared reference, with the layouts that come after it,
and a random address for an executable on Linux. Nor has what waits for a program that needs it: random numbers, what the network lacks, benches and long
paths on Windows.
