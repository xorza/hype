# hype_syntax

Decisions of the lexer and the parser. What a program may write is `DESIGN.md`'s.

- **Types and expressions share one grammar**, as in
  [Zig](https://ziglang.org/documentation/master/#Grammar): `Vec[i32]`, `players[i]` and `[u8]` parse one
  way, and the checker decides which is a type. Refused: a grammar of types, where the parser must know
  what stands in `[...]` before names are resolved.
- **The lexer ends statements, by one `Newline` token**, as
  [Go](https://go.dev/ref/spec#Semicolons) inserts semicolons. Refused: a flag on each token that the
  parser reads where it sees fit, which spreads one rule over every statement form.
- **A wrong token is reported and still emitted**, so `5u8` stays one literal the parser reads on from.
  Refused: error tokens, which lose the place inside the token and the reason.
- **A substitution's format is one token**, from the `:` outside every bracket to the `}`. Refused:
  ordinary tokens, where `.2` and `>4` mean nothing as an expression.
- **`self`, `Self` and `type` are names**, `type` a word only before a name in a trait or its impl, as
  `DESIGN.md` reads a field's type as `f.type`.
- **A node keeps its first and its last token**, eight bytes for a span in constant time. Refused: a main
  token to walk from, as Zig's, which has no answer for a node recovered with a child missing.
- **A chain of operators, calls or fields counts as nesting**, though the parser does not recurse for it,
  so every later stage may recurse over a tree. Cost: a sum of 254 terms is too deep.
- **Recovery ends a list in parentheses or brackets at the line's end**, so a missing bracket does not
  take the lines below.
- **What is no item but is parsed, as `let` at the top of a file, is the checker's to refuse**, with the
  reason of `DESIGN.md`, where the parser could only say that an item was expected.
