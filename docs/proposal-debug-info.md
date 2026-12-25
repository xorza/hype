# Parameters, locals and types in a PDB

DWARF [has them](../compiler/hype/link/AGENTS.md), and the [linker's object](../compiler/hype/link/src/object.hype) holds them with no format in them. A
PDB has the lines, the calls and the names of functions alone. What debuggers do with each choice, and the sizes, are
[here](research/2026-12-25-addresses-tests-editor-debug.md#locals-and-types-in-the-debug-info).

## Mine, to be refused

- **A type has its name in C++'s form**, `world::Shape` and `Vec<i64>`, as Visual Studio's rules [match no
  other](https://github.com/rust-lang/rust/issues/36503). The language there stays C, as today. Refused: the name that DWARF has.
- **An enum is a union with a line for each variant**, and the rules that show the right one stand [in the PDB
  itself](https://learn.microsoft.com/en-us/cpp/build/reference/natvis-add-natvis-to-pdb), so no one installs them.
- **`Vec`, `String` and `Box` are shown as the structs they are.** The rules may show them well at little cost, which waits until someone asks.
- **A PDB's block is one run of code**, so a local of one with several stands in the block around it.
- **A local that is a constant for part of its life is "optimized out" there**, which the format cannot say otherwise.

`DESIGN.md` states what is shown, and `link/AGENTS.md` takes the rest over.
