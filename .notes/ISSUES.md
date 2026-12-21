# Open issues

- `hyperion_source`, `Diagnostic::render`: the carets under a span sit left of it on a line with
  East Asian wide characters before the span, and right of it after combining marks, as every
  character but a tab is counted as one terminal cell.
- `hyperion_syntax`, the parser: an item keyword inside a block, as `struct S { }` in a function's
  body, gives two errors for the one mistake: "expected an expression, found `struct`" and
  "expected the end of the line, found `{`".
