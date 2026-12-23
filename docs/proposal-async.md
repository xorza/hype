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

## 3. `each` and `Channel`

- **`Tasks.each(heap, at_most, next, job)` runs a changing number of tasks.** `next` waits for an item in the caller's own task, `job` is
  run with it,
  and at `at_most` runs `next` is not asked until one ends. It returns once `next` gave `None` and every run has ended. The room
  of a run is asked for when it is first needed and kept for the next. An item is an argument, so it may be must-close. It is a
  function over an operation, `repeat`, as `join` is over `both`. Refused,
  until a program has tasks that differ: a group to start tasks in, as [Trio's](https://trio.readthedocs.io/en/stable/reference-core.html#nurseries-and-spawning)
  and Swift's, an allocation a task and
  [no bound](https://github.com/swiftlang/swift-evolution/blob/main/proposals/0381-task-group-discard-results.md).
- **`Channel[T]` is a queue of a fixed length that tasks wait on**: `send`, `receive` and `close`, each through a `&`. It declares
  no effect, as a `Mutex` does not. `send` waits where it is full. `receive` gives what is left after `close`, then `Closed`. A
  `T` is not must-close, as a value nobody received is dropped with the channel. Refused: one with no bound.
- **An operation that has not waited 128 times in a row ends the turn**, as
  [Tokio's budget](https://docs.rs/tokio/latest/tokio/task/coop/index.html), so what is always ready does not starve the
  others. `tasks.task.spend` counts, for a `Channel` and then for a socket.

## 5. `Net`

- **What waits is `async`, with no plain twin, and files stay plain.** No file is waited on with
  [epoll](https://man7.org/linux/man-pages/man2/epoll_ctl.2.html), so an `async` `Fs` is a pool of threads nobody named, and
  makes every program that opens a file `async`. Refused: both forms of what waits, a library above them written twice.
- **`TcpListener`, `TcpStream`, `UdpSocket`, `UnixListener` and `UnixStream` are must-close structs over a number and the `&dyn
  Net` that made it**, as `File` is over `Fs`. `close` neither waits nor fails, and `stream.finish()` says that no more is sent.
- **`read` and `write` take `&self`, so one task reads while another writes.** Two that read one socket at once take turns, in the
  order they came. `write` writes every byte, and one that was stopped has written some, so the stream is then only closed.
- **Linux waits by epoll, macOS by kqueue, each told of a socket once, by its edges**, as
  [Go](https://github.com/golang/go/blob/go1.24.0/src/runtime/netpoll.go). The one idle worker that looks after the timers waits
  there. An operation asks the system first and waits only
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

## What `DESIGN.md` changes

- `Tasks.each` and `Channel`, beside `join` (3).

## Plan

Each step ends with the gate green, and the rules it builds go to `DESIGN.md`, `library/AGENTS.md`, or the `AGENTS.md` of `sema`,
`ir` or `codegen` as it lands.

5. **`each` and `Channel`** (3).
6. **TCP** (5) on Linux, macOS and Windows, by addresses.
7. **UDP, then names** (5), as the resolver on Linux asks over it.
8. **Unix sockets** (5).
9. **An example, an echo server, and its measurements** in the research: requests a second and memory a connection, at 1, 100 and
   10,000 of them, beside Go's and Tokio's on the same machine.
10. **The documents**, and this deleted.

## Decisions

- **An `async` closure in a `Box` is called with no `mut`**, as the run it changes is no part of what a program sees, and one call at a
  time is held by the borrow check alone. Refused: `let mut` for each, which says that something changes and not what.
- **A trait with an `async` method is no `dyn`**, as one with a generic method is not. Refused: such a method left out of the table,
  as one that takes `self` by value is, by which the error stands at a call and not at the type.
- **The compiler in Rust parses `async` and `extern "…"`, and leaves the file out after that**, so the cases of `tests/syntax/` hold
  both parsers to one tree. Refused: a file left out before it is parsed, by a second list of what each parser takes.
- **A run starts in the room of its closure alone**, so `start_run`, `resume`, `current_task` and `end_turn` of `std.tasks.run` are all the
  compiler supplies. What runs one body several times at once, as `each`, makes a closure for each in memory of its own. Refused: an
  intrinsic that starts a run of an `&async fn` in other room, a second way to run one.
- **A library named on macOS is an error at `hype build`**, as every external function is on Linux. Refused: a load command for each,
  which no program here needs and nothing would test.
- **The parser of the editors' grammar is generated once, with the last change of the syntax**, as each is 14 MB in the history. The
  machine that did this work has the CLI of tree-sitter 0.26.9 and `check_grammars.py` names 0.27.3, which this work may not install:
  the older one's parser is committed, and `tree-sitter generate --js-runtime native` by 0.27.3 in the four grammars is left to do.

- **What runs two closures is an operation for two, `both`**, and `join` and `race` are its two ends. Changed from `run` of a slice of
  them: two need no memory, and a list of a length the program computes is what `each` is for. Three are a `join` of a `join`.
- **What has no error of its own is given a time as it is**, by an `impl From[TimedOut] for TimedOut` in `std`.

## To test

- A `race` where both have ended, each with a stream.
- What is not `Send`, refused as an item of `each` and in a `Channel` and a `Mutex` that is shared.
- Tasks that wake each other, many rounds, beside one that must not starve; the panic where none can wake another.
- `each` that takes no more by a message, and lets its runs end; at its bound, with a must-close item, and stopped while runs are
  left: every item is closed.
- On Windows, a read that is stopped, and its buffer written over at once after.
