# Open issues

- **Of a few wrong programs the two compilers tell other errors.** Of 25,820 random changes of the cases that both take, they tell the same of all. These were found in changes of newer cases, and of each both refuse the program:
  - Of a circle that a value is in, beside structs and names for types, each tells of the member at which it enters: of `comptime Alias = Array[u8, SMALL]`, `struct A { cells: Array[Alias, SMALL] }`, `comptime SMALL = size_of[A]()` and `fn size_of[T]() -> usize { 1 }`
    the compiler in Hype tells that `SMALL` needs its own value where the struct names it, and the bootstrap where `Alias` does. With `comptime SMALL = ALIASED`, `struct Aliased { cells: Array[Alias, ALIASED] }` and `comptime ALIASED = size_of[Aliased]()` for the latter two
    the compiler in Hype tells that of `ALIASED` too. Of a circle of names for types alone both tell of the first.
  - Of `comptime Fourth = First[u8, 2]`, where `comptime First = Array[u8, First]`, the compiler in Hype tells beside the circle that `First` takes no generic arguments, and the bootstrap does not where a struct before them has a field of the type `Fourth`.
  - Of a length that its own struct needs, computed by a call given a closure whose parameter's type is wrong, the compiler in Hype tells the cycle beside that, and the bootstrap does not: `struct Left { cells: Array[u8, OF_LEFT] }`,
    `comptime OF_LEFT = made(|x: missing| 1)` and `fn made(x: &fn(Left) -> i32) -> usize { 2 }`.
