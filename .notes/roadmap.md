# Roadmap

The order the work is taken in. What each item decides is in `DESIGN.md` and [`unbuilt.md`](unbuilt.md);
an item gets a proposal when it is next, and leaves this list when it lands.

1. **Library basics**: searching and splitting text, reading numbers:
   [`proposal-text-and-numbers.md`](proposal-text-and-numbers.md).
2. **`hype fmt`**, so the first real program is written in the one style.
3. **The first real program**: Hype's lexer and parser in Hype, held to `tests/syntax/`.
4. **Debug info**: the line table and the functions' names, and `--strip`.
5. **Threads**, while the library is small and no package depends on its signatures.
6. **The optimizing backend**, led by what the first real program measures. It goes before threads if that
   program is too slow to use.
7. **Packages**: fetching, `hype add`, `hype update`.
8. **`hype lsp`**.
9. **`async`**, and `Net` with it.

A map and sorting wait for the first program that needs them: the lexer and the parser use neither.

With no place in the order yet: Windows on aarch64, locals and their types in the debug info, dynamic
linking on Linux.
