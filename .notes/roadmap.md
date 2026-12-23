# Roadmap

The order the work is taken in. What each item decides is in `DESIGN.md` and [`unbuilt.md`](unbuilt.md);
an item gets a proposal when it is next, and leaves this list when it lands.

1. **The optimizing backend, in Hype** ([proposal](proposal-optimizing-backend.md)). The compiler in Hype checks itself in
   10.7 seconds, the one in Rust in 1.4 ([measured](research/2026-12-23-optimizing-backend.md)).
2. **Data known at compile time**, lent for as long as the program runs, with texts in it
   ([proposal](proposal-comptime-tables.md)).
3. **Packages**: fetching, `hype add`, `hype update` ([proposal](proposal-packages.md)).
4. **`hype lsp`** ([proposal](proposal-lsp.md)).
5. **`async`**, and `Net` with it.

Packages, `lsp` and `async` are written in the compiler in Hype alone.

With no place in the order yet: locals and their types in the debug info, dynamic linking on Linux.
