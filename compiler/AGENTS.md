# The compiler in Hype

The lexer, the parser and what prints their errors, so far: `hype run compiler -- <file>...` prints each
file's tree. What a program may write is `DESIGN.md`'s, and how it is parsed is
[`hype_syntax`](../crates/hype_syntax/AGENTS.md)'s.

- **The design is the Rust compiler's**: the same modules, the same flat columns, the same names, so a change
  is carried from one to the other by reading. Refused: a design of its own, where a different result has two
  possible causes.
- **It parts from that design at the optimizing backend**, which it alone has, as `DESIGN.md` makes the one in
  Rust the reference. An optimized program is held to the output the reference's gives.
- **What Rust writes with macros is written with reflection**: `node.hype`'s `Field` goes through
  `Self.variants` and `v.fields` to store a node, read it back and print it. Refused: a generated file, a
  second source of the node list.
- **It is held to the parser in Rust on every Hype file of the repository** and on changes of the cases of
  `tests/syntax/`, by `hype_driver`'s `the_parser_in_hype_gives_what_the_one_in_rust_does`. Refused: the
  expected files alone, which say nothing of a file with no case. A change of syntax is made in both.
- **What the language refuses is written another way here**, and what it lacks goes to the user: no rule is
  added for the compiler's own sake.
