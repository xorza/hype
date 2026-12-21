# Open issues

- `hype_source`, `Diagnostic::render`: the carets under a span sit left of it on a line with
  East Asian wide characters before the span, and right of it after combining marks, as every
  character but a tab is counted as one terminal cell.
- `hype_syntax`, the parser: an item keyword inside a block, as `struct S { }` in a function's
  body, gives two errors for the one mistake: "expected an expression, found `struct`" and
  "expected the end of the line, found `{`".
- `hype_syntax`, `design_md_examples_parse_clean`: fails since `DESIGN.md` writes an external
  function as `unsafe extern fn`, which the parser does not read: after `unsafe` it expects
  the `{` of a block and finds `extern`. The gate's test lane and CI are red by it.
