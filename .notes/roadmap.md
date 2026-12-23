# Roadmap

The order the work is taken in. What each item decides is in `DESIGN.md` and [`unbuilt.md`](unbuilt.md);
an item gets a proposal when it is next, and leaves this list when it lands.

1. **The optimizing backend, in Hype**. The compiler in Hype builds itself in 9 seconds, 4 times as long as the one in
   Rust ([measured](research/2026-12-22-compiler-in-hype-measured.md)).
2. **Windows on aarch64**, at any time from here on: the calling convention and the runtime of its own, and the arm64
   parts of the executable and its PDB. `windows-11-arm` joins CI with it. In both compilers, so that system builds from
   source.
3. **What a result refers to**: a `from` where several parameters could be meant, and `from static`
   ([proposal](proposal-result-sources.md)). After batch 7 of the [audit's](proposal-language-audit.md), and before packages, as
   it changes what a published signature means.
4. **Packages**: fetching, `hype add`, `hype update` ([proposal](proposal-packages.md)).
5. **`hype lsp`** ([proposal](proposal-lsp.md)).
6. **`async`**, and `Net` with it.

Packages, `lsp` and `async` are written in the compiler in Hype alone.

With no place in the order yet: locals and their types in the debug info, dynamic linking on Linux.
