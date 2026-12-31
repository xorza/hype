# Tasks

`std.tasks` is what an `async` `main` runs on. A `Scheduler` has a `Worker` for each processor, each with a `Queue` of the tasks that are ready and the `Timers` of those it ran, and there is a `Pool` of threads for what does not wait. Which worker waits and which is called is `Idle`'s to say, which asks the system nothing, so a test drives it over chance. A task lies in the frame of who waits for it, and all that waits goes on by `Task.call`.

- **`join`, `race`, `timeout` and `blocking` are functions of the effect over its operations**, as `join` and `each` are of `Threads`: a generic operation has no place in the effect's table. An implementation is `std`'s alone, as nobody else can run a `Job`. `join` and `race` are the two ends of one operation for two closures, `both`, which needs no memory.
- **`timeout` runs its closure in the task it is called in**, and a timer marks what waits in it as stopped. So the closure is not asked to be `Send`, and may use a raw pointer or an unmarked `dyn` of the caller's.
  - Refused: a task beside a `sleep`, as a `race`.
- **A wait that is stopped or late is one `WaitError`**, so an error of a library's own is made from one type, and a `timeout` around a `sleep` needs no error of its own. It has these two cases for good, so a program that makes its error of one names both.
  - Refused: `Stopped` and `TimedOut` each a type, by which `sleep` says that it is never late, and every error is made from both.
