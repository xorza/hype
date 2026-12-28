# Open issues

- **Of some wrong programs the two compilers tell other errors.** Each refuses all of these. Found by random changes of the cases, of which some 1 in 1,500 differ:
  - `let 2 = b.move() * 2`, where the operator is one of a type and the value of a wrong one: the compiler in Hype tells that the `2` of the pattern needs a type, and the bootstrap nothing of it.
  - `pair(Row.EMPTY * 2.0, Row.EMPTY * 1.0_f64)` of a generic `Row`: the bootstrap also tells that nothing states `T` at the second `Row`.
  - `first(&Kept(it: None))` with no type stated, beside an impl that lacks an associated type: so the bootstrap, and the compiler in Hype nothing.
  - `comptime Row = Array[u8, S.NONE]`, where `S` has no `NONE`, and then `impl Show for Row`: the compiler in Hype also tells that a header names no comptime value. Neither does of a bound that names `Row`.
  - `fn next(Str: &mut Self) -> &Str from inner(self)` in an effect: the bootstrap also tells that an operation takes `self`.
  - A `Box[fn(i32)]` made with a value of the type `Never` for its allocator: the bootstrap tells of two types that differ.
  - An `effect` whose operation has a `self` of a type that is not declared, and then a `with` of an impl whose bound is not met: the bootstrap also tells of the bound.
  - `fn passes[T](i32: &T) -> i32 { plain(comptime for f in T.fields { f.name: 1 }) }`: the bootstrap also tells of the block, in each instance.
  - `async` functions that wait for themselves, beside a function whose result is `Never` in place of `Heap`: the compiler in Hype tells of each, and the bootstrap of none.
  - `fn r(a: Missing) { let x = give(r)` and then `*x = 3 }`, of `fn give[B](f: &fn(i32) -> B) -> B`: the compiler in Hype also tells that the operator does not take `()`.
  - `impl Array[u8, LEN] { }`, where `LEN` is no `usize`: the compiler in Hype tells that and that the block is of no type of its module, and the bootstrap that a header names no comptime value.
  - A type longer than 1,000 letters: `check --dump hir` of the bootstrap has it whole, and that of the compiler in Hype `(a: …, b: …)`.
- **Beside a language item of the wrong shape the bootstrap computes values**, and the compiler in Hype none: of `struct A[T = Array[u8, LEN]] { value: T }` with `impl A { }` it also tells that `LEN` is no `usize`.
- **Of 57,600 random programs with defaults of parameters that need each other the two compilers tell other errors in 7.** Each has several circles. Of
  `struct S0 { f0: G0 }`, `struct G1[T = Array[u8, 2]] { a: Array[T, V0] }`, `struct G0[T = G1, U = (a: T, b: Array[u8, 2])] { a: Array[T, V0], b: U }` and `comptime V0 = size_of[G0]()` the compiler in Hype tells that `V0` needs its own value in `G1`, and the bootstrap in `G0`.
