# The rest of C

A function that C calls back and a struct passed by value. Facts and sources are
[here](research/2026-12-24-c-musl-paths-case-bench.md#a-struct-passed-by-value). Not here, until a program needs it: a union, which by pointer is an
array of its size, and a library written in Hype that C loads.

```
unsafe extern "libc.so.6" fn qsort(
    base: *mut u8,
    count: usize,
    size: usize,
    order: extern fn(*u8, *u8) -> i32,
)

unsafe extern fn by_age(a: *u8, b: *u8) -> i32 {
    let a: *Person = a.cast()
    let b: *Person = b.cast()
    unsafe { (*a).age - (*b).age }
}
```

## Decided

- **Both are built.** Refused: a struct by value once a library needs it, by which raylib and its like take a wrapper in C. Cost: a rule for each
  of the four targets.

## A function that C calls

Mine, to be refused:

- **`extern fn` with a body is a function called as C's are**, and its type is `extern fn(A, B) -> R`, a pointer of 8 bytes. It takes and returns what
  an external function may. It captures nothing, has no type parameters and is not `async`. Refused: a closure in its place, which has two words where
  C has room for one; what a closure would hold goes through the pointer that C hands back, as such libraries have one for it.
- **It is `unsafe extern fn` where it trusts what it is given, as `by_age` does, and `extern fn` where any call is right.** Both are values of the one
  type, and to call such a value is `unsafe`, as C may have given it. The type has no `uses`: who calls answers for it.
- **One that may be missing is an `Option[extern fn(...)]`**, 8 bytes as [one of a pointer](DESIGN.md#unsafe-code), with 0 for `None`. Both stand
  wherever a raw pointer does: a parameter, a result, a field of `@layout(c)`, after a `...`. It is copied, and is `Send` and `Sync`, as it is code
  alone. Its name is a constant, as a function's is, and a `comptime` value holds none.
- **It is given no implementation of an effect, as [an external function](DESIGN.md#side-effects).** One that asks an effect through a reference it is
  handed says `uses`, as by [the rule of a `with`](proposal-handles.md), and who names it as a value has that effect in force, as if calling it. No
  effect is in force in it, so `Out.print` by name is an error there but under a `with`. Otherwise C is a way around `uses`.
- **A panic in it ends the program, as everywhere**, so nothing unwinds through C. C that jumps over it, by `longjmp` or an exception of C++, is
  undefined, as what it holds never ends.
- **It may run on a thread that C started**: nothing of Hype's is kept by thread. What it reaches by the pointer it is handed is under the author's
  `unsafe`. A full stack is not told of on such a thread.
- **It keeps every register its system's rule asks for**, on [Windows](https://learn.microsoft.com/en-us/cpp/build/x64-calling-convention) `rdi`,
  `rsi` and `xmm6` to `xmm15` too, extends what comes narrower than a register, and clears the upper halves of the float registers before it returns.
- **`thread_entry` and `fault_entry` of `std`, two entries the backend writes by hand, stay the backend's**, so the compiler in Rust learns none of
  this.
- **`ConnectEx`, a pointer that Windows gives, takes the place of a waiting thread for each connection there**, but for one to a path.

## A struct by value

- **A struct with `@layout(c)` is a parameter and a result of an external function and of one that C calls**, by the rules of System V, Windows,
  AAPCS64 and macOS. Not past a `...`, until a program needs it.
- **Where each part goes is worked out once, in `codegen`**, as a list of registers and places on the stack that both directions read.
- **It is held to a C compiler**: structs made at random, passed to C and back on each target, their bytes compared. `cc` compiles them, as for the
  test of a library today, and on Windows, which has none, `rustc` does, with `#[repr(C)]` and `extern "C"`.

## Batches

1. A function that C calls.
2. A struct by value.

It is built in the compiler in Hype alone. The one in Rust parses it, and leaves out each file that has it, as it does one that names a library.
