# Open issues

- The committed parser of `editors/tree-sitter-hype` is not what its `grammar.js` gives: it does not take a `comptime` binding whose value is a
  `fn(heap: Heap) -> T { }`, nor `extern "ws2_32.dll" fn`.
- `editors/tree-sitter-hype` takes a `return` before a value named `test`, as `return test.lhs` in
  `compiler/hype/ir/src/writer.hype`, for an error.
