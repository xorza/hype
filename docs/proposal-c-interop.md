# The rest of C

A function that C calls back, a struct passed by value, a library's data, and programs for Linux with musl. Facts and sources are
[here](research/2026-12-24-c-musl-paths-case-bench.md#a-struct-passed-by-value).

```
unsafe extern "libc.so.6" fn qsort(
    base: *mut u8,
    count: usize,
    size: usize,
    order: extern fn(*u8, *u8) -> i32,
)

extern fn by_age(a: *u8, b: *u8) -> i32 {
    let a: *Person = a.cast()
    let b: *Person = b.cast()
    unsafe { (*a).age - (*b).age }
}

unsafe extern "libc.so.6" let stdout: *mut u8
```

## Decided

- **All four are built.** Refused: a struct by value once a library needs it, by which raylib and its like take a wrapper in C. Cost: a rule for each
  of the four targets.

## A function that C calls

Mine, to be refused:

- **`extern fn` with a body is a function called as C's are**, and its type is `extern fn(A, B) -> R`, a pointer of 8 bytes. It takes and returns what
  an external function may. It captures nothing and has no type parameters. Refused: a closure in its place, which has two words where C has room for
  one; what a closure would hold goes through the pointer that C hands back, as such libraries have one for it.
- **It is not `unsafe` to write, and to call a value of its type is**, as C may have given it.
- **One that may be missing is an `Option[extern fn(...)]`**, 8 bytes as [one of a pointer](DESIGN.md#unsafe-code).
- **It is given no implementation of an effect, as [an external function](DESIGN.md#side-effects).** One that asks an effect through a reference it is
  handed says `uses`, as by [the rule of a `with`](proposal-handles.md), and who names it as a value has that effect in force, as if calling it.
  Otherwise C is a way around `uses`.
- **A panic in it ends the program, as everywhere**, so nothing unwinds through C.
- **It may run on a thread that C started**: nothing of Hype's is kept by thread. What it reaches by the pointer it is handed is under the author's
  `unsafe`. A full stack is not told of on such a thread.
- **`thread_entry` and `fault_entry` of `std`, two entries the backend writes by hand, become such functions**, and `ConnectEx`, a pointer that
  Windows gives, takes the place of a thread for each connection there.

## A struct by value

- **A struct with `@layout(c)` is a parameter and a result of an external function and of one that C calls**, by the rules of System V, Windows,
  AAPCS64 and macOS. Not past a `...`, until a program needs it.
- **Where each part goes is worked out once, in `codegen`**, as a list of registers and places on the stack that both directions read.
- **It is held to a C compiler**: structs made at random, passed to C and back on each target, their bytes compared. The gate has them compiled as
  files, as it needs no C compiler today.

## A library's data

- **`unsafe extern "lib" let name: T` names a variable of a library**, read in `unsafe` code. `unsafe extern "lib" mut` is one that may be written
  too. Refused: a function that gives its address, by which the loader is asked at run time.
- `stdout` of glibc is one such, `__stdoutp` of macOS too, and Windows' C library has a function in its place.

## musl

- **`--target x86_64-linux-musl` and `aarch64-linux-musl` name another loader, and nothing else differs.** A program that loads no library is the same
  file and runs on every Linux already. `target.os` is `Linux`.
- **`libc.so.6` stays the name to write**, as musl answers to it. A function that only glibc has is found missing by the loader, as for any library.
- The compiler's own tests run each case with a C library by musl's loader too.

## Batches

1. musl.
2. A library's data.
3. A function that C calls. With it Ctrl-C [on Windows](proposal-stop-requests-and-keep-alive.md).
4. A struct by value.

It is built in the compiler in Hype alone, but for what `std` comes to use, which the one in Rust builds too.
