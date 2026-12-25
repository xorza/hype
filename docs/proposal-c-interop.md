# The rest of C

A function that C calls back, a struct passed by value, a library's data, and programs for Linux with musl. Facts and sources are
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

unsafe extern "libc.so.6" let stdout: *mut u8
```

## Decided

- **All four are built.** Refused: a struct by value once a library needs it, by which raylib and its like take a wrapper in C. Cost: a rule for each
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

## A library's data

- **`unsafe extern "lib" let name: T` names a variable of a library**, read in `unsafe` code. `unsafe extern "lib" mut` is one that may be written
  too. Refused: a function that gives its address, by which the loader is asked at run time.
- **It is the place a raw pointer points to**, a `*T` by `let` and a `*mut T` by `mut`, so each read asks memory again, as the library may have
  changed it. `T` is what a field of `@layout(c)` may be. As through a pointer, no effect is stated.
- **One that a library has for each thread cannot be named**: the loader gives a wrong address and says nothing. `errno` is reached by C's function,
  `__errno_location` on Linux, `__error` on macOS, `_errno` on Windows.
- The program reads its address from the loader's table, so nothing is copied into the executable. One name from two libraries is an error, as for
  functions.
- `stdout` of glibc is one such, `__stdoutp` of macOS too, and Windows' C library has a function in its place.

## musl

- **`--target x86_64-linux-musl` and `aarch64-linux-musl` name another loader, and nothing else differs.** A program that loads no library is the same
  file and runs on every Linux already. `target.os` is `Linux`.
- **With no `--target`, a program is for musl where musl's loader is on this machine and glibc's is not**, so `hype run` and `hype test` work on
  Alpine. No `--target` means this machine already, and [Zig](https://github.com/ziglang/zig/blob/0.14.1/lib/std/zig/system.zig) looks too. Refused:
  glibc always, by which a program that calls C never starts there; a `--target` for `run` and `test`, typed each time. Cost: one command names
  another loader on another machine, for a program that calls C.
- **`libc.so.6` stays the name to write**, as musl answers to it. A function that only glibc has is found missing by the loader, as for any library.
- Those tests on Linux that load a library run by musl's loader too, which CI installs as it does gdb.

## Batches

1. musl.
2. A library's data.
3. A function that C calls.
4. A struct by value.

It is built in the compiler in Hype alone. The one in Rust parses it, and leaves out each file that has it, as it does one that names a library.
