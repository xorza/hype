# Threads, and the compiler in Hype: facts (2026-12-22)

Facts the two proposals rest on. Each names its source; nothing here is a decision.

## Threads as other languages have them

- **Rust's `thread::scope` joins every thread before it returns**, and panics if one panicked
  ([std](https://doc.rust-lang.org/std/thread/fn.scope.html)).
- **Rayon's `join` promises no second thread**: the second closure is offered to idle workers, and the caller runs
  it if none took it. Its documentation warns that closures which wait for one another may deadlock
  ([rayon](https://docs.rs/rayon/latest/rayon/fn.join.html)).
- **Starting and ending threads in a Rust scope**, on a high-end laptop CPU, x86-64 Linux, the median of 400: 15 µs
  for one, 23 µs for two, 81 µs for 8, 328 µs for 31.

## What each system gives

- **Linux: `clone` returns twice, the second time on the new stack**, so a plain call of `syscall` cannot start a
  thread and a few instructions of the backend's must
  ([Wellons](https://nullprogram.com/blog/2023/03/23/)). A stack is safe to unmap only once the kernel says the
  thread has left it, which `CLONE_CHILD_CLEARTID` does by clearing a word and waking who waits on it. Zig's
  [`Thread`](https://github.com/ziglang/zig/blob/master/lib/std/Thread.zig) does so, with a guard page below.
- **Windows: `AcquireSRWLockExclusive` is in `kernel32.dll`** from Vista on
  ([Microsoft](https://learn.microsoft.com/en-us/windows/win32/api/synchapi/nf-synchapi-acquiresrwlockexclusive)).
  `WaitOnAddress` is not: it takes `api-ms-win-core-synch-l1-2-0.dll`
  ([Microsoft](https://learn.microsoft.com/en-us/windows/win32/api/synchapi/nf-synchapi-waitonaddress)).
- **macOS: `os_sync_wait_on_address` is public from macOS 14.4 on**, and its header advises `os_unfair_lock` for a
  lock ([header](https://github.com/apple-oss-distributions/libplatform/blob/main/include/os/os_sync_wait_on_address.h)).
  A Hype executable declares macOS 12.
- **A lock taken twice by one thread** hangs on a futex and on an `SRWLock`; `os_unfair_lock` ends the program.
- **Zig's allocator for threads** has one locked set of free lists a processor, found by a thread-local index,
  and a block freed goes to the list of the thread that frees it
  ([source](https://github.com/ziglang/zig/blob/0.14.0/lib/std/heap/SmpAllocator.zig)).
- **Miri runs threads one step at a time in one thread**, picks the order from a seed and finds data races
  ([README](https://github.com/rust-lang/miri/blob/master/README.md)).

## Threads in Hype as it stands

Tried with small programs, in the compiler as it is.

- **An operation of an effect takes no generic parameters**, so `Threads.join(…)` and `Threads.each(…)` as
  `DESIGN.md` writes them are refused. `join` and `each` as functions over one operation,
  `run(self: &Self, count: usize, job: &fn(usize))`, work today in the interpreter and as an executable, with an
  implementation that runs the closures in order.
- **A closure whose body holds a closure that uses an effect is not checked yet**, so a thread cannot start threads.
- **`join` takes its closures as `&mut fn() -> A`**: a `fn` by value cannot be called from inside another closure.
- **`+ Send`, `+ Sync` and `unsafe impl` parse** and are reported as not checked yet.
- **The emitter for x86-64 uses all 14 registers** beside the stack and frame pointers, so none is free to hold
  what is a thread's own. aarch64 has several free.

## How others moved a compiler to its own language

- **Go's was translated from C by a program written for it**, about 50,000 lines of portable code now, and checked by
  bit-identical output. It ran about 10 times slower at first
  ([Pike](https://go.dev/talks/2015/gogo.slide)).
- **Zig's was written anew**, 250,000 lines beside 80,000 of C++, each feature done twice until the old one was
  dropped. It bootstraps from a WebAssembly build kept in the repository
  ([Kelley](https://ziglang.org/news/goodbye-cpp/)).
- **GCC builds itself three times and compares the second and the third**
  ([install](https://gcc.gnu.org/install/build.html)).

## The compiler in Rust, measured

- **Lines of code to port**, without tests, comments and blank lines: `hype_collections` 800, `hype_sema` 32,950
  (`program` 9,550, `check` 8,770, `resolve` 5,200, `mir` 4,540, `borrowck` 2,040, `machine` 1,550, `value` 650, the
  rest 660), `hype_codegen` 4,940, `hype_link` 2,660, `hype_driver` 2,030, `hype_fmt` 1,870. Together 45,250.
- **The lexer and the parser took 5,425 such lines in Hype**, tests among them, for about 4,300 in Rust.
- **Checking takes 19 µs a line**, on the CPU above in a release build: the compiler in Hype as it is, with the library,
  11,200 lines in 0.12 s and 13 MB; eight copies of it, 55,700 lines in 1.07 s and 50 MB. Building adds little.
- **The compiler in Hype would be about 70,000 lines with the library**, blank ones and comments among them: 1.3 s for
  the Rust one to build, and at the parser's ratio of 11 to 13, 15 to 18 s for itself. An estimate: no other stage has
  been measured.
- **Rust forms with no counterpart in Hype**, by count in the crates to port: about 800 iterator chains, 190 guards of
  a `match` arm, 170 `matches!`, 40 `while let`, and 128-bit integers in `hype_sema`'s `value`.

## The heap of 64 pools

On a high-end laptop CPU, Linux on x86-64, three runs each, a program of one thread with blocks of 24 bytes:

| | one pool, no lock | 64 pools, a lock each |
|---|---|---|
| a block asked for and freed, 3 million times | 78 to 80 ms | 179 to 193 ms |
| 3 lists of a million blocks, made and freed | 98 to 99 ms | 205 to 207 ms |

So a call of `alloc` with its `free` went from 26 ns to 60 ns.

## Threads, measured

On a high-end laptop CPU of 32 threads, of cores of two speeds, Linux on x86-64, one run. macOS and Windows are not
measured. `each` over 2 items of nothing, so one thread started and waited for, takes 18 µs.

| `each` over 64 items of | in order | on all processors |
|---|---|---|
| 0.3 µs | 18 µs | 66 µs |
| 3 µs | 197 µs | 144 µs |
| 32 µs | 2.0 ms | 0.44 ms |
| 300 µs | 19.2 ms | 2.1 ms |

The parser in Hype over the repository's 391 files of 792 kB, five rounds: 106 to 113 ms on one thread, 14 to 21 ms on
all, the first round the slowest.
