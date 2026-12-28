# Open issues

- **Of some wrong programs the two compilers tell other errors.** Each refuses all of these. Found by random changes of the cases, of which some 1 in 1,500 differ:
- **Of 57,600 random programs with defaults of parameters that need each other the two compilers tell other errors in 7.** Each has several circles. Of
  `struct S0 { f0: G0 }`, `struct G1[T = Array[u8, 2]] { a: Array[T, V0] }`, `struct G0[T = G1, U = (a: T, b: Array[u8, 2])] { a: Array[T, V0], b: U }` and `comptime V0 = size_of[G0]()` the compiler in Hype tells that `V0` needs its own value in `G1`, and the bootstrap in `G0`.
