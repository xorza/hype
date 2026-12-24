# Open issues

- **A test of `cargo gate-self` that runs an executable another test has just written may fail by "Text file busy"**, the `unwrap` of
  `ended` in `tests/hype/run.rs`: a process that a third test starts holds the file open for writing until it runs its own program.
- **The grammar of the `.hir` dump does not take a closure whose parameter is a pattern**, `main.of_patterns.{closure#0}((kept:, count: _): …)`
  in `tests/check/closures.hir`: `editors/check_grammars.py` fails on it, by an `ERROR` node in the tree-sitter one and 45 characters
  without the scope they are to have in the TextMate one.
