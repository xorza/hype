# Waiting to be asked to stop, and a connection whose other end is gone

Two things a server needs of `std`. Facts and sources are [here](research/2026-12-24-c-musl-paths-case-bench.md#a-request-to-end).

## Ctrl-C and its like

```
async fn main(heap: Heap) -> Result[(), NetError]
        uses Net, Signals, Tasks {
    let listener = Net.listen(Address.any(7000))?
    let stop = Signals.listen()
    Tasks.race(async || serve(&listener).await(), async || stop.wait().await()).await().drop()
    stop.close()                // from here on Ctrl-C ends the program at once again
    listener.close()
    save_state()
}
```

Decided:

- **`Signals.listen()` gives a must-close value, and while one is open a request to stop wakes who waits on it and does nothing else.** `close` gives
  the system's own way back, so a second Ctrl-C ends a program that hangs as it cleans up. As Go's
  [`NotifyContext`](https://pkg.go.dev/os/signal#NotifyContext), and as a [socket](proposal-handles.md) keeps its `Net`. Refused: `Signals.wait()`
  alone, as Tokio's, which takes Ctrl-C for the rest of the run with no word; tasks stopped unasked, by which one that never waits cannot be ended.

Mine, to be refused:

- **A request is one thing on each system**: Ctrl-C, a service manager's, and the terminal closed. That is `SIGINT`, `SIGTERM` and `SIGHUP`, and
  Windows' five events. `wait` does not say which, until a program needs it. A signal that was ignored as the program started stays so, as `nohup` has
  it. Refused: `SIGHUP` as a word to read the settings anew, which Windows does not have.
- **One that came while nobody waited is kept**, so the next `wait` returns at once. Two values that are open are both told.
- **After the window is closed Windows ends the program in 5 s, and nothing holds that up.** The documentation says so.
- **It is an effect, `Signals`**, so a test sends a request by an implementation of its own.
- **Linux has a handler that writes to a file the poller waits on, macOS `EVFILT_SIGNAL`, Windows a function it calls**, which is the first
  [callback](proposal-c-interop.md) there. Refused: `signalfd`, for which every thread has to hold the signal back, those of a C library too, and
  which a child would start with.
- **A child starts with the system's own way for all three**, as for `SIGPIPE`.

## Options of a socket

Mine, to be refused:

- **A `TcpStream` asks after 15 s of silence whether the other end is there, again each 15 s, and gives up after 9**, as
  [Go](https://pkg.go.dev/net#KeepAliveConfig) has it unasked. So a `read` from a machine that lost its power ends in two and a half minutes, where
  today it waits for ever. `stream.keep_alive(Some(KeepAlive(idle:, interval:, count:)))` changes it, and `None` turns it off.
- **`UdpSocket.broadcast(true)`**, as the system refuses to send to a whole network without it, and no other call does the same.
- **Refused, each until a program needs it**: the sizes of a socket's buffers, which systems choose better by themselves; Nagle's wait, as `write` is
  given all there is; `SO_REUSEPORT`, whose meaning differs from system to system; joining a group of receivers; `SO_LINGER`, which
  [Tokio](https://docs.rs/tokio/latest/tokio/net/struct.TcpSocket.html) calls "always incorrect" for its sockets.

## Batches

1. `keep_alive` and `broadcast`, on the four targets.
2. `Signals` on Linux and macOS.
3. On Windows, once a function of Hype can be called back.
