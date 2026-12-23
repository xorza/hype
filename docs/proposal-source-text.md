# What a source file holds

Facts are in [the research](research/2026-12-23-processor-core-source-text.md). Every rule here is decided.

- **A source file is UTF-8, and `hype fmt` ends it with one line end**, which is so today and goes into `DESIGN.md`. An empty
  file stays empty.
- **A byte order mark at the start is taken away by `hype fmt`.** Every other command names it: `this file starts with a byte
  order mark: run hype fmt to remove it`. Refused: skipping it, as Go, Rust and Zig do, by which two forms of a file are right.
- **A character that turns the direction of text is an error**, in a comment too: U+202A to U+202E and U+2066 to U+2069, those
  Rust denies. A text writes one by its escape, `\u{202E}`. Cost: a comment in Arabic or Hebrew does without them.
- **So is a control character but a tab and a line end**, a lone `\r` among them, and a byte order mark that is not at the start.
- **The error names the character**, as `U+202E is invisible and turns the text after it around`, and its line is printed with the
  escape in its place. So the error itself is not turned around.
- **It holds for a manifest too**, as one lexer reads both. `hype fmt` removes none of them but the mark, as the others may be
  part of what a text says.

## Plan

1. **The lexer of both compilers**: the errors, with a case in `tests/syntax/` for each kind, in a comment and in a text.
2. **`hype fmt`**: the mark, by file and by `--stdin`, with a test.
3. **`DESIGN.md`**, and this deleted.
