# What a check on several threads could take

`hype check compiler/hype/driver` with nothing kept, on a laptop, x86-64 Linux, on 2026-12-28. The check is one thread's, 3.03 s of it.

Where its time goes, by 1,655 samples of stacks of 64 KiB, some of which lie in two rows:

| Part | Share |
| --- | --- |
| moves, borrows and the flow behind them, which only read the program | 28% |
| of that, for bodies that the walk over the instances checks as it meets them | 19% |
| under a comptime value | 22% |
| lowering | 9% |
| the walk itself | 8% |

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

What it fills in that is computed when it is first asked for, by the end of the check: 17,201 bodies, 15,703 signatures, 14,345 comptime values, 10,973 goals of the solver, 10,034 layouts and 392 shapes.

If bodies were checked 256 at a time, each over the program as it was before the 256:

| What | Share |
| --- | --- |
| bodies that use what an earlier one of the same 256 filled in | 13% |
| the same, with every signature read before the first body | 3.6%, with 14% of what bodies fill in |
| steps of the walk that do | 0.6%, with 4% |

So 5.6% of the work would be done again by one thread, and 8 threads would be at most 5.7 times as fast. Where each read of a table asks which of two it is in, for all tables of the compiler, one thread takes 7.7% more instructions.

With moves and borrows alone on threads the check is at most 1.36 times as fast, and 1.08 times while the walk checks a body as it meets it.

A `Program` with a `&Program` in it is an error at 41 places of `sema` and at 41 more of `driver`: a struct has one lifetime for all that it holds, so what keeps a `&mut Program`, as `Lowerer` and `Destroyer` do, cannot keep that one.

What each package takes to check once its dependencies are known to be right: `sema` 741 ms, `serial` 657, `driver` 487, `lsp` 484, `ir` 329, `std` 327, `ide` 282, `codegen` 186, and the ten others 659
together. The longest chain of packages that wait for each other, from `std` through `sema`, `ide` and `lsp` to `driver`, is 2.56 s.

In the gate: the first `hype`, which `bootstrap-c` builds without optimizing it, checks for 22.8 of the 29 s in which it builds the second one on an idle machine.
Beside the rest of a gate of 85 s it takes 65, from second 20 to the end. The next to end is `hype test` of the workspace, at second 82, and the cases end at 76.
