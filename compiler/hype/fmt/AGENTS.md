# fmt

Decisions of the one style and of the formatter in Hype that writes it.

## The style

Its measures are in [`DESIGN.md`](../../../docs/DESIGN.md#formatting).

- The formatter breaks the lines, whatever the author's breaks were. Refused: breaks left to the author, as gofmt's,
  where two layouts of one program pass; a last comma that keeps a list broken, as Zig's and Black's, a comma that means
  something.
- A block stays on one line only where it is a value: one expression, no statement, no comment, as
  [rustfmt](https://doc.rust-lang.org/nightly/style-guide/expressions.html) has it. The body of a function, of a loop
  and of an `if` that is a statement always breaks, and an empty one is `{ }`. `unsafe { … }` around one expression is a
  value wherever it stands. Refused: any block of one statement that fits, by which a body moves when it gains a second.
- An `if` is a value where something takes what it gives: an operand, an argument, what follows `=`, `=>` or `return`,
  and the last expression of a block where it has an `else`. All of its blocks break or none does.
- `match` arms, and the members of an `impl`, a `trait` or an `effect`, take a line each. The fields of a struct and the
  variants of an enum are a list.
- An array of numbers or characters alone fills its lines, as rustfmt's [short
  items](https://github.com/rust-lang/rustfmt/blob/master/Configurations.md#short_array_element_width_threshold) do.
  Refused: an item a line, which makes a table of 128 numbers three screens long.
- The `uses` of a function stands on a line of its own, two levels in, apart from the body: what a function touches is
  read in one place, and a signature does not move when it gains an effect. That of a function type stays on its line.
  Refused: a line of its own only for two effects or more, a second place to look; one level in, where it lines up with
  the body; the `{` on the next line, as rustfmt lays out
  [`where`](https://doc.rust-lang.org/nightly/style-guide/items.html), a line more for each function.
- A line of documentation has no blanks at its end, where two of them would end a line in Markdown: `\` [does that
  too](https://spec.commonmark.org/0.31.2/#hard-line-breaks), and is seen. Refused: blanks that no reader sees and that say something.
- An attribute stands on a line above an item, and before a field, a variant or a parameter on its line.
- Neighbouring `@derive` lines become one, its traits in order, as rustfmt [merges
  them](https://doc.rust-lang.org/nightly/nightly-rustc/rustfmt_nightly/config/struct.MergeDerives.html) and leaves the
  order, which in Rust may say what a derive does. One with a comment in it or after it joins no other. Refused: a
  derive a line, a second way to write one thing.
- Neighbouring `use` lines are sorted, and those of one module become one, its names in order: braces hold two names or
  more, and those too long for a line fill several. A blank line or a comment starts a new run, and a `use` with a
  comment in it or after it joins no other. Refused: one sorted block for a file, which takes the author's groups;
  keeping how the names were grouped, two ways to write one thing; a name a line, 26 of them for some modules.
- A field whose value is a name as its own is written short, `w:`, for `w: w`, and `mut w:`, for `w: mut w`, unless a
  comment stands between the two.
- One blank line between items, statements, fields or arms stays, more become one, and those at a block's ends go, as
  [Prettier](https://prettier.io/docs/rationale) has it: where a thought ends is in no token.
- The outermost list that does not fit breaks first, then the next inside it. A value starts a line of its own after
  `=`, `=>`, `:` or `else` only where not even its start fits. Refused: a search for the best breaks, whose result no
  one can tell by hand.
- A last argument that ends in a block keeps the call on its line: `each(|p| {`.
- A chain of two calls or more breaks before every `.` after its first name, or after `Type.function(…)` and `Type<A>.function(…)`, and a chain of
  operators after every operator of its level. In the head of an `if` or a loop its lines stand two levels in, apart
  from the body.
- A comment is never rewrapped, and one inside a list breaks it. One before a `.` breaks the chain from there on. What does not fit after every break, as a long text,
  stays past the 100 columns.

## The formatter

- **A package over `Ast`, `Tokens` and the text, which gives text back.** Refused: a part of `syntax`,
  which every later stage takes and none would use.
- **Comments are found in the text between two tokens**, as
  [`zig fmt`](https://github.com/ziglang/zig/blob/master/lib/std/zig/Ast/Render.zig) does. Refused: comments
  as tokens, which each function of the parser would step over.
- **Every token is taken in the order of the text**, a list's last comma apart, so a kind of node with a rule
  that forgets one fails at once, and a comment is written where it stands.
- **It writes a flat list of text, line ends and groups, and one pass prints it.** A group is measured where it
  opens, up to a full line, so the cost is linear. Refused: measuring the tree again at each level, whose cost
  grows with its depth.
- **Each result is parsed again, and has the same tree and the same comments**, as
  [Black](https://black.readthedocs.io/en/stable/the_black_code_style/current_style.html) checks its own. A
  difference is a bug here and panics, before a file is written. Refused: comparing tokens, where a line end
  that became a statement's would pass.
- **`formatter.rs` of the [harness](../../../tests/harness/AGENTS.md) holds it to `tests/cases/fmt/`** and to every text of the repository, in
  `cargo gate-self`: one text whatever the layout, and what it says kept, by `cargo gate-changed` in changed copies too. It asks `hype lsp` for each text, as a file that lies on no disk, so the thousands of them are written nowhere.
  Refused: `hype fmt` over a workspace of them, which writes each twice; `hype fmt --stdin`, a run for each. Cost: what `fmt` itself reads and writes is held by the few packages of its own tests alone.
