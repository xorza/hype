# Threads

A program runs closures on several threads, and what two threads may share is held by the check. On all four targets.
Facts and sources are in [`research/`](research/2026-12-22-threads-and-self-hosting.md).

```
use std.sync.Mutex
use std.threads.each
use std.threads.join

fn main(heap: Heap) uses impl Threads, impl Out {
    mut chunks = load(heap)
    let found = Mutex.new(0_usize)
    each(&mut chunks, |chunk| {
        let count = step(chunk)
        found.lock(|n| *n += count)
    })
    let both = join(|| left(&chunks), || right(&chunks))
    print("${both.left} ${both.right}")
}
```

## Decisions

Decided before, in `DESIGN.md`, for reasons it does not hold yet:

- **A thread lives no longer than the call that starts it**, as Rust's
  [`thread::scope`](https://doc.rust-lang.org/std/thread/fn.scope.html), so its closure borrows as any closure does.
  Refused: a detached thread beside it, a second kind that owns all it captures.
- **A shared effect is told by its operations' `&Self`.** Refused: a mark on the effect, two ways to say one thing; a
  thread's closure with no effect, where no server gives a thread to a connection.
- **Two traits, `Send` and `Sync`.** Refused: one for both, where an arena a thread does not compile, as an arena
  moves and is not shared.
- **A `Mutex` is entered by a closure**, as Swift's
  [`withLock`](https://developer.apple.com/documentation/synchronization/mutex). Refused: a guard, a lock held to its
  block's end and a type that is `Sync` and not `Send`; channels alone, where a counter is a thread and a protocol;
  `lock` as an effect, which no implementation of an effect could call. Cost: no lock spans two statements.
- **`+ Send` and `+ Sync` end a `fn` or a `dyn`, and neither is assumed**, as Rust's `dyn Trait + Send`. Refused: a
  marker before the type; every such type both, which refuses a closure that pushes to an arena. The flags are the
  type's own, in `TyKind`, and a type with more of them is taken where one with fewer is.

New, the user's:

- **`join` and `each` are functions of `std.threads`, over one operation**, `Threads.run(count, job)`, which calls `job`
  with each number below `count`. `DESIGN.md` writes them as operations and also says that an operation takes no
  generic parameters; both cannot hold. Refused: generic operations, which no table holds, so `dyn Threads` goes.
- **The closures of one call may run one after another, in any order, and none may wait for another.** No more threads
  run than the machine has processors, and what finds none free runs on its caller, as
  [rayon](https://docs.rs/rayon/latest/rayon/fn.join.html) has it. So `join` inside `join` stays bounded, and one
  after another, as the interpreter runs them, is a right run. Refused: a thread for each closure, as Rust's scope,
  where a parallel sort starts thousands. Cost: a loop that serves for the program's life may keep its neighbour
  from running, and belongs to `Tasks`; one that spins on an `Atomic` until another closure sets it may spin for ever.
- **`Atomic[T]` stands beside `Mutex[T]`**, for `bool` and the integers of 32 and 64 bits: `load`, `store`, `swap`,
  `compare_swap`, `add` and `sub`, all through `&`. It is the third exception to `&` being read-only, and `DESIGN.md`'s
  rule on determinism names it with `Mutex`. Refused: `Mutex` alone, where a shared counter takes a lock.

The compiler's own:

- **An atomic operation takes no memory order: each is sequential**, as in
  [Go](https://pkg.go.dev/sync/atomic). Refused for now: an order at each call, as Rust and Zig, for speed no program
  has asked for, and wrong in ways no test shows. One can be added beside it.
- **`Atomic.add` panics where the sum does not fit**, as `+` does, and leaves the number as it was. Refused: wrapping, as
  Rust, the one place where an overflow would pass unseen. Cost: a loop over compare-and-swap in place of one
  instruction.
- **A type is `Send` or `Sync` by its fields, found by the solver**, a recursive type assumed so until a field says
  not, as rustc's auto traits. A type parameter is either only by its bound. The error names the field in the way.
- **`Vec`, `Box` and `String` state both for `T` and the allocator being so, `Arena` states `Send` alone.**
- **One intrinsic starts a thread, and may say that there is none to have.** The library then runs the closure where
  it is, a path every program has. The interpreter always says so and needs no second stack of frames. Refused: threads
  in the interpreter in an order from a seed, as Miri. Cost: it finds no data race in `unsafe` code.
- **Linux: `clone` in a few instructions of the backend's, an 8 MiB stack from `mmap` with a guard page, and the end
  told by `CLONE_CHILD_CLEARTID`**, as Zig does. macOS: `pthread_create`. Windows: `CreateThread`. The last two are given
  the address of an entry the backend writes by the system's calling convention.
- **The lock is the system's: a futex, `os_unfair_lock`, an `SRWLock`.** `WaitOnAddress` needs another library than
  `kernel32.dll`, and macOS has a public wait only from 14.4 on. The backend learns three
  atomic operations, load, store and compare-and-swap, of 32 and 64 bits; the others are loops over them.
- **A `Mutex` locked again by the thread that holds it never returns**: it hangs on Linux and Windows and ends the
  program on macOS. `hype interpret` reports it at its place. Refused: a panic, which needs the thread's number at each
  lock, and no register of x86-64 is free to hold it. Cost: a behavior that differs by system.
- **The heap becomes 64 pools, each with a lock of its own**, chosen by the address of the caller's stack, so threads
  seldom meet. A block goes back to the pool it came from, which the head of its 64 KiB run names: runs are aligned to
  their size. Refused: one lock over one pool, where every thread waits; a pool a thread with none, which needs what is a
  thread's own and leaves a block with whoever frees it, so a producer and a consumer grow for ever. Cost: two atomic
  operations a call, in programs of one thread too.
- **A panic in any thread ends the program, and only the first one prints**, as `DESIGN.md` says a panic does.
- **No pool of waiting threads.** Starting one takes about 15 µs in Rust on Linux. It is measured on each system in the
  last batch.

## Plan

Each batch ends green, its lines of `DESIGN.md` and of the `AGENTS.md` files with it. About 1,600 lines of Rust and 800
of Hype, tests aside.

- [ ] **1. A closure inside a closure that uses an effect**, which the check does not take yet: threads start threads
  through it. The captures of the inner one stand in the outer one's run. Tests: cases of `check/`, `mir/` and `run/`,
  each kind of capture through two levels.
- [ ] **2. `Send` and `Sync`**: the two traits, the solver's answer for each kind of type, the flags of `fn` and `dyn`,
  `unsafe impl`, and that an implementation of a shared effect is `Sync`. Tests: a table of types with both answers; an
  error for each way to be neither; a recursive type.
- [ ] **3. Atomics and the lock**: the three operations on both architectures and in the interpreter, `Atomic[T]`, `lock`
  and `unlock` on each system, `Mutex[T]`. Tests: the bytes of the instructions; each operation at the ends of each type; a lock inside a lock of another; the same one twice, in `interpret/`.
- [ ] **4. The heap for several threads**, and the lock a panic takes. Before any thread starts, so none meets the
  old heap. Tests: the pools over a test's own pages; a block back in the pool it came from. The time of `alloc` and
  `free` before and after.
- [ ] **5. Threads**: the start on each system, `Threads.run`, `join` and `each`. Tests: every case of `run/` agrees
  between the engines, as now; `join` nested ten deep; more items than processors; a million blocks freed by another
  thread than the one that asked for them; a panic in a thread prints once, with status 101.
- [ ] **6. Measure and settle**: starting a thread on each system, `each` over work of 1 µs to 1 ms, the parser over the
  repository's files on one thread and on all.

Done when batch 5 passes on every lane, macOS on aarch64 and Linux on aarch64 among them, whose memory order is the weak
one.

## Risks

- **A missing order between two threads shows seldom.** Every atomic operation is in sequential order, and the tests
  that share memory run many rounds. No tool that finds races reads our executables.
- **Runs aligned to 64 KiB** take a larger mapping on Linux and macOS, whose edges go back. Batch 4 measures it.
- **The error for a type that is not `Send`** is the one people meet most. Its text is settled on the cases of batch 2.
