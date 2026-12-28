# What a change costs the language server

2026-12-28, on a high-end x86-64 laptop, for the [proposal](../proposals/language-server-reads.md). Nothing here is a decision. The server is started as an editor does it, all is checked once, and then each change adds a function to the end of a file and asks for a hover or a completion there. Medians, from the change to the answer.

| ms | A package of 3 lines that uses `std` | This repository, 52 packages, 346,000 lines |
|---|---:|---:|
| Changes to a hover, a second apart | 22 | 238 |
| The same, to a completion | 22 | 234 |
| Without the imports that nothing reads, and without the rules of what is right | 19 | 160 |

The last line is of a prototype, which passes the tests of `sema` alone. It leaves out every overlap whose later impl is in a package that is right, which the proposal does not.

- **Of the server's time in the repository** 60% is `read_program`: `read_declarations` 24, and 26 `find_unread`, which looks for the imports that nothing reads. The files, read from the disk and compared, are 7%.
- **In the two tests of the gate that use the server most**, over the cases, `read_program` is 46% and the imports 0.1, as only the case's own files are asked for. Impls held to their traits are 6% of the server there.
- **`hype check` of a package of 3 lines that uses `std`** takes 63 ms on one core, and 61 without the rules of what is right.
- **A second change that comes at once waits for the program of the first**, as nothing stops a program that is being read: 440 ms to a completion in the repository where the changes follow each other with no pause.
