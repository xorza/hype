# fmt

Decisions of the formatter, which this compiler alone has. The style itself is [`DESIGN.md`](../../../docs/DESIGN.md)'s,
under "Formatting".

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
- **`tests/hype/formatter.rs` of the `driver` in Rust holds it to `tests/fmt/`** and to every text of the repository, in
  `cargo gate-self`: one text whatever the layout, and what it says kept, in changed copies too.
