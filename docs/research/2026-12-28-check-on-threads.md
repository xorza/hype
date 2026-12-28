# What a check on several threads could take

`hype check compiler/hype/driver` with nothing kept, on a laptop, x86-64 Linux, on 2026-12-28. The check is one thread's, 3.03 s of it.

Where its time goes, by 1,696 samples of the stack, each cut off at 16 KiB, so what is deep in a recursion is counted too low:

| Part | Share |
| --- | --- |
| lowering a body, with its moves, borrows and drops | 37% |
| of that, moves and borrows, which only read the program | 26% |
| reaching instances and writing their bodies | 20% |
| comptime values, wherever they are asked for | 18% |
| reading the declarations | 2% |

What the check of a body adds to the tables that all bodies share, over 13,653 bodies:

| Rows | Added | By how many bodies |
| --- | --- | --- |
| types | 27,011 | 4,600 |
| lists of types | 8,533 | 3,919 |
| arguments | 12,502 | 3,139 |
| values | 19,273 | 2,982 |
| instances of generic functions | 4,304 | 2,629 |
| definitions, as closures and what is specialized | 16,113 | 4,265 |
| data | 11,111 | 3,334 |
| any of these | 98,847 | 9,267 |

What each package takes to check once its dependencies are known to be right: `sema` 741 ms, `serial` 657, `driver` 487, `lsp` 484, `ir` 329, `std` 327, `ide` 282, `codegen` 186, and the ten others 659
together. The longest chain of packages that wait for each other, from `std` through `sema`, `ide` and `lsp` to `driver`, is 2.56 s.

In the gate: the first `hype`, which `bootstrap-c` builds without optimizing it, checks for 22.8 of the 29 s in which it builds the second one on an idle machine.
Beside the rest of a gate of 85 s it takes 65, from second 20 to the end. The next to end is `hype test` of the workspace, at second 82, and the cases end at 76.
