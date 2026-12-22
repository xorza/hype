# Roadmap

The order the work is taken in. What each item decides is in `DESIGN.md` and [`unbuilt.md`](unbuilt.md);
an item gets a proposal when it is next, and leaves this list when it lands.

1. **The rest of the compiler in Hype**: the check, `Mir`, the backend and the linker, until it builds itself:
   [proposal](proposal-compiler-in-hype.md).
2. **The optimizing backend, in Hype**. The parser in Hype is 11 times as slow as the one in Rust, and still reads 290,000
   lines a second ([measured](research/2026-12-22-fmt-port-debug-info.md)): no program waits for it yet.
3. **Packages**: fetching, `hype add`, `hype update`.
4. **`hype lsp`**.
5. **`async`**, and `Net` with it.

With no place in the order yet: Windows on aarch64, locals and their types in the debug info, dynamic
linking on Linux.
