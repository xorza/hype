# Open issues

- The committed parser of `editors/tree-sitter-hype` is not what its `grammar.js` gives: it does not take a `comptime` binding whose value is a
  `fn(heap: Heap) -> T { }`, nor `extern "ws2_32.dll" fn`.
- `editors/tree-sitter-hype` takes a `return` before a value named `test`, as `return test.lhs` in
  `compiler/hype/ir/src/writer.hype`, for an error.
- An impl for a bare type parameter whose associated type stands in the signature of one of the trait's functions is refused: with
  `trait Paired { type Out; fn paired(self: &mut Self) -> Self.Out }`, `impl[I: Iterator] Paired for I { type Out = i32; fn paired(self: &mut Self) -> i32 { 1 } }`
  says that `paired` is not of the shape its trait declares.
- A call whose generic argument the place states, but whose own argument is of a wrong type, is told of twice: with `struct Of[T, comptime N: usize]`,
  `let x: Of[u8, 2] = Of.new(true)` says that nothing states `N` as well as that a `bool` is no `u8`.