- **`timeout` hands back an `Ok` however late, and an error that comes once the time is up is `TimedOut`**, by the error's `From<WaitError>`. So one `?` is enough, the value may be must-close, and its own end is told from a stop that came from outside, which stays `Stopped`.
  - Refused: a late success dropped, as [Tokio's](https://docs.rs/tokio/latest/tokio/time/fn.timeout.html), by which no deadline stands around what opens a socket.
- **With no time a `timeout` stops its closure as it first waits, and not before**, or once it has done as much as fits in a turn, so a program learns what has come by now, as whether a kept connection was closed. As [Tokio's](https://docs.rs/tokio/latest/tokio/time/fn.timeout.html), which asks the closure before the time.
  - Refused: a timer like any other, by which one in 128 of them ended before it began.
- **`Tasks.each` runs as many tasks as there are items**, and no more at once than it is told. The first closure waits for the next item in the task that called. The call returns once every run has ended. An item may be must-close.
- **Tasks hand each other values through a `Channel<T>`, a queue of a fixed length**: `send` waits where it is full and `receive` where it is empty, and after `close` it gives what is left, then `Err(ChannelError.Closed)`.
- **`Tasks.each` runs a number of tasks that changes, with a bound**, and an item is an argument of its closure, so it may be must-close. Refused, until a program has tasks that differ: a group to start tasks in, as [Trio's](https://trio.readthedocs.io/en/stable/reference-core.html#nurseries-and-spawning) and Swift's, an allocation a task and [no bound](https://github.com/swiftlang/swift-evolution/blob/main/proposals/0381-task-group-discard-results.md).
- **Each place of `each` has a copy of the closure, byte for byte**, as a closure runs one call at a time, in the room it has for its run. What it captures is `Sync` and only read, and the copy ends nothing. The next item takes the place of one whose run has ended, so a server asks for memory only as more connections are open at once than ever before.
- **`each` gives a new item to a worker with nothing to do**, in that one's line, as items that come one at a time and compute would else run one after another. Others leave it there, as that worker is about to run it.
  - Cost: a wake for each item, [measured](../../../../docs/research/2026-12-23-async.md#an-echo-server-measured).
- **`Net.serve` is `each` for a library that hands what it has opened to its caller**, as a server does each request. The type of its closure declares `dyn Clock`, `dyn Net`, `dyn Random` and `dyn Tasks`, as what is handed over holds the library's own, which the caller's closure may ask by [no other way](../../../../docs/DESIGN.md#side-effects).
  - Refused: those effects in the type of `each`, by which every closure is called through a table; a closure that makes one for each request, which could capture nothing by reference.
- **A group of tasks belongs to the scope it was opened in**, so a `timeout` around the `accept` of a server that `each` runs stops that alone, and one around the `each` stops every connection.
- **A `Channel` declares no effect, as a `Mutex` does not**, and hands a value from task to task where one waits, so each is served in the order it came. A value in it is not must-close, as one that nobody received is dropped with the channel.
  - Refused: one with no bound, which hides that the receiver is slower.
- **`try_send` of a `Channel` waits for nothing**, and gives the value back where it is not taken, as [Tokio's](https://docs.rs/tokio/latest/tokio/sync/mpsc/struct.Sender.html#method.try_send).
- **`try_receive` of a `Channel` is the same for who takes, and gives an `Option` that does not tell a closed one from an empty one.**
- **`Leases` keeps what must be closed behind a `&`, as the open connections of a client**: a lease is one use of a value, the last to end one of a value that is retired is given it to close, and `close` hands out what is left. It is `unsafe` once for all, as no list holds a must-close value and none can be shared but by who outlives its users.
  - Refused: an `Arc`, a second way to own a thing, by which nobody sees who closes it; a `Vec` that takes what is must-close, whose own end would lose it.
  - Cost: an allocation for each value, and one that is looked for is found by asking each.
- **A `Monitor` is a value that a task waits at until it is in some state, which the waiting task states as a closure**, as the connection of HTTP/2 that a hundred requests share. Whoever changes the value asks the closures of those that wait, so none misses a change or wakes for nothing, and what is waited for is taken in the same moment. It is Brinch Hansen's [`await`](https://dl.acm.org/doi/10.1145/361932.361937) of a monitor, and Tokio's [`wait_for`](https://docs.rs/tokio/latest/tokio/sync/watch/struct.Receiver.html#method.wait_for), whose waiters each wake to look.
  - Refused: a channel beside a `Mutex` for each task that waits, by which the two are kept in step by hand.
  - Cost: a change asks each closure there is, and so does a `lock` that changes nothing: what only reads is a `look`.
- **The 128th operation in a row that has not waited ends the turn as it starts, however the others ended**, as [Tokio's budget](https://docs.rs/tokio/latest/tokio/task/coop/index.html), so what is always ready does not starve the others.
- **`join` stops neither where one fails**, as `Threads.join` does not.
  - Refused: one that stops the rest at the first error, as Swift's and Trio's groups.
- **`sleep` is an operation of `Tasks`.**
  - Refused: of `Clock`, as what lets a task wait is the scheduler: each clock that a test sets would need one.
- **`Tasks.blocking` has 512 threads at most**, as [Tokio](https://docs.rs/tokio/latest/tokio/runtime/struct.Builder.html#method.max_blocking_threads), and more wait their turn. They are not counted among the processors' threads, as most wait for the system. A stop does not end one, so it gives no `Stopped`.
- **A thread that ran for `blocking` ends once it had nothing to do for 10 s**, as [Tokio's](https://docs.rs/tokio/latest/tokio/runtime/struct.Builder.html#method.thread_keep_alive). It is joined by the next that ends, as no thread waits for itself, so one that has ended is kept at the most.
- **A lookup of a name has threads of its own, 64 at the most**, as the system's cannot be stopped: those that a `timeout` gave up would else have every thread that reads a file. libuv [holds them to half](https://github.com/libuv/libuv/blob/v1.49.2/src/threadpool.c) of its threads for the same reason.
- **A task goes on on whichever thread is free, and its frame stays where it is.**
  - Refused: a task that stays on its worker, which gives the network one core.
  - Cost: what tasks share holds a `Mutex`.
- **The task of `main` alone stays on one thread, the first**, which runs others while that one waits, as `main` may hold what is not `Send`, and what a system binds to that thread. A library that has such a thing asks `is_in_main`.
  - Cost: `main` may wait for a task that computes there.
- **A task that another wakes is run next by the same worker**, once that one waits, 3 times in a row at most, and is any worker's to run once the other has done 8 more operations. As [Tokio's slot](https://docs.rs/tokio/latest/tokio/runtime/index.html#multi-threaded-runtime-behavior-at-the-time-of-writing). What is no `async` function does not know its worker, as `Monitor.lock`, `try_send` and `close`, so for what these wake one is called.
  - Refused: a worker called for each task that is woken, [four times as long](../../../../docs/research/2026-12-23-async.md#two-tasks-by-turns) for two that hand a number to and fro.
- **`join` calls a worker for its second half alone**, as the task that asks ends its turn at once and so runs the first.
- **Each worker has a queue, and one with nothing to do takes half of another's**, 128 at the most, as the lock is held meanwhile. As Go's and Tokio's. A queue is a list through the tasks themselves, so nothing is allocated for a wait or a wake.
  - Refused: one queue for all, which Go [rejects](https://github.com/golang/go/blob/go1.24.0/src/runtime/proc.go) as it "would inhibit scalability".
- **A worker is started when a task is ready and none is idle**, up to the number of processors, in one count with `Threads`. One that waits gives its place back, so `Threads.join` in a task finds it. While one that was called looks for work, no other is, as in Go and Tokio: the last to find some calls the next, also for what another that found some before it left.
- **The threads live until the program ends**, as Windows cancels what a thread asked for when it ends.
- **One idle worker waits in the `Poller`, for the sockets and the first timer, and the others until they are called**, so an event or a time that is up wakes one. Where every worker is busy, each looks at both every 64 turns, as [Tokio's `event_interval`](https://docs.rs/tokio/latest/tokio/runtime/struct.Builder.html#method.event_interval) has it. One has the poller at a time, as what ends a wait there ends that of one, and with two it could be the wrong one.
- **A thread that the system refuses is asked for again by the next call for a worker**, and not by the round that follows the refusal, so a limit that is lifted later is no loss for good.
- **A task that is called while its turn has not ended is run again after it**: its state says so, and no lock is held for a turn. Who calls one holds the lock that the task takes before it leaves what it waits on, so none is called that has ended.
- **A wait for what no task brings about is by `wait_outside`**, which counts it, and mostly at a `Bell`. What has come goes before a stop, so nothing that the system told is lost. A wait that is not counted would be a false "every task waits".
- **What waits looks again each time it goes on**, at what it waits for and at whether it is stopped, so a call for no reason does no harm.
- **A `World` runs tasks in an order left to chance, and its clock jumps to the next timer once all wait**, so a server is tested in a hundred orders by `@cases(100)`, and an hour's timeout takes no time. It is a `Scheduler` with one worker and a loop of its own, which `Random` alone tells what to do: so a failure repeats, and is made smaller towards zeros, the order that the tasks became ready in with nothing late. As [FoundationDB](https://apple.github.io/foundationdb/testing.html) and [turmoil](https://github.com/tokio-rs/turmoil) do.
  - Refused: the clock alone, as Go's [`synctest`](https://pkg.go.dev/testing/synctest), by which nothing decides the order and a server needs a `Net` of each test's.
  - Cost: who forgets `with Clock` reads the real one, and nothing says so.
- **A turn in a world has 128 operations, halved 0 to 7 times by chance**, so tasks are parted where nothing waits too. A race between two atomic operations is not found.
- **A world's network is one machine's that has every address, in memory**, for TCP, UDP and paths. What is sent is late, in pieces, and with a `Weather` that says so cut, lost or there twice. It holds a program to the strictest of the systems: who closes an end with bytes left to read has the other lose what it had not read. What is sent takes 10 µs at the least, so a task that asks over and over has time pass.
  - Cost: one that asks nothing of the network and never waits holds the clock still.
- **What a world does not have is a panic that says what to put in the place**: the system's sockets and requests to stop, by which the clock would stand still or jump past what comes. `Fs`, `Threads` and a child are the system's there too. `Tasks.blocking` runs its closure where it stands, as another thread would bring an order that nobody picks.
- **`World` is for a program as for a test**: a game may run its rules so.
- **Where every task waits for another, the program panics**, as Go's [`checkdead`](https://github.com/golang/go/blob/go1.24.0/src/runtime/proc.go): no timer is set, and no other thread works.
- **A timer lies in the frame of who waits for it**, in a heap through those frames, as [libuv's](https://github.com/libuv/libuv/blob/v1.49.2/src/heap-inl.h). Each worker has a heap of its own, as [Go's](https://github.com/golang/go/blob/go1.24.0/src/runtime/time.go) processors have, and shows the time of its first to the others.
  - Refused: one heap for all, by which a `timeout` around each read [cost 40%](../../../../docs/research/2026-12-23-async.md#an-echo-server-measured) of a server's speed, and now 13 to 20%.
- **A worker waits by a futex on Linux, a semaphore of `libdispatch` on macOS and an event on Windows**, as [Rust's `Parker`](https://github.com/rust-lang/rust/tree/1.84.0/library/std/src/sys/sync/thread_parking) does on macOS.
  - Refused: a wait on an address there and on Windows, for the reasons a lock is none.
- **The scheduler is made as it is first asked for**, by the entry of an `async` `main` or by `Net.listen`, and its place is one of the words the program starts with, as those of `Env` are: a socket is opened and closed in plain code, where no task says whose it is.

## Requests to stop

`std.signals` is the effect `Signals`, and `tasks/requests.hype` what it is on each system.

- **`Signals.listen()` gives a must-close value, and while one is open a request to stop ends each wait on it and does nothing else.** `close` gives the system its own way back, so a second Ctrl-C ends a program that hangs as it cleans up.
  - Refused: a wait alone, as [Tokio's](https://docs.rs/tokio/latest/tokio/signal/fn.ctrl_c.html), which takes Ctrl-C for the rest of the run with no word.
- **A request is one thing on each system**: Ctrl-C, a service manager's, and the terminal closed. That is `SIGINT`, `SIGTERM` and `SIGHUP`, and on Windows Ctrl-C, Ctrl-Break and the window closed. How Windows asks a service to stop is another way, not covered.
- **A request stays made**: each `wait` on that value returns at once from then on, whoever asks and however often.
  - Refused: a wait that uses it up, as Tokio's, by which a server that took a connection at that moment waits for ever.
  - Cost: a prompt that takes many Ctrl-C opens a new value for each.
- **One that was ignored as the program started stays so**, as [`nohup`](https://pubs.opengroup.org/onlinepubs/9799919799/utilities/nohup.html) has it.
- **Linux has a handler that ends the wait of the poller, macOS tells of the signal in its `kqueue`, and Windows calls a function.** On macOS a handler that does nothing keeps the system from ending the program.
  - Refused: the signal ignored, which it then is in a child too.
- **No other call notices it, nor a signal whose handler a loaded library has**: the handlers have `SA_RESTART`, and a call that one without it cuts short is begun again, as [Go does](https://github.com/golang/go/issues/38033), with a wait for a child, which [never is by itself](https://man7.org/linux/man-pages/man7/signal.7.html). On Linux a child is started with the signals held back until it has the system's own way, as it runs in this program's memory.
- **After the window is closed Windows ends the program in 5 s, or as soon as the function it called returns**, so that never does, as [Go's](https://github.com/golang/go/blob/go1.24.0/src/runtime/os_windows.go).
- **Who waits for a request waits for the outside, as for a socket**, so it is no "every task waits".
  - Cost: tasks that wait for each other beside it are not told of.
