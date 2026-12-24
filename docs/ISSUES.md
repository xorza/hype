# Open issues

- **A test of `cargo gate-self` that runs an executable another test has just written may fail by "Text file busy"**, the `unwrap` of
  `ended` in `tests/hype/run.rs`: a process that a third test starts holds the file open for writing until it runs its own program.
- **The grammar of the `.hir` dump does not take a closure whose parameter is a pattern**, `main.of_patterns.{closure#0}((kept:, count: _): …)`
  in `tests/check/closures.hir`: `editors/check_grammars.py` fails on it, by an `ERROR` node in the tree-sitter one and 45 characters
  without the scope they are to have in the TextMate one.
- **A bound on an associated type that writes a reference is met by a type that takes one alone**: with
  `trait Has { type Out: Put[&i64] }`, an `impl` gives `type Out = Slot[&i64]`, which keeps what is put in it, and a function
  of `H: Has` puts a reference to its own local in an `H.Out` and returns it. Nothing is reported, and the caller reads what ended.
