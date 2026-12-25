# Waiting to be asked to stop, and a connection whose other end is gone

Two things a server needs of `std`. Facts and sources are [here](research/2026-12-24-c-musl-paths-case-bench.md#a-request-to-end).

## Ctrl-C and its like

```
async fn main(heap: Heap) -> Result[(), NetError]
        uses Net, Signals, Tasks {
    let listener = Net.listen(Address.any(7000))?
    let stop = Signals.listen()
    let (left: served, right: _) = Tasks.race(async || serve(&listener).await(), async || stop.wait().await()).await()
    stop.close()                // from here on Ctrl-C ends the program at once again
    listener.close()
    save_state()
    if served is Err(error) && error != NetError.Stopped {
        fail error
    }
    Ok(())
}
```

Decided:

- **`Signals.listen()` gives a must-close value, and while one is open a request to stop wakes who waits on it and does nothing else.** `close` gives
  the system's own way back, so a second Ctrl-C ends a program that hangs as it cleans up. As Go's
  [`NotifyContext`](https://pkg.go.dev/os/signal#NotifyContext), and as a [socket](proposal-handles.md) keeps its `Net`. A server of
  [HTTP](proposal-http.md) takes such a wait as its `until`, and lets its requests end. Refused: `Signals.wait()` alone, as Tokio's, which takes
  Ctrl-C for the rest of the run with no word; tasks stopped unasked, by which one that never waits cannot be ended.

Mine, to be refused:

- **A request is one thing on each system**: Ctrl-C, a service manager's, and the terminal closed. That is `SIGINT`, `SIGTERM` and `SIGHUP`, and on
  Windows Ctrl-C, Ctrl-Break and the window closed. Log-off and shutdown are taken too, but Windows tells services alone. How it asks a service to
  stop is another way, not covered. `wait` does not say which, until a program needs it. A signal that was ignored as the program started stays so, as
  `nohup` has it. Refused: `SIGHUP` as a word to read the settings anew, which Windows does not have.
- **A request stays made**: from then on each `wait` on that value returns at once, whoever asks and however often, and a second one means nothing
  until `close`. Each value that is open is told. As Go's `NotifyContext`. Refused: one `wait` that uses it up, as Tokio's, by which a server that
  took a connection at that moment waits for ever. Cost: a prompt that takes many Ctrl-C opens a new value for each.
- **After the window is closed Windows ends the program in 5 s, or as soon as the function it called returns**, so that never does, as Go's. It stays
  in place once set, and says "not mine" while no value is open, as taking it away [may
  hang](https://github.com/dotnet/runtime/blob/main/src/libraries/System.Private.CoreLib/src/System/Runtime/InteropServices/PosixSignalRegistration.Windows.cs)
  beside one that runs. The documentation gives the 5 s.
- **It is an effect, `Signals`**, so a test sends a request by an implementation of its own.
- **Linux has a handler that writes to a file the poller waits on, macOS `EVFILT_SIGNAL` with the signal ignored, Windows a function it calls.** The
  first and the last are [functions that C calls](proposal-c-interop.md). On x86-64 Linux the backend writes the two instructions a handler returns
  to, an intrinsic. Refused: `signalfd`, for which every thread has to hold the signal back, those of a C library too, and which a child would start
  with.
- **No other call notices it on Linux.** The handler has `SA_RESTART` and `SA_ONSTACK`, and the wait for a child, which Linux [does not begin
  again](https://man7.org/linux/man-pages/man7/signal.7.html), is asked again for the time left. A child is started with the three held back, and
  takes the system's own way before it lets them through.
- **Who waits for a request waits for the outside, as for a socket**, so it is no "every task waits", and a busy program hears it with no socket open.
  Cost: tasks that wait for each other beside it are not told of.
- **`wait` gives a `Result[(), Stopped]`, and `listen` and `close` are plain.** A program with no `async` `main` cannot wait, so it does not listen.
  Refused, until a program needs it: a plain question whether a request came. The interpreter has no `Signals`, and says so.
- **A child starts with the system's own way for all three, but for one that was ignored as this program started.** Ctrl-C at a terminal goes to the
  children too, which end by it unless they listen.

## Options of a socket

Mine, to be refused:

- **A `TcpStream` asks after 15 s of silence whether the other end is there, again each 15 s, and gives up after 9**, as
  [Go](https://pkg.go.dev/net#KeepAliveConfig) has it unasked. So a `read` from a machine that lost its power ends in two and a half minutes, where
  today it waits for ever. This holds where all that was written had come. Else the system's own bound counts, [13 to 30
  minutes](https://man7.org/linux/man-pages/man7/tcp.7.html) on Linux, and `Tasks.timeout` is the way to a shorter one. Refused: `TCP_USER_TIMEOUT`
  and its like, which on Linux also cut one that lives and reads nothing for that long. `stream.keep_alive(Some(KeepAlive(idle:, interval:, count:)))`
  changes it, and `None` turns it off. It gives a `Result[(), NetError]`. Times are rounded up to a second. One outside 1 to 32767 s, or a count
  outside 1 to 127, is a panic, as Linux takes no more. The read ends with `TimedOut` on every system, so Windows' 10052 becomes that, or with
  `Unreachable` where a router said so. Where the system refuses the default, the connection goes on without it. Windows 10, version 1709, is [the
  oldest that has it](https://learn.microsoft.com/en-us/windows/win32/winsock/ipproto-tcp-socket-options).
- **Each `UdpSocket` may send to a whole network**, which the system refuses until a socket asks, so `std` asks as it opens one. As
  [Go](https://github.com/golang/go/blob/go1.24.0/src/net/sockopt_linux.go). Refused: `broadcast(true)`, a switch for what the address says. Cost: one
  sent there by mistake is no error.
- **Refused, each until a program needs it**: the sizes of a socket's buffers, which systems choose better by themselves; Nagle's wait, as `write` is
  given all there is; `SO_REUSEPORT`, whose meaning differs from system to system; joining a group of receivers; `SO_LINGER`, which
  [Tokio](https://docs.rs/tokio/latest/tokio/net/struct.TcpSocket.html) calls "always incorrect" for its sockets.

## Batches

1. `keep_alive`, and broadcast for each `UdpSocket`, on the four targets.
2. `Signals` on the four targets, after a function that C calls.

Tests: a kid of `tests/packages/children` listens, sends itself each signal, cleans up and ends with its own status; a second one after `close` ends
it. On Windows the kid first takes a console of its own, as Ctrl-C reaches all who share one. Others: under `nohup`; a request during `Child.read`; a
wait beside no other task. A fake `Signals` over a `Channel` works in a [simulated world](proposal-simulated-tasks.md), where the system's own panics,
as a socket does. What only a real Windows tells: whether `close` returns as the window closes, and which code a read gives once the other end is
gone.
