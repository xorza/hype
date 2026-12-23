# The language server, measured

2026-12-23, on a high-end x86-64 laptop, an idle machine, with the compiler in Hype itself open: 65,000 lines in its workspace.
Each is the median from the message to the answer, through the executable.

| What | Time |
|---|---|
| A change, to the errors of its file | 53 ms |
| Completion, or the parameters of a call, right after a change | 68 ms, 95 ms at most |
| Hover, a definition, once the program is read | under 1 ms |
| References, once all is checked | 2 ms |
| Colors of a file of 3,070 names | 2 to 4 ms |
| Hints of the same file, 201 | 1 ms |
| A rename, once all is checked | 1.4 s, a whole check |

- Of 92 ms from a change to the errors, 40 were parsing, before trees were taken over from the program before. Reading every file
  from the disk again is 6 ms.
- Of 96 names picked at random in the compiler and the library 74 were given a new one, and each of the 22 refusals was right.
  25 renames written one after another left a program that the reference finds no error in.
- 5,800 renames in the cases of `tests/run/`, to new names and to names that the file has: 2,481 were done, and each program
  then prints what it did, but for 11 that print their own names.
- 4,375 cut texts of the cases, asked for colors and hints, and 1,519, asked for references and renames: the server answered each.
- Zed asks for colors where `semantic_tokens` is `combined` or `full`, and for hints where `inlay_hints.enabled` is true. Both
  are [off](https://github.com/zed-industries/zed/blob/main/assets/settings/default.json) at first. It asks for whole files,
  with changes alone where a server gives them. An extension's
  [`semantic_token_rules.json`](https://zed.dev/docs/extensions/languages) says what a type of token is drawn as.
- Zed's own rules draw a `variable` with the modifier `constant` as a constant, and not one with the protocol's `readonly`.
