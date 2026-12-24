# Linking a library on Linux, layouts, and what two compilers cost

2026-12-24, at `89f439b0`, on a high-end laptop CPU with x86-64 Linux.

## What a C library asks of the program that loads it

Small C programs with a `_start` of their own, as an executable of Hype has, built with `-nostartfiles` against glibc 2.44 and
musl.

| Start | glibc | musl |
| --- | --- | --- |
| Calls `main` itself | The constructors of a library ran | They did not run |
| Calls `__libc_start_main` | They ran | They ran |

- **glibc runs a library's constructors [before the program's entry](https://github.com/bminor/glibc/blob/master/sysdeps/x86_64/dl-machine.h)**,
  and musl [from `__libc_start_main`](https://git.musl-libc.org/cgit/musl/tree/src/env/__libc_start_main.c).
- **A program that ends by `exit_group` loses what C has printed to a pipe**: nothing of `printf` came out. By libc's `exit` all of
  it did.
- **A thread started by a bare `clone` breaks libc.** Four threads that allocate, free and set `errno`: 6 of 6 runs crashed, with
  either start. By `pthread_create` 6 of 6 ended well, with nothing wrong. A bare thread has the thread pointer of the one that started it, so the two
  share `errno` and the allocator's cache.
- **Go and Zig start their threads by `pthread_create` where libc is there**, and by `clone` elsewhere:
  [`gcc_linux_amd64.c`](https://go.dev/src/runtime/cgo/gcc_linux_amd64.c), and
  [`Thread.zig`](https://github.com/ziglang/zig/blob/master/lib/std/Thread.zig)'s `use_pthreads`.
- **A name with no version is glibc's oldest one**, or the one that is not hidden where there is no oldest:
  [`check_match`](https://github.com/bminor/glibc/blob/master/elf/dl-lookup.c).
- **An executable names its loader by a path**, glibc's `/lib64/ld-linux-x86-64.so.2` or musl's `/lib/ld-musl-x86_64.so.1`, so one
  file runs on one of the two.

## Layouts

A prototype in the compiler in Hype, 300 lines: a struct's fields from the largest alignment to the smallest, and the tag of an
enum of two variants, one with no bytes, held as a value the other's payload never is. It built itself, and the compiler it built
gave the same bytes again.

| Type | Today | Prototype |
| --- | --- | --- |
| `Option[&T]` | 16 | 8 |
| `Option[&Str]` | 24 | 16 |
| `Option[Option[&T]]` | 24 | 16 |
| `Option[char]` | 8 | 4 |
| `Option[bool]` | 2 | 1 |
| `Option[u32]` | 8 | 8 |
| `struct { a: u8, b: u64, c: u8 }` | 24 | 16 |

The compiler in Hype, built from one source with each layout, checking itself on one core, the least of 10 runs:

| Layout | Instructions | Cycles | Memory |
| --- | --- | --- | --- |
| Today's | 13.713 G | 6.149 G | 248 MiB |
| Fields moved | 13.715 G | 6.152 G | 246 MiB |
| Tags hidden | 13.714 G | 6.095 G | 239 MiB |
| Both | 13.717 G | 6.107 G | 236 MiB |

- **Hidden tags are worth 0.9% of its time and 4% of its memory, and moved fields nothing and 1%.**
- An `Id` of 31 bits, which leaves values free for an `Option[Id]`, changed neither.

## Who writes behind a `&`

`DESIGN.md` names `Mutex` and `Atomic` as the only ones. `cast_mut` of a pointer made from a `&` is found in two more places of
`std`: `PoolThread.work` in `tasks/pool.hype` and `Lookup.work` in `net/names/system.hype`, whose trait gives them a `&Self`.

## What two compilers cost

- **98 of the last 200 commits changed the code of both compilers**, 31 of the 41 of 2026-12-24. In those 98, 51 thousand lines were
  added to or taken from the one in Rust, and 101 thousand the one in Hype.
- Lines of Rust today, tests among them: 95 thousand, of which `sema` is 56 thousand.

| What only a check of a wrong program needs | Lines |
| --- | --- |
| The errors and their texts | 4,481 |
| The borrow check | 3,479 |
| Whether a `match` has every case | 653 |
| Together | 8,613, 9% |

- **A change still goes wrong in one of the two alone.** On this day the compiler in Hype panicked on a trait with an error in its
  parameters, and the one in Rust did not. It was on a case there was already, whose expected file alone would have shown it too. How
  many faults the comparison found that no case would have was not counted.
- **The tests are in Rust too**: 7.2 thousand lines in `driver/tests` and 2 thousand in `corpus` hold the compiler in Hype.
- **Go** builds 1.N by [1.M, where M is N-2 rounded down to an even number](https://go.dev/doc/install/source), and its last compiler in C is in the branch of 1.4.
  **Rust** builds by [the last beta, which it downloads](https://rustc-dev-guide.rust-lang.org/building/bootstrapping/what-bootstrapping-does.html).
  **Zig** keeps [a WebAssembly file](https://ziglang.org/news/goodbye-cpp/) in its repository, and gives as the reason that each feature had
  been written twice.
