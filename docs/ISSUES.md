# Open issues

- **Of a few wrong programs with several circles the two compilers tell other errors.** Of 25,820 random changes of the cases that both take, they tell the same of all. Of 12,000 random programs of values, structs and names for types that need each other they differ in 47, each of which both refuse:
  where a value is in more than one circle, or in one with another that is, each tells of the values and the places that it comes by. Of `comptime V0 = size_of[S0]()`, `comptime V1 = V0`, `struct S0 { f0: Array[S1, V0] }`, `struct S1 { f0: Array[S0, V1] }` and `fn size_of[T]() -> usize { 1 }`
  the compiler in Hype tells that `V0` needs its own value where `S0` names it, and the bootstrap where `V1` does.
