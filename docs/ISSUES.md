# Open issues

- **Of some wrong programs the two compilers tell other errors, or word one differently.** Of 14,029 random changes of the cases that both take, they tell a different list of 107, and refuse the same ones. Of 103 of these both tell
  at least one same error, and differ in what is told beside it. Of four they tell no same error: three give an `unsafe extern fn`
  as a value, which the bootstrap has no type for, and one states `[i32]` as the type of what a generic function gives.

- **A value that is not copied is told to need `.move()` where its type is wrong too.** Of `struct Crate { n: i32 }` and a local `held` of it, `let it: i32 = held` is refused as "`Crate` is not copyable: `.move()` gives it away", and
  only `let it: i32 = held.move()` as "expected `i32`, found `Crate`".
