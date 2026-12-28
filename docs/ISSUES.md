# Open issues

- **Of some wrong programs the two compilers tell other errors.** Each refuses all of these. The first of a pair is what the compiler in Hype tells besides, or in place of, what the bootstrap does. Found by random changes of the cases, of which some 1 in 500 differ:
  - `text += absent` as the last expression of a function that gives `bool`: also that `()` is found. The bootstrap tells of `absent` alone.
  - `area(&Shape.Circle(3))`, where `Shape` is under `@when(test)`: that `Shape` may not be there, also in the body. The bootstrap says so of signatures alone.
  - `ret(a, two)` of `fn ret[T](f: fn() -> T, a: T)`, where `a` is not declared and `two` is generic: nothing of `two`. The bootstrap tells that nothing states its `T`.
  - `if absent != -3 { 128_i8 }`: nothing of `128_i8`. The bootstrap tells that it does not fit.
  - `let none = None` and then `Held(value: none)`: that nothing states `T` at `None`, and the bootstrap at `Held`.
  - `impl File { extern fn close_fd(fd: i32) }`, where `File` is not declared: also that a block holds no `extern` function.
  - `let row = Row.EMPTY` of a generic `Row`, and then `let bytes: Row[u8] = row`: that `Row[_]` is not copyable, and the bootstrap `Row[u8]`. Where the type stated is not declared, the bootstrap says nothing of the copy.
  - `impl Keep for D { type Item: Missing }`: also that the trait alone bounds `Item`.
  - `comptime Pair = (x)`, where `x` is not declared, and then `Pair.first()`: that `{error}` has no method, and the bootstrap that a value is expected.
  - `Array[u8, Held.NONE]` of a generic `Held`: that its argument is missing, and the bootstrap that it has no `NONE`.
  - `impl Crate { @Self() struct Inner { } }`: nothing of the marker. The bootstrap tells that a module has no `Self`.
  - `Hold[Array[Open, 3]]`, where `Open` is must-close: that of the array and, at `Open`, that no array holds it. The bootstrap tells the second alone, and at the array.
  - `Hold[[Array[Missing, 2]]]`: also that `[Array[{error}, 2]]` has no size.
  - `(t[u8])` of a deprecated generic function `t`, which is no value written so: also the warning that `t` is deprecated.
- **An error of the bootstrap names an associated type that is not there.** Of `impl Keep for D { type Item: Missing }` it says that `Item` states its type as `type Size = ...`.
- **Beside a language item of the wrong shape the bootstrap computes values**, and the compiler in Hype none: of `struct A[T = Array[u8, LEN]] { value: T }` with `impl A { }` it also tells that `LEN` is no `usize`.
- **Of 57,600 random programs with defaults of parameters that need each other the two compilers tell other errors in 7.** Each has several circles. Of
  `struct S0 { f0: G0 }`, `struct G1[T = Array[u8, 2]] { a: Array[T, V0] }`, `struct G0[T = G1, U = (a: T, b: Array[u8, 2])] { a: Array[T, V0], b: U }` and `comptime V0 = size_of[G0]()` the compiler in Hype tells that `V0` needs its own value in `G1`, and the bootstrap in `G0`.
- **The two compilers type one accepted closure otherwise.** Of `comptime KEPT: i64 = read(|x| x + comptime if T.is_copy { 1 } else { 2 })` in a generic function `check --dump hir` of the bootstrap has a block around the `2`, and that of the compiler in Hype has none.

- index_mut is called last, small: after the place’s own parts, and after the right side of an assignment or the other arguments of a method. So items[a].x -= items[b].x, items[a].x = items[b].x and items[a].hit(items[b].x) compile where items is a Vec, a SlotMap or a type of a package, as they do of a slice, and the same of what a Box holds. What is written first still runs first: a += b reads a before b runs, so where b uses the variable that a is reached through, index is called before it and index_mut after. f(&mut v[0], v[1].x), where the program itself lends, stays an error. Refused: the right side first, as in Rust, a second order for one operator. Cost: a second search in that one case, and an index that is not there panics after the right side has run.

- **On macOS a struct that the bootstrap's program and a library of C pass one another arrives wrong.** `a_library_of_c_takes_structs_by_value` of the harness, for the bootstrap, prints `foo_calls_f5 is wrong` on `aarch64-macos` each time, on a Mac and in CI.
  The same test of the compiler in Hype passes there.

- **`compiler/c/tests/calls/windows.c` calls `abort` and does not include `<stdlib.h>`.** TinyCC on Windows with its own headers alone refuses it, `implicit declaration of function 'abort'`, so `interpret` is not built there. With the headers of `winapi-full`, as in CI, it is.
