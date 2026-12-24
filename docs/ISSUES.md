# Open issues

- The committed parsers of `editors/tree-sitter-hype`, `-hir` and `-mir` are not what their `grammar.js` give: the first does not take a `comptime`
  binding whose value is a `fn(heap: Heap) -> T { }`, `extern "ws2_32.dll" fn`, nor a value named `test`, and the others no `async` and no `await`,
  which Zed's queries for them do not color either.
- An impl for a bare type parameter whose associated type stands in the signature of one of the trait's functions is refused: with
  `trait Paired { type Out; fn paired(self: &mut Self) -> Self.Out }`, `impl[I: Iterator] Paired for I { type Out = i32; fn paired(self: &mut Self) -> i32 { 1 } }`
  says that `paired` is not of the shape its trait declares.
- A call whose generic argument the place states, but whose own argument is of a wrong type, is told of twice: with `struct Of[T, comptime N: usize]`,
  `let x: Of[u8, 2] = Of.new(true)` says that nothing states `N` as well as that a `bool` is no `u8`.
- A bound that names no trait is told of three times: `fn f[T: Missing](t: T.Item) { t.go() }` says that `Missing` is not declared, that `T` has no associated
  type `Item`, and that `T` has no method `go`.
