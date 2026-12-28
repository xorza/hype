# A record for each package that is asked for

2026-12-29, on a high-end x86-64 laptop. For what [the driver's guide](../../compiler/hype/driver/AGENTS.md#what-the-compiler-made) decides of it. `hype check .` in this repository, 53 packages, after a function is added to one of them. Medians of three, in seconds.

| The package that is changed | One record of all | A record each | With the bodies of a build |
|---|---:|---:|---:|
| None yet, and nothing is kept | 3.83 | 4.01 | |
| Nothing since the last check | 0.04 | 0.05 | 0.05 |
| `window` | 3.87 | 0.43 | 0.39 |
| `crypto` | 4.02 | 0.96 | 0.85 |
| `lsp` | 4.01 | 1.84 | 0.82 |
| `codegen` | 4.09 | 1.83 | 0.74 |
| `driver` | 4.10 | 1.77 | 0.63 |
| `sema` | 4.08 | 1.96 | 1.61 |
| `std`, on which nearly all depend | 4.09 | 4.00 | 3.78 |

The last column has a build of `driver` before the edits, whose record of each dependency has its bodies, 20 MB in all.

- **What a check writes** is a file for each package that it checked, 80 bytes on average: 55 files with nothing kept, 3 after an edit of `lsp`, 52 after one of `std`.
- **A prototype whose checks left the bodies of what is asked for too** took as long as the last column, and wrote 30 MB with nothing kept and 3.3 MB after an edit of `lsp`.
- **With the packages in the order they are reached in**, depth first, a check after a build took 1.51 s after an edit of `lsp` and 1.54 after one of `driver`, as no body was taken where two packages stood in another order than in the build.
- **All is told as with nothing kept**: 1,100 random edits of a workspace of five packages, with effects, options, tests, warnings, errors and rings of waits, each followed by a random command, and 1,000 changes in an editor, each followed by references, a new name, a completion or an action. The first found
  that a new name was refused where a file of a package known to be right was open, and that a file of one that was opened after the check had no names. Both were so before, of dependencies.
