# syntax

Decisions of the lexer and the parser. What a program may write is `DESIGN.md`'s.

- **Types and expressions share one grammar**, as in
  [Zig](https://ziglang.org/documentation/master/#Grammar): `Vec<i32>`, `&Point` and `[u8]` parse one
  way, and the checker decides which is a type. Refused: a grammar of types, where the parser must know
  what `size_of<..>()` and a `comptime` binding hold before names are resolved.
- **Types in `[ ]` are read as a list where `< >` would be one, and reported once**, so an old or a mistaken `Vec[u8]` in a declaration has no other error.
- **Whether a `<` opens a list is looked up ahead of it**, up to the first token that no list holds. One that began inside another is not looked through again, so the parse stays linear in the file.
- **The lexer ends statements, by one `Newline` token**, as
  [Go](https://go.dev/ref/spec#Semicolons) inserts semicolons. Refused: a flag on each token that the
  parser reads where it sees fit, which spreads one rule over every statement form.
- **A `>` is a token of its own**, and the parser reads `>=`, `>>` and `>>=` from those with nothing between them, as [C#](https://github.com/dotnet/csharpstandard/blob/draft-v8/standard/lexical-structure.md#646-operators-and-punctuators) does, so
  `Vec<Vec<u8>>` closes two lists. Refused: a token split where a list closes in it, as [rustc](https://github.com/rust-lang/rust/blob/master/compiler/rustc_parse/src/parser/mod.rs) has it, by which the stored tokens are not those that were parsed.
- **A wrong token is reported and still emitted**, so `5u8` stays one literal the parser reads on from.
  Refused: error tokens, which lose the place inside the token and the reason.
- **A substitution's format is one token**, from the `:` outside every bracket to the `}`. Refused:
  ordinary tokens, where `.2` and `>4` mean nothing as an expression.
- **`self`, `Self` and `type` are names**, `type` a word only before a name in a trait or its impl, as
  `DESIGN.md` reads a field's type as `f.type`.
- **A node keeps its first and its last token**, eight bytes for a span in constant time. Refused: a main
  token to walk from, as Zig's, which has no answer for a node recovered with a child missing.
- **A chain of operators, calls, fields or `else if` nests nothing, and makes the tree higher by a level a link.** What nests has one bound, 256,
  and how high a tree is another, 16,384, so every later stage may call itself for each level. The driver does all its work on a stack of 1 GiB for that, and parses on others as large, of
  which the system gives what is reached: a link takes up to 25 KiB in a build that is not optimized. clang [has its work on a thread](https://clang.llvm.org/doxygen/Stack_8h_source.html)
  of a stack that it states too, and rustc [grows its own](https://doc.rust-lang.org/nightly/nightly-rustc/rustc_data_structures/stack/fn.ensure_sufficient_stack.html).
  Refused: a loop along the links in each of some 80 walks of the two compilers, where the one that is forgotten crashes; no bound at all, by which a long enough
  file does. Cost: where a process may not have 1 GiB of addresses, it works on the stack it has, and a chain of some thousand links can be more than that holds.
- **Recovery ends a list in parentheses or brackets at the line's end**, so a missing bracket does not
  take the lines below.
- **What is no item but is parsed, as `let` at the top of a file, is the checker's to refuse**, with the
  reason of `DESIGN.md`, where the parser could only say that an item was expected.
