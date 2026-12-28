# What a change costs the language server

2026-12-28, on a high-end x86-64 laptop. For what [the server's guide](../../compiler/hype/lsp/AGENTS.md) decides of it. The server is started as an editor does it, all is checked once, and then each change adds a function to the end of a file and asks for a hover or a completion there. Medians, from the change to the answer.

| ms | A package of 3 lines that uses `std` | This repository, 52 packages, 346,000 lines |
|---|---:|---:|
| To a hover, before | 23 | 257 |
| To a hover, after | 22 | 176 |
| To a completion, before | 23 | 278 to 297 |
| To a completion, after | 22 | 174 to 183 |

Between the two the imports that nothing reads came to be looked for with the bodies of their file, and no longer before the first answer. What `hype check` prints is the same.

- **Of the server's time in the repository**, before, 60% was `read_program`: `read_declarations` 24, and 26 `find_unread`, which looks for those imports. The files, read from the disk and compared, are 7%.
- **In the two tests of the gate that use the server most**, over the cases, `read_program` is 46% and the imports 0.1, as only the case's own files are asked for.
- **A second change that comes at once waits for the program of the first**, as nothing stops a program that is being read: 440 ms to a completion in the repository, before, where the changes follow each other with no pause.

## What is right already

The declarations of `core`, and of the dependencies known to be right, are held to the rules of the language at each reading.

- **A prototype that left out all of `trait_impls` and `impl_types` for them was 3% faster in a small check, and wrong**: the executables it built lacked the calls of destructors, as `destroy_impl` writes which types have one. `is_fn_of_trait` writes the signature that a function of an impl has by its trait, and is most of the 3%.
- **One that left out what writes nothing** built the same executables, and took 783.7 million instructions in place of 787.8 for a check of a package of 3 lines that uses `std`, 0.5%.
