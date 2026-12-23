# `async`, and `Net` with it

How a function that waits is checked and compiled, what runs it, and the first effects that wait: `Tasks` and `Net`. The
rules a program sees are in [`DESIGN.md`](DESIGN.md#threads-and-async) already, but for those in "What `DESIGN.md` changes".
Facts are in [the research](research/2026-12-23-async.md).

```
async fn main(heap: Heap) -> Result[(), Error]
        uses Net, Tasks, Out {
    let listener = Net.listen(Address.any(8080))?
    defer listener.close()
    Tasks.each(heap, 10_000, async || next(&listener).await(), async |stream| {
        serve(heap, &stream).await() catch e { Out.print("${e}\n") catch _ { } }
        stream.close()
    }).await()
    Ok(())
}

async fn next(listener: &TcpListener) -> Option[TcpStream]
        uses Net {
    let stream = listener.accept().await() catch _ { return None }
    stream.move()
}

async fn serve(heap: Heap, stream: &TcpStream) -> Result[(), Error]
        uses Net, Tasks {
    let arena = Arena.new(heap)
    let time = Duration(ns: 10_000_000_000)
    let request = Tasks.timeout(time, async || read_request(&arena, stream).await()).await()?
    stream.write(answer(&arena, &request)).await()?
    Ok(())
}
```

## 1. The language

- **`async fn` is a kind of function, awaited where it is called**, as
  [Swift's](https://github.com/swiftlang/swift-evolution/blob/main/proposals/0296-async-await.md). Refused: one kind over
  effects that wait, as Go and Zig's `Io`, which needs stacks switched in the runtime; a future as a value, as Rust, which
  needs `Pin` in a language with no lifetime to write; no mark at the call, as Kotlin.
- **What goes into a task is `Send`, and what is made in it is not asked.** A task's closure holds what is `Send`, and so is what
  one task gives another: an item of `each`, a value of a `Channel`, a result of `join`. All else a task holds was made in it and
  goes with it to the next thread, so an arena, a raw pointer or an unmarked `dyn` is held across an `await` with no word.
  Refused: each value held across an `await`, as Rust, by which safe code is an error, and
  [an edit of a body fails a caller](https://rust-lang.github.io/rfcs/3654-return-type-notation.html).
- **It is sound as a task is a thread to the rules, and the system's threads are what runs it.** The proof of Rust's rules names a
  thread by an identifier that stands for who owns a value, and `Send` is that owning it does not depend on which
  ([RustBelt](https://plv.mpi-sws.org/rustbelt/popl18/paper.pdf), 1.2 and 4.1). A task runs one step after another and hands its
  steps on under a lock, so it is such a thread, as long as nothing tells the two apart. [Four
  things](research/2026-12-23-async.md#a-value-that-is-not-send-in-a-task) would, and each has its rule:
  - Safe code asks nothing of the thread it is on: there are no thread-locals and no globals, and none come.
  - What the library does that has to stay on one thread, a lock given back or the last error read, is in a plain function, which no
    wait parts.
  - What another library binds to a thread is reached through an effect not made for sharing, whose implementation its own module
    alone makes. So the task of `main` alone uses it, and that one stays on its thread. Cost: no check asks this of who writes
    such an effect, whose `unsafe` code answers for it.
  - The loop's threads live until the program ends, as Windows cancels what a thread asked for when it ends.
- **`Send` then says that a value may go to another task or thread**, in `marker.hype` too, and no longer that one without it stays on
  the system's thread that made it.
- **An `async` method is not called through `dyn Trait`.** Refused: a size that grows with implementations far from the call.
- **To the borrow check an awaited call is a call.** Nothing is pinned and no rule is added: a loan of a local holds across a
  wait, as the frame it is in stays where it is.
- **`.await()` is an error in a plain closure and in a `defer`.** So no lock is held across a wait, and what a block's end runs
  does not wait. Refused: a `defer` that waits, as Swift has
  [since 6.4](https://github.com/swiftlang/swift-evolution/blob/main/proposals/0493-defer-async.md), as in a stopped task it returns
  at once with its work not done. It can be allowed later, and breaks nothing.
- **An `&async fn` is taken by the library alone**, which gives each call the room of its run from the heap. It lets one closure
  run several times at once. Anyone else calls an `async` closure by value, through `&mut` or in a `Box`. Refused: a call of one
  in any body, whose frame would need room of a size nobody knows there.
- **An `async fn` that reaches itself is an error that names the ring**, told once every instance is known. A boxed closure is
  not followed, as its state is on the heap.
- **A `comptime` value does not measure an `async` closure**, as its size is known after all bodies are.

## 2. The compiler

- **A task is a state machine with no stack.** Refused: a stack a task, which references point into, so it cannot move or grow
  and each reserves a whole one. Cost: a pass over `Mir` every later feature goes through, and a recursive `async fn` that is
  boxed by hand.
- **The function is split on the `Mir` of each instance, once every instance is found**, callees first: the checks, the borrow
  check and the drops see an ordinary body. Refused: a split in `ir` after the optimizer, as LLVM's, whose frames are smaller,
  but `size_of` a closure then depends on what was optimized; one before the borrow check, which would be taught frames.
- **Each becomes one function, `run(frame, task) -> bool`, which says whether it has ended**, and goes on from the state its
  frame names. A caller calls it again on each turn, down to the one that waits, so a debugger shows the calls of a task that
  runs, and nothing is dispatched but by a number. Refused: a frame that holds what to go on with, as Swift's and C++'s, a call
  through a pointer at each return; cost: a turn passes each caller on the way down.
- **`task` is a hidden parameter**, as an effect's implementation is, so nothing is a thread's own.
- **A frame holds the parameters, the result, what lives across an `await`, and the frame of the callee that runs.** Two that
  never live at one `await` share their room, and a value moved out is not alive. A large argument that leaves its place is lent
  where it lies, as a plain call has it, so no frame holds it twice, which Rust's
  [do](https://github.com/rust-lang/rust/issues/62958).
- **A local whose address goes nowhere stays a local**: it is written to the frame only where a wait does happen, and read back
  after. A call that has its answer at once costs the call and one test.
- **A run always reaches its end**, as a stop is an error and no drop, so a frame in the middle has no destructor.
- **An `async` closure is its captures, then the room of its run.** The run reads its captures through a pointer, so the library
  may give it other room. Its table states where the room starts, beside the size and the alignment. Refused: a `boxed` call the
  compiler knows, an allocation for each read.
- **An awaited operation under `dyn` has the room of the largest implementation the program reaches**, taken from the tables. An
  implementation uses no effects, so none awaits one under `dyn` and there is no ring.
- **Two functions of the library's own let a task wait**: one gives the running task, one ends its turn. Both are `unsafe`
  intrinsics of `std`, private to it.

## 3. `Tasks`

```
export effect Tasks {
    async fn run(self: &Self, tasks: &mut [&mut async fn() + Send], until: Until)
    async fn repeat(self: &Self, heap: Heap, at_most: usize,
        next: &mut async fn(usize) -> bool, job: &async fn(usize) + Sync)
    async fn stop_after(self: &Self, time: Duration, job: &mut async fn()) -> bool
    async fn block(self: &Self, job: &mut fn() + Send)
    export async fn sleep(self: &Self, time: Duration) -> Result[(), Stopped]
}
```

- **`join`, `race`, `timeout`, `each` and `blocking` are functions of the effect over these operations**, as `join` and `each`
  are of [`Threads`](../library/std/src/threads.hype): a generic operation has no place in the effect's table. As there, each
  closure and item is taken once whatever an implementation does, so none is `unsafe` to write.
- **`Tasks.each(heap, at_most, next, job)` runs a changing number of tasks.** `next` waits for an item in the caller's own task, `job` is
  run with it,
  and at `at_most` runs `next` is not asked until one ends. It returns once `next` gave `None` and every run has ended. The room
  of a run is asked for when it is first needed and kept for the next. An item is an argument, so it may be must-close. Refused,
  until a program has tasks that differ: a group to start tasks in, as [Trio's](https://trio.readthedocs.io/en/stable/reference-core.html#nurseries-and-spawning)
  and Swift's, an allocation a task and
  [no bound](https://github.com/swiftlang/swift-evolution/blob/main/proposals/0381-task-group-discard-results.md).
- **`timeout` runs its closure in the task it is called in**, and a timer marks what waits in it as stopped. So the closure is not
  asked to be `Send`, and may use the caller's arena. Refused: a task beside a `sleep`, as a `race`.
- **It takes a closure that gives a `Result[T, E]` and gives the same**: an `Ok` is handed back however late, and an error that
  comes once the time is up is `TimedOut`, by `E`'s `From[TimedOut]`. So one `?` is enough, `T` may be must-close, as the stream of
  a `connect` is, and its own end is told from a stop that came from outside, which stays `Stopped`. As
  [Trio's `fail_after`](https://trio.readthedocs.io/en/stable/reference-core.html#cancellation-and-timeouts) raises only where work
  was cut short. Refused: a late success dropped, as [Tokio's](https://docs.rs/tokio/latest/tokio/time/fn.timeout.html), by which
  no deadline stands around what opens a socket; a closure that ends the late one, an argument each call has. Cost: an `E` with a
  place for it, and no closure that gives anything but a `Result`.
- **`race` gives what both gave, as `join` does**, and the first to end has the other stopped, whose result is then most often its
  `Err(Stopped)`. So nothing is discarded, either may be must-close, and the two may be of different types. A server races
  `accept` with a `Channel` to take no more connections, and `each` lets those it has end. Refused: the first result alone, as
  Tokio's `select!`, by which `accept` could not be raced. Cost: the caller looks at both, and is not told which was first.
- **`join` stops neither where one fails**, as `Threads.join` does not, and gives both results. Refused, until a program needs it:
  one that stops the rest at the first error, as Swift's and Trio's groups.
- **A task is stopped by an error from its own waits**, `Stopped`, and so are the tasks it runs. Refused: the state dropped at
  its `await`, as [Tokio](https://tokio.rs/tokio/tutorial/select), under which no must-close value is held across one; a deadline
  passed by hand, as Go's `context`.
- **A stop is asked for, and the cleanup waited for.** What a task holds is released with no wait, even where flushing it may
  wait and fail. Cost: a task that never waits delays the return past the deadline.
- **`sleep` is an operation of `Tasks`.** Refused: of `Clock`, whose file the compiler needs, so it can hold nothing `async`; an
  effect of its own, which a test gives another in the place of. Cost: a test of a timeout waits in real time.
- **`Tasks.blocking(|| load(path))` runs a plain closure on a thread that is not the loop's**, 512 at most, as
  [Tokio](https://docs.rs/tokio/latest/tokio/runtime/struct.Builder.html#method.max_blocking_threads), and more wait their turn.
  A stop does not end one, so it gives no `Stopped`.
- **`Channel[T]` is a queue of a fixed length that tasks wait on**: `send`, `receive` and `close`, each through a `&`. It declares
  no effect, as a `Mutex` does not. `send` waits where it is full. `receive` gives what is left after `close`, then `Closed`. A
  `T` is not must-close, as a value nobody received is dropped with the channel. Refused: one with no bound.

## 4. The loop

- **`main` may be `async`, run by the library's `@lang` loop**, and so may a test. Refused: a plain `main` that calls a function
  to run one, two ways to start.
- **A task goes on on whichever thread is free, and its frame stays where it is.** Refused: a task that stays on its loop's
  thread, which gives the network one core. Cost: what tasks share holds a `Mutex`.
- **The task of `main` alone stays on one thread, the first**, which runs others while that one waits. Cost: `main` may wait for a
  task that computes there.
- **Each thread has a queue, and one with nothing to do takes half of another's**, as Go's and Tokio's. Refused: one queue for
  all, which Go [rejects](https://github.com/golang/go/blob/go1.24.0/src/runtime/proc.go) as it "would inhibit scalability". A
  queue is a list through the tasks themselves, so nothing is allocated for a wait or a wake.
- **A thread is started when a task is ready and none is idle**, up to the number of processors, in one count with `Threads`. One
  that waits gives its place back, so `Threads.join` in a task finds it. A program that never waits starts none.
- **One idle thread waits for the system, and the others for it**, so an event wakes one.
- **A task that is woken while its turn has not ended is run again after it**: its word says so, and no lock is held for a turn.
- **An operation that has not waited 128 times in a row ends the turn**, as
  [Tokio's budget](https://docs.rs/tokio/latest/tokio/task/coop/index.html), so a socket that is always ready does not starve the
  others.
- **Where every task waits for another, the program panics**, `every task waits, and nothing can wake one`, as Go's
  [`checkdead`](https://github.com/golang/go/blob/go1.24.0/src/runtime/proc.go): no socket, no timer and no other thread is left.
- **A timer lies in the frame of who waits for it**, in a heap through those frames.

## 5. `Net`

- **What waits is `async`, with no plain twin, and files stay plain.** No file is waited on with
  [epoll](https://man7.org/linux/man-pages/man2/epoll_ctl.2.html), so an `async` `Fs` is a pool of threads nobody named, and
  makes every program that opens a file `async`. Refused: both forms of what waits, a library above them written twice.
- **`TcpListener`, `TcpStream`, `UdpSocket`, `UnixListener` and `UnixStream` are must-close structs over a number and the `&dyn
  Net` that made it**, as `File` is over `Fs`. `close` neither waits nor fails, and `stream.finish()` says that no more is sent.
- **`read` and `write` take `&self`, so one task reads while another writes.** Two that read one socket at once take turns, in the
  order they came. `write` writes every byte, and one that was stopped has written some, so the stream is then only closed.
- **Linux waits by epoll, macOS by kqueue, each told of a socket once, by its edges**, as
  [Go](https://github.com/golang/go/blob/go1.24.0/src/runtime/netpoll.go). An operation asks the system first and waits only
  where there is nothing yet. Refused: `io_uring`, which Docker's
  [default profile blocks](https://docs.docker.com/engine/security/seccomp/), so a second path is needed beside it. Cost: a system
  call for each read.
- **Windows waits by a completion port, into the program's own buffer.** One that is stopped is canceled and
  [waited for](https://devblogs.microsoft.com/oldnewthing/20110202-00/?p=11613), so the system never writes to a buffer that is
  gone. A future that can be dropped has to copy.
- **`Net.connect(heap, "example.org", 443)` tries the addresses of a name one after another, the next after 250 ms or a failure**,
  as [RFC 8305](https://www.rfc-editor.org/rfc/rfc8305#section-5) has it, so a dead IPv6 route costs that much.
- **Names are asked of the system on macOS and Windows, on a thread as `blocking`'s, and on Linux by a resolver of the library's**,
  as an executable there holds no outside code: `/etc/hosts`, then the servers of `/etc/resolv.conf` over UDP, over TCP where an
  answer is cut, as [Go's](https://pkg.go.dev/net#hdr-Name_Resolution). Cost: what only the C library knows, as a name by mDNS, is
  not found there. One that is stopped returns at once, and its thread throws the answer away.
- **`NetError` is a type of its own**, with `Stopped`, `Refused`, `Reset`, `Unreachable`, `AddressInUse`, `NameNotFound` and the
  others a caller tells apart, and `Other(code)`.
- **A Unix socket is a stream alone on every system**, as Windows has
  [no other](https://devblogs.microsoft.com/commandline/af_unix-comes-to-windows/). There `accept` goes by `AcceptEx`, as TCP's, and
  `connect` is the plain call on a thread as `blocking`'s, as `ConnectEx` does not take one:
  [Go](https://github.com/golang/go/blob/go1.24.0/src/net/fd_windows.go) and
  [.NET](https://github.com/dotnet/runtime/blob/v9.0.0/src/libraries/System.Net.Sockets/src/System/Net/Sockets/Socket.cs) part them
  so.
- Refused, until a program needs one: TLS, HTTP, options of a socket, a signal such as Ctrl-C as something to wait for.

## 6. A library named by an external function

- **`unsafe extern "ws2_32.dll" fn WSASend(…) -> i32` names the library**, as Zig's `extern "ws2_32" fn`. One without a name is of
  the system's own, `libSystem` or `kernel32.dll`. The name is the file's, whole. Refused: a marker, `@library("…")`, as a marker
  does not change the code it is on; one name for a file's functions, where a declaration no longer says whose it is.
- **A program loads a library only where it reaches a function of it**, so one without `Net` still loads `kernel32.dll` alone.

## 7. The compiler in Rust

- **It leaves out every file that holds the word `async` or an `extern` with a library's name**, told from the tokens. So `std` is
  one package, and the files with either are the other compiler's alone, as rustc's library hid what the last compiler lacked
  behind [`cfg(not(bootstrap))`](https://rustc-dev-guide.rust-lang.org/building/bootstrapping/what-bootstrapping-does.html).
  Refused: a package `hype.net`, to which `std` would export how it asks the system; an older `std` kept beside, each fix made
  twice. Cost: no other file of `std` names what one of these declares, and a mistake there gives an unknown name in the gate.
- **A case of `tests/` that holds either is run by the compiler in Hype alone**, by the same rule, in the suites there are. Where
  the two are held to the same `Hir` and `Mir` over `std`, those files are left out of both.

## What `DESIGN.md` changes

- "Never through `&`" of an `async` closure: but by the library, which gives each run its room (1).
- "It is `Send` with all it holds across an `await`": its captures alone are, and what tasks give each other (1). What "not
  `Send`" promises changes with it: that two threads never reach a value at once, not that it stays on one.
- No thread-local and no way for safe code to ask which thread it is on, stated as a rule, since `Send` rests on it (1).
- `Tasks.each` and `Channel`, beside `join` (3).
- `timeout` takes what gives a `Result` and gives the same, and `race` gives both results (3).
- "A timer's `sleep`" is `Tasks.sleep` (3).
- No `.await()` in a `defer` (1).
- The way to name a library, which it left to `Net` (6).

## Plan

Each step ends with the gate green, and the rules it builds go to `DESIGN.md`, `library/AGENTS.md`, or the `AGENTS.md` of `sema`,
`ir` or `codegen` as it lands.

1. **What the reference leaves out** (7), and `extern "…" fn` (6): the parser, the formatter, the editors' grammars, and imports
   of several libraries in `link`'s PE file.
2. **The check** (1): `async` functions, operations, methods, closures and types; where `.await()` stands; what is
   `Send`; the ring. Until the next step a program that awaits is refused at `hype build`.
3. **The split** (2): frames, closures' tables, the room under `dyn`. `--dump ir` shows both halves, and `--verify` holds them.
   Tested by a loop of a few lines that runs one task.
4. **The loop and `Tasks`** (3, 4): `main` and tests, `run`, `sleep`, `block`, `stop_after`, then `join`, `race`, `timeout`,
   `blocking`.
5. **`each` and `Channel`** (3).
6. **TCP** (5) on Linux, macOS and Windows, by addresses.
7. **UDP, then names** (5), as the resolver on Linux asks over it.
8. **Unix sockets** (5).
9. **An example, an echo server, and its measurements** in the research: requests a second and memory a connection, at 1, 100 and
   10,000 of them, beside Go's and Tokio's on the same machine.
10. **The documents**, and this deleted.

## Decisions

- **The parser of the editors' grammar is generated once, with the last change of the syntax**, as each is 14 MB in the history. The
  machine that did this work has the CLI of tree-sitter 0.26.9 and `check_grammars.py` names 0.27.3, which this work may not install:
  the older one's parser is committed, and `tree-sitter generate --js-runtime native` by 0.27.3 in the four grammars is left to do.

## To test

- A `race` where both have ended, each with a stream; a task stopped before, during and after a wait.
- A `timeout` whose `Ok` comes late, whose error comes late, and that is itself stopped from outside.
- A loan of a local buffer that is live as its task goes on on another thread; an arena held over a wait,
  and one used in a `timeout`.
- What is not `Send`, refused on each way into a task: a capture, an item of `each`, a result of `join`, a `Channel` and a `Mutex`
  that is shared, one behind a type parameter, an associated type or a `dyn`, and an effect not made for sharing.
- A task woken before its turn ended, many rounds; tasks that wake each other, beside one that must not starve.
- `each` that takes no more by a message, and lets its runs end; at its bound, with a must-close item, and stopped while runs are
  left: every item is closed.
- The size of a frame, as an exact number: two locals that share room, an argument moved on, a callee's.
- On Windows, a read that is stopped, and its buffer written over at once after.
