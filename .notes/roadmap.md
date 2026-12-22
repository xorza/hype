# Roadmap

The order the work is taken in. What each item decides is in `DESIGN.md` and [`unbuilt.md`](unbuilt.md);
an item gets a proposal when it is next, and leaves this list when it lands.

1. **The optimizing backend, in Hype**. The compiler in Hype builds itself in 9 seconds, 4 times as long as the one in
   Rust ([measured](research/2026-12-22-compiler-in-hype-measured.md)).
2. **Packages**: fetching, `hype add`, `hype update`.
3. **`hype lsp`**.
4. **`async`**, and `Net` with it; then `run` and `test` in the compiler in Hype.

With no place in the order yet: Windows on aarch64, locals and their types in the debug info, dynamic
linking on Linux.
