# Open issues

- The tree-sitter grammars and the TextMate ones in `editors/` read none of the generics forms the
  compiler now writes: a type parameter's default, `struct Boxed[T, A = Heap]`, and its
  markers, `[@must_close T]`, with their fields in an `.ast` dump; a type's and a call's arguments in a `.hir` file,
  `Pair[A, B]` and `Call Pair.new[i32, bool]`; a value parameter as a value, `Literal N`; and in a
  `.mir` file a call's arguments, `call main.pair[T, T](…)`, and an instance's header,
  `main.both[i64]`. `check_grammars.py` has not run over the corpus since.
