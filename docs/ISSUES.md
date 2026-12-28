# Open issues

- **Of a few wrong programs with several circles the two compilers tell other errors.** Of 25,820 random changes of the cases that both take, they tell the same of all. Of 12,000 random programs of values, structs and names for types that need each other they differ in 47, each of which both refuse:
  where a value is in more than one circle, or in one with another that is, each tells of the values and the places that it comes by. Of `comptime V0 = size_of[S0]()`, `comptime V1 = V0`, `struct S0 { f0: Array[S1, V0] }`, `struct S1 { f0: Array[S0, V1] }` and `fn size_of[T]() -> usize { 1 }`
  the compiler in Hype tells that `V0` needs its own value where `S0` names it, and the bootstrap where `V1` does.

- index_mut is called last, small: after the place’s own parts, and after the right side of an assignment or the other arguments of a method. So items[a].x -= items[b].x, items[a].x = items[b].x and items[a].hit(items[b].x) compile where items is a Vec, a SlotMap or a type of a package, as they do of a slice, and the same of what a Box holds. What is written first still runs first: a += b reads a before b runs, so where b uses the variable that a is reached through, index is called before it and index_mut after. f(&mut v[0], v[1].x), where the program itself lends, stays an error. Refused: the right side first, as in Rust, a second order for one operator. Cost: a second search in that one case, and an index that is not there panics after the right side has run.

- **On macOS a struct that the bootstrap's program and a library of C pass one another arrives wrong.** `a_library_of_c_takes_structs_by_value` of the harness, for the bootstrap, prints `foo_calls_f5 is wrong` on `aarch64-macos` each time, on a Mac and in CI.
  The same test of the compiler in Hype passes there.

- **`compiler/c/tests/calls/windows.c` calls `abort` and does not include `<stdlib.h>`.** TinyCC on Windows with its own headers alone refuses it, `implicit declaration of function 'abort'`, so `interpret` is not built there. With the headers of `winapi-full`, as in CI, it is.
