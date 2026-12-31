# fmt

Decisions of the one style and of the formatter in Hype that writes it.

## The style

Its measures are in [`DESIGN.md`](../../../docs/DESIGN.md#formatting).

- The formatter breaks the lines, whatever the author's breaks were.
  - Refused: breaks left to the author, as gofmt's, where two layouts of one program pass.
- A block stays on one line only where it is a value: one expression, no statement, no comment, as [rustfmt](https://doc.rust-lang.org/nightly/style-guide/expressions.html) has it. The body of a function, of a loop and of an `if` that is a statement always breaks, and an empty one is `{ }`. `unsafe { … }` around one expression is a value wherever it stands.
- An `if` is a value where something takes what it gives: an operand, an argument, what follows `=`, `=>` or `return`, and the last expression of a block where it has an `else`. All of its blocks break or none does.
- `match` arms, and the members of an `impl`, a `trait` or an `effect`, take a line each. The fields of a struct and the variants of an enum are a list.
- An array of numbers or characters alone fills its lines, as rustfmt's [short items](https://github.com/rust-lang/rustfmt/blob/master/Configurations.md#short_array_element_width_threshold) do.
- The head of a function that does not fit its line breaks at its parameters, and with none at its effects, so its result stays whole.
- The head of a test that does not fit its line breaks before its `fn`, which starts at the column of `test`, so a name stays whole. Only a signature too long for that line has a parameter a line.
  - Refused: a break before each `fn`, a line more for nine tests of ten.
- A line of documentation has no blanks at its end, where two of them would end a line in Markdown: `\` [does that too](https://spec.commonmark.org/0.31.2/#hard-line-breaks), and is seen.
- **The outermost value of the two manifests has a line for each field, however short**, as they grow by a field at a time, and a change is then a line. The rest of them is laid out as code is. Any other `.hon` file is left alone, as a program writes those in a layout of its choice.
- An attribute stands on a line above an item, and before a field, a variant or a parameter on its line.
- Neighbouring `@derive` lines become one, its traits in order, as rustfmt [merges them](https://doc.rust-lang.org/nightly/nightly-rustc/rustfmt_nightly/config/struct.MergeDerives.html) and leaves the order, which in Rust may say what a derive does. One with a comment in it or after it joins no other.
- Neighbouring `use` lines are sorted, and those of one module become one, its names in order: braces hold two names or more, and those too long for a line fill several. A blank line or a comment starts a new run, and a `use` with a comment in it or after it joins no other.
- A field whose value is a name as its own is written short, `w:`, for `w: w`, and `mut w:`, for `w: mut w`, unless a comment stands between the two.
- One blank line between items, statements, fields or arms stays, more become one, and those at a block's ends go, as [Prettier](https://prettier.io/docs/rationale) has it: where a thought ends is in no token.
- The outermost list that does not fit breaks first, then the next inside it. A value starts a line of its own after `=`, `:` or `else` only where not even its start fits. That of an `if`, a `match` or a loop is all before its `{`, which moves only to where it is whole.
- **The value of an arm is on the next line where it is whole there and not after its `=>`**, as rustfmt [has it](https://doc.rust-lang.org/nightly/style-guide/expressions.html) in a block of its own, for which an arm has no braces here.
- A last argument that ends in a block keeps the call on its line: `each(|p| {`.
- A chain of two calls or more breaks before every `.` after its first name, or after `Type.function(…)` and `Type<A>.function(…)`, and a chain of operators after every operator of its level. In the head of an `if` or a loop its lines stand two levels in, apart from the body.
- A comment is never rewrapped, and one inside a list breaks it. One before a `.` breaks the chain from there on. What does not fit after every break, as a long text, stays past the 100 columns.

## The formatter

- **A package over `Ast`, `Tokens` and the text, which gives text back.**
- **Comments are found in the text between two tokens**, as [`zig fmt`](https://github.com/ziglang/zig/blob/master/lib/std/zig/Ast/Render.zig) does.
- **Every token is taken in the order of the text**, a list's last comma apart, so a kind of node with a rule that forgets one fails at once, and a comment is written where it stands.
- **It writes a flat list of text, line ends and groups, and one pass prints it.** A group is measured where it opens, up to a full line, so the cost is linear.
- **Each result is parsed again, and has the same tree and the same comments**, as [Black](https://black.readthedocs.io/en/stable/the_black_code_style/current_style.html) checks its own. A difference is a bug here and panics, before a file is written.
- **`formatter.rs` of the [harness](../../../tests/harness/AGENTS.md) holds it to `tests/cases/fmt/`** and to every text of the repository, in `cargo gate-self`: one text whatever the layout, and what it says kept, by `cargo gate-changed` in changed copies too. It asks `hype lsp` for each text, as a file that lies on no disk, so the thousands of them are written nowhere.
  - Cost: what `fmt` itself reads and writes is held by the few packages of its own tests alone.
