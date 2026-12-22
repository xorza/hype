# Roadmap

The order the work is taken in. What each item decides is in `DESIGN.md` and [`unbuilt.md`](unbuilt.md);
an item gets a proposal when it is next, and leaves this list when it lands.

1. **x86-64 Linux, then x86-64 Windows**: [`proposal-x86-64.md`](proposal-x86-64.md).
2. **Debug info**: the line table and the functions' names, and `--strip`.
3. **`hype test`**.
4. **Library basics**: a map, sorting, searching and splitting text, reading numbers.
5. **The first real program**: Hype's lexer and parser in Hype, held to `tests/syntax/`.
6. **`hype fmt`**.
7. **Packages**: fetching, `hype add`, `hype update`.
8. **The optimizing backend**, led by what the first real program measures.
9. **Threads**.
10. **`hype lsp`**.
11. **`async`**, and `Net` with it.

With no place in the order yet: Windows on aarch64, locals and their types in the debug info, dynamic
linking on Linux.
