# Roadmap

The order the work is taken in. What each item decides is in `DESIGN.md` and [`unbuilt.md`](unbuilt.md);
an item gets a proposal when it is next, and leaves this list when it lands.

1. **`hype test`**: [`proposal-hype-test.md`](proposal-hype-test.md).
2. **Library basics**: searching and splitting text, reading numbers:
   [`proposal-text-and-numbers.md`](proposal-text-and-numbers.md).
3. **`hype fmt`**, so the first real program is written in the one style.
4. **The first real program**: Hype's lexer and parser in Hype, held to `tests/syntax/`.
5. **Debug info**: the line table and the functions' names, and `--strip`.
6. **Threads**, while the library is small and no package depends on its signatures.
7. **The optimizing backend**, led by what the first real program measures. It goes before threads if that
   program is too slow to use.
8. **Packages**: fetching, `hype add`, `hype update`.
9. **`hype lsp`**.
10. **`async`**, and `Net` with it.

A map and sorting wait for the first program that needs them: the lexer and the parser use neither.

With no place in the order yet: Windows on aarch64, locals and their types in the debug info, dynamic
linking on Linux.
