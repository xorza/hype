# Roadmap

The order the work is taken in. What each item decides is in `DESIGN.md` and [`unbuilt.md`](unbuilt.md);
an item gets a proposal when it is next, and leaves this list when it lands.

1. **[`hype fmt`](proposal-hype-fmt.md)**, so every program is written in the one style.
2. **[Debug info](proposal-debug-info.md)**: the line table, a PDB on Windows, and `--strip`.
3. **Threads**, while the library is small and no package depends on its signatures.
4. **The optimizing backend**. The parser in Hype is 11 times as slow as the one in Rust, and still reads 290,000
   lines a second ([measured](research/2026-12-22-fmt-port-debug-info.md)): no program waits for it yet.
5. **Packages**: fetching, `hype add`, `hype update`.
6. **`hype lsp`**.
7. **`async`**, and `Net` with it.

A map and sorting wait for the first program that needs them: the lexer uses neither, and the parser sorts only
its few errors.

With no place in the order yet: Windows on aarch64, locals and their types in the debug info, dynamic
linking on Linux.
