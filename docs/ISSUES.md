# Open issues

- **Of some wrong programs the two compilers tell other errors.** Of 25,820 random changes of the cases that both take, they tell a different list of 7, and refuse the same ones. Of each both tell at least one same error,
  and differ in what is told beside it:
  - Of a comptime value that its own type needs, as `RING` of `struct Ring { cells: Array[u8, RING] }` and `comptime RING = size_of[Ring]()`, the bootstrap tells the cycle and nothing else of the value, and the compiler in
    Hype what else is wrong with either and no cycle.
  - The bootstrap does not tell that a struct holds itself in an array whose length is a comptime value with an error of its own.
  - The compiler in Hype tells nothing of a function's name where an operator takes it, as in `nope(run + 1)`, where the place of the whole is wrong.
  - The bootstrap holds the result of a call through a `dyn` to what its value refers to, where the impl behind it gives a wrong type for the associated type that the function returns.
  - Of a program that is its own `core` and marks no `Copy`, the compiler in Hype tells that a type parameter is not copyable though its bound is wrong.
