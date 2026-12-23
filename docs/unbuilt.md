# What is decided and not built

The reasons behind rules `DESIGN.md` already states, or gives as to come, for work with no proposal yet.
A proposal takes its section over and deletes it here. The facts and sources are in
[`research/`](research/2026-12-21-compiler-architecture.md).

## `async`

- **`async fn` is a kind of function, awaited where it is called**, as
  [Swift's](https://github.com/swiftlang/swift-evolution/blob/main/proposals/0296-async-await.md). Refused:
  one kind over effects that wait, as Go and Zig's `Io`, which needs stacks switched in the runtime; a
  future as a value, as Rust, which needs `Pin` in a language with no lifetime to write; no mark at the
  call, as Kotlin; a postfix `.await()`, a method on what is no value.
- **A task is a state machine with no stack.** Refused: a stack a task, which references point into, so it
  cannot move or grow and each reserves a whole one. Cost: a pass over `Mir` every later feature goes
  through, and a recursive `async fn` that is boxed by hand.
- **A closure's captures and the state of its run are one value**, so nothing is pinned: who awaits it owns
  it or borrows it through `&mut`. Refused: a `boxed` call the compiler knows, an allocation a read; a
  `dyn Trait` with an `async` method, whose size grows with implementations far from the call. An
  effect's awaited operation is sized by the implementations the program puts in force.
- **`main` may be `async`, run by the library's `@lang` loop.** Refused: a plain `main` that calls a
  function to run one, two ways to start.
- **Files are plain.** No file is waited on with [epoll](https://man7.org/linux/man-pages/man2/epoll_ctl.2.html),
  so an `async` `Fs` is a pool of threads nobody named, and makes every program that opens a file `async`.
  Refused: both forms of what waits, a library above them written twice.
- **A task is stopped by an error from its own waits**, as Swift's cancellation asks to be checked. Refused:
  the state dropped at its `await`, as [Tokio](https://tokio.rs/tokio/tutorial/select), under which no
  must-close value is held across one; a deadline passed by hand, as Go's `context`. Cost: a task that
  computes is not stopped before its next wait.
- **A task may go on on another thread, and its frame stays where it is**, so a loan of a local holds across a wait, with no
  type for pinning that a program sees. `Send` checks who may use the frame. Refused: a task that stays on its loop's thread,
  which needs no `Send` and gives the network one core. Cost: what tasks share holds a `Mutex`.
- **`join`, `race` and `timeout` are library functions over fixed operations of an effect**, as `join` and `each` are over
  [`Threads`](../library/std/src/threads.hype): a generic operation has no place in the effect's table.
- **What `race` or `timeout` may discard is no must-close value**, on either side of a result. `join` takes one, as it gives
  both results back.
- **A stop is asked for, and the cleanup waited for.** What a task holds is released with no wait, even where flushing it may
  wait and fail. Cost: a task that never waits delays the return past the deadline. See
  [the cancellation cases](research/2026-12-23-language-audit.md#before-async).
- **To test**: a losing task that has already returned, a task stopped during a wait, and a loan of a buffer that is live as
  its task goes on on another thread.
- **To settle**: whether an `await` written after an operator, which covers the rest of its expression, is
  an error.

## The compiler in Rust, cut down

`DESIGN.md` says what it is for. The sizes are [measured](research/2026-12-22-compiler-in-rust-sizes.md): more than half of it
is the check, the borrow check and comptime, which the compiler in Hype needs to be built, so what is saved is mostly
what is never written there.

- **Every target stays**, so each system builds the compiler from source. Refused: one target, by which every other system
  is first built for from a machine of that one.
- **The borrow check, the texts of the errors and `interpret` stay while it is the reference.** `interpret` is what a
  backend is tested against, and it checks `unsafe` code. Whether any of them goes after that is asked then.
- **To settle, with the first feature it does not know**: where the library's modules that use one lie. Every file of a
  package is checked, used or not, so one `async fn` in `std` ends the compiler's own build. A pin on an older `std`
  is a folder here, as the compiler in Rust fetches nothing. A package of their own is the other way.

## What the optimizer may learn

- **A tag hidden in a value the payload cannot take, and fields moved within a struct not marked `@layout(c)`**, change
  `size_of`, so both compilers change with them.
- **Memory changed behind a shared reference has a type the compiler knows, before the optimizer relies on a `&`.** Nothing tells
  it of such storage today: `Mutex` casts a pointer to an ordinary field. As Rust's
  [`UnsafeCell`](https://doc.rust-lang.org/std/cell/struct.UnsafeCell.html). All that references promise is worth
  [2%](research/2026-12-23-optimizing-backend.md#what-each-optimization-is-worth), so the
  [backend](../compiler/hype/ir/AGENTS.md) does without.

## Benches

- **A bench is `bench "name" fn(heap: Heap) { }`, as a test is written**, and `bench` in a condition is whether they are built.
  It waits for the first who needs one. Refused: a function under a marker, a second form for what a test already has.

## More targets

- **No target is planned past the four there are.** Refused: WebAssembly, where a raw pointer and `syscall` mean nothing.
- **A path of 260 characters or more fails on Windows** without a `\\?\` before it: an `IoError` until a program
  meets one.
- **A 32-bit target brings the target to `layout`**, which takes none today.
- **An external function on Linux waits for dynamic linking**, and one of a library other than the system's
  on macOS likewise. A position-independent executable comes with the first.
