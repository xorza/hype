# Open issues

- `hyperion_source`, `Diagnostic::render`: the carets under a span sit left of it on a line with
  East Asian wide characters before the span, and right of it after combining marks, as every
  character but a tab is counted as one terminal cell.
