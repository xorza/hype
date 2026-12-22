# Roadmap

The order the work is taken in. What each item decides is in `DESIGN.md` and [`unbuilt.md`](unbuilt.md);
an item gets a proposal when it is next, and leaves this list when it lands.

1. **Debug info**: the line table and the functions' names, and `--strip`.
2. **`hype test`**.
3. **Library basics**: a map, sorting, searching and splitting text, reading numbers.
4. **The first real program**: Hype's lexer and parser in Hype, held to `tests/syntax/`.
5. **`hype fmt`**.
6. **Packages**: fetching, `hype add`, `hype update`.
7. **The optimizing backend**, led by what the first real program measures.
8. **Threads**.
9. **`hype lsp`**.
10. **`async`**, and `Net` with it.

With no place in the order yet: Windows on aarch64, locals and their types in the debug info, dynamic
linking on Linux.
