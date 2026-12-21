# Open issues

- The tree-sitter grammars and the TextMate ones in `editors/` read none of the generics forms the
  compiler now writes: a type parameter's default, `struct Boxed[T, A = Heap]`, and its
  markers, `[@must_close T]`, with their fields in an `.ast` dump; a type's and a call's arguments in a `.hir` file,
  `Pair[A, B]` and `Call Pair.new[i32, bool]`; a value parameter as a value, `Literal N`; and in a
  `.mir` file a call's arguments, `call main.pair[T, T](…)`, and an instance's header,
  `main.both[i64]`. Nor the forms of arrays: in a `.hir` file `Array`, `Index` with its
  `index:`, `Slice` with its `start:` and `end:`, `Unsize`, and the types `Array[u8, 3]` and
  `[u8]`; in a `.mir` file an index, `(*_1)[_3]`, a range, `_1[_2.._3]`, an array value,
  `[1_u8, 2_u8]`, `Len(*_1)`, `Unsize(_7)` and `assert(_5, "index out of bounds") -> bb1`.
  Nor the forms of traits: a trait's bounds, `trait Ord: Eq + Show`, a parameter's joined by
  `+`, an associated type, `type Output` and `type Output = Vec2`, and a path to one,
  `Self.Output`; in a `.hir` file a function of an impl of a trait, `<Square as Eq>.eq`, a
  trait's, `Eq.ne`, and an associated type, `S.Unit`. Nor `...` after a function's last
  parameter, `variadic=...` in an `.ast` dump. `check_grammars.py` has not run over the
  corpus since.
- `hype_sema`'s `check` corpus test takes 1.2 s under `cargo gate-test`, past the 1 s a test
  may take.
- A number meets no trait of an operator: `largest(1, 2)` under `T: Ord` is refused, as `std`
  has no impl of `Eq`, `Ord` or `Add` for any number type.
- A trait, or a trait's function, named where a value is (`let x = Shape`, `let f = Shape.area`)
  is refused with no error: `hype check` reports nothing and exits 0.
- An undefined operation `hype interpret` finds in a dependency prints the file's path as the driver joined it, `undefined_double_free/../library/std/src/alloc.hype`, where a panic there prints `std/src/alloc.hype`.
