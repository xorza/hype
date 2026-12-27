# Open issues

- **Of some wrong programs the two compilers tell other errors, or word one differently.** Of 14,029 random changes of the cases that both take, they tell a different list of 101, and refuse the same ones. Of each both tell
  at least one same error, and differ in what is told beside it.

- **The bootstrap refuses a program that names an `unsafe extern fn` as a value.** Of `unsafe extern fn write(fd: i32, count: usize) -> isize`, `let x = write` is refused as "an `unsafe fn` is no value of a `fn` type", and the compiler in
  Hype takes it as a value of an `extern fn` type.
