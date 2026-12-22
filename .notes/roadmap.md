# Roadmap

The order the work is taken in. What each item decides is in `DESIGN.md` and [`unbuilt.md`](unbuilt.md);
an item gets a proposal when it is next, and leaves this list when it lands.

1. **Threads**, while the library is small and no package depends on its signatures: [proposal](proposal-threads.md).
2. **The rest of the compiler in Hype**: the check, `Mir`, the backend and the linker, until it builds itself:
   [proposal](proposal-compiler-in-hype.md).
3. **The optimizing backend, in Hype**. The parser in Hype is 11 times as slow as the one in Rust, and still reads 290,000
   lines a second ([measured](research/2026-12-22-fmt-port-debug-info.md)): no program waits for it yet.
4. **Packages**: fetching, `hype add`, `hype update`.
5. **`hype lsp`**.
6. **`async`**, and `Net` with it.

With no place in the order yet: Windows on aarch64, locals and their types in the debug info, dynamic
linking on Linux.
