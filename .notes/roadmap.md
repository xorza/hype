# Roadmap

The order the work is taken in. What each item decides is in `DESIGN.md` and [`unbuilt.md`](unbuilt.md);
an item gets a proposal when it is next, and leaves this list when it lands.

1. **[`hype fmt`](proposal-hype-fmt.md)**, so the first real program is written in the one style.
2. **[The first real program](proposal-parser-in-hype.md)**: Hype's lexer and parser in Hype, held to
   `tests/syntax/`.
3. **[Debug info](proposal-debug-info.md)**: the line table, a PDB on Windows, and `--strip`.
4. **Threads**, while the library is small and no package depends on its signatures.
5. **The optimizing backend**, led by what the first real program measures. It goes before threads if that
   program is too slow to use.
6. **Packages**: fetching, `hype add`, `hype update`.
7. **`hype lsp`**.
8. **`async`**, and `Net` with it.

A map and sorting wait for the first program that needs them: the lexer and the parser use neither.

With no place in the order yet: Windows on aarch64, locals and their types in the debug info, dynamic
linking on Linux.
