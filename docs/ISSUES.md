# Open issues

- **Of a few wrong programs the two compilers tell other errors.** Of 25,820 random changes of the cases that both take, they tell the same of all. These were found in changes of newer cases, and of each both refuse the program:
  - Of a length that its own struct needs, the compiler in Hype tells the cycle and the bootstrap does not, where the function that computes it also returns that struct and another length on the way is wrong too: `struct Left { cells: Array[u8, OF_RIGHT] }`,
    `struct Right { cells: Array[u8, OF_LEFT] }`, `comptime OF_RIGHT = size_of[Right]()`, `comptime OF_LEFT = size_of[Left](1)` and `fn size_of[T]() -> Left { 1 }`.
  - Of two names for types that need each other, as `comptime First = Array[u8, Second]` and `comptime Second = Array[u8, First]`, the compiler in Hype tells that the first needs itself, and the bootstrap that the
    one does which a field of a struct is written with first, as `b: Second`.
  - Of a length that a struct needs of itself, computed by a function that is wrong, the bootstrap tells the cycle beside what is wrong with the function, and the compiler in Hype does not, where another value names the length before the struct is read:
    `struct Wrong { cells: Array[u8, WRONG] }`, `comptime WRONG = wrong[Wrong](UNTYPED)`, `struct Untyped { cells: Array[u8, UNTYPED] }`, `comptime UNTYPED = untyped[Untyped]()`, `fn wrong[T](n: usize) -> usize { n }` and `fn untyped[T]() -> Missing { 1 }`.
  - Of `![1] = 1` the bootstrap tells that an `Array[{integer}, 1].Output` is expected, which is no type a user can write, and the compiler in Hype that each number needs a type. Both tell that it cannot be assigned to.
  - Of `2 + (|x| x)` the compiler in Hype tells that nothing states what the closure takes, and the bootstrap that the number needs a type and that a closure is no integer.
  - Of `n[0][1]()`, where `n` is a function, the compiler in Hype tells that it takes no generic arguments, and the bootstrap that a function is given by its name alone.
  - Of a field of the type `[Array[u8, WIDE]]`, where `WIDE` is no `usize`, the compiler in Hype tells beside it that the slice has no size of its own, and the bootstrap does not. Of `[Missing]` neither does.
