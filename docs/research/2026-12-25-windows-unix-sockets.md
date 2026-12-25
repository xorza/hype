# The end of a connection over a path on Windows

Measured on Windows 11, build 26200, 2026-12-25.

**A read may wait for good.** Where one end of an `AF_UNIX` connection calls `shutdown(SD_SEND)`, or `closesocket`, at the moment the other
calls `WSARecv` with an `OVERLAPPED`, the read is `WSA_IO_PENDING` and never ends. It is the system's: a program in C of two threads, with an
event for each read and no completion port, has it too. The same program over TCP has none.

| Program | Rounds | Reads that never ended |
|---|---|---|
| C, two threads | 20000 | 441 |
| Hype, two tasks, over a path | 3000 | 35 of the 600 where the two meet, 0 of the others |
| Hype, two tasks, over TCP | 600 | 0 |

**What tells of it.** In each of 167 such reads, `WSAPoll` with no wait, called right after `WSARecv` returned, gave `POLLHUP`. A second read
asked while the first waits ends at once, with 0 bytes, and so does one asked after the first is ended by `CancelIoEx`, in 441 of 441.

**One look is not enough.** With a `WSAPoll` right after each `WSARecv`, 6 of 240000 rounds of `tests/run/unix.hype` still waited for good: the
system may tell of the end a moment after the look. With more looks, after 1 ms and then each time after twice as long, none of 3600000 did.

OpenJDK met a `WSARecv` that ignores the end of the other side, in
[JDK-8279916](https://bugs.openjdk.org/browse/JDK-8279916).
