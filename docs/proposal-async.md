# `async`, and `Net` with it

How a function that waits is checked and compiled, what runs it, and the first effects that wait: `Tasks` and `Net`. The
rules a program sees are in [`DESIGN.md`](DESIGN.md#threads-and-async) already.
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

## 5. `Net`

- **`UnixListener` and `UnixStream` are must-close structs over a number and the `&dyn Net` that made it**, as `TcpStream` is.
- **A Unix socket is a stream alone on every system**, as Windows has
  [no other](https://devblogs.microsoft.com/commandline/af_unix-comes-to-windows/). There `accept` goes by `AcceptEx`, as TCP's, and
  `connect` is the plain call on a thread as `blocking`'s, as `ConnectEx` does not take one:
  [Go](https://github.com/golang/go/blob/go1.24.0/src/net/fd_windows.go) and
  [.NET](https://github.com/dotnet/runtime/blob/v9.0.0/src/libraries/System.Net.Sockets/src/System/Net/Sockets/Socket.cs) part them
  so.
- Refused, until a program needs one: TLS, HTTP, options of a socket, a signal such as Ctrl-C as something to wait for.

## Plan

Each step ends with the gate green, and the rules it builds go to `DESIGN.md`, `library/AGENTS.md`, or the `AGENTS.md` of `sema`,
`ir` or `codegen` as it lands.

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

- **On Windows `connect` waits on a thread of the pool**, by an event for the connection and one for the stop, as the language calls no
  pointer of another's, which `ConnectEx` [is given as](https://learn.microsoft.com/en-us/windows/win32/api/mswsock/nc-mswsock-lpfn_connectex).
  Refused: closing the socket to end a plain `connect`, whose number may be another's by then.
- **`join`, `race`, `timeout` and `blocking` give a must-close value too**, so what they run may open a stream.
- **The oldest Linux for a task that waits is 5.11**, for [`epoll_pwait2`](https://man7.org/linux/man-pages/man2/epoll_wait.2.html), whose time
  is to the nanosecond. Refused: `epoll_wait` as well, a second way that rounds a time up to the millisecond.
- **A socket takes IPv6 without a scope**, so a link-local address of another machine is not reached. Refused, until a program needs it.
- **`Net.connect` takes a name and `Net.connect_to` an address**, as a function has one form. Refused: a parameter that is either,
  which needs a trait for two callers.
- **`Net.resolve` gives `Vec[Ip]`, and `Ip.parse` reads an address**, so a program that wants another order than `connect`'s has the parts.
- **A name not answered for is `NetError.NoAnswer`, beside `NameNotFound`**, as trying again helps with the one and not with the other.
- **An operation of Windows that ends with a warning is one that is still told of.** A message with no
  room is an error of the call, and still
  [comes through the port](https://lenholgate.com/blog/2010/01/file-skip-completion-port-on-success-and-datagram-socket-read-errors.html),
  so the status the system wrote decides, and not the error. Microsoft's page of
  [`WSARecvFrom`](https://learn.microsoft.com/en-us/windows/win32/api/winsock2/nf-winsock2-wsarecvfrom) tells of no such case.
