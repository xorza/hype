# hype.std

What asks the system for something. `terminal` and `watch` are part of it and no packages of their own, as each stands on `std.platform`, which exports nothing. What holds for each package of the library is [here](../AGENTS.md), and what asks for nothing in [`core`](../core/AGENTS.md).

## The heap

- **The heap is 64 such pools, each with a lock**, and a thread takes the one its stack's address says, so two seldom meet. A block goes back to the pool it came from, which the start of its run names, so a thread that frees what another asked for leaves nothing behind.
  - Refused: a pool a thread, with no lock, which needs what is a thread's own and grows for ever between one that asks and one that frees.
  - Cost: two atomic operations a call, in a program of one thread too, and a header in each run.
- **A pool cuts blocks up to 4 KiB from aligned 64 KiB runs**, as [mimalloc](https://www.microsoft.com/en-us/research/blog/mimalloc-a-high-performance-scalable-memory-allocator-for-the-modern-era/) groups blocks of one size. Mapping each 4 KiB block separately [costs four times as much space](../../docs/research/2026-12-25-heap-runs.md) on a system with 16 KiB pages.
- **Empty runs and free blocks over 4 KiB through 1 MiB share a limit of 4 MiB per pool**, counted in bytes asked of the system before page rounding. Any small size can reuse an empty run. Keeping every run retained a burst indefinitely, while [keeping one per size](../../docs/research/2026-12-25-heap-runs.md) brought back the cost of [repeated mapping](../../docs/research/2026-12-23-optimizing-backend.md).
- **On Linux a pool that asked for more than 2 MiB takes what follows from chunks of 4 MiB**, which start where the kernel can have one [large page](https://docs.kernel.org/admin-guide/mm/transhuge.html) under each half, as [TCMalloc](https://www.usenix.org/conference/osdi21/presentation/hunter) packs its spans. A build of the compiler takes [7% less time](../../docs/research/2026-12-29-backend-measured.md#pages-of-the-heap), half of it where large pages are off.
  - Cost: up to a chunk that is not used for each pool that has one, and 24% more memory at the peak of that build.
- **A program limits its heap by `Usage.limit_heap`, which counts the pages that the pools have of the system** and is looked at where one asks for more, so no allocation from a pool pays for it. By a limit, or where the system has no more, all pools give back what they keep, and the pages are asked for once more: 64 pools that keep 4 MiB each would else be refused what lies unused. Until then no pool keeps anything, or what one thread frees meanwhile [is in the way of another](../../docs/research/2026-12-31-failed-allocations.md#the-limit-of-the-heap-where-threads-ask-at-once).
  - Without one a program on Linux is seldom told that there is no memory: the system [grants more than it has](https://docs.kernel.org/mm/overcommit-accounting.html) and kills the process that touches it.
  - An operation of an effect, so a function that changes it for the whole program says so. A method of `Heap` could be called by any library that is given one.
  - Refused: to read the limit of the container at the start, as [.NET](https://devblogs.microsoft.com/dotnet/running-with-server-gc-in-a-small-container-scenario-part-1-hard-limit-for-the-gc-heap/) does, a file read by each program and a failure at a number that nobody wrote.
  - Cost: stacks, and what a library in C takes, are not in it.
- **The heap counts what it gives where the option `counts_heap` is set**, and in tests and benches, which `Usage.heap` tells: in each pool, under the lock that it holds anyway, and the most of its pages. It is off unless who builds sets it, so no other program pays the [0.3% of instructions](../../docs/research/2026-12-28-metrics.md) that it cost the compiler. The user's choice.
  - Refused: always, as Go has [`MemStats`](https://go.dev/src/runtime/mstats.go); the bytes in use and their most, an atomic operation that all threads share at each call.
  - Cost: `None` in a program that did not ask for it, and the most counts what lies unused in the pools.

## Threads and locks

- **A lock is the system's: a futex, `os_unfair_lock`, an `SRWLOCK`**, each in 8 bytes that are zero where nobody holds it.
  - Refused: `WaitOnAddress` on Windows, of another library than `kernel32.dll`; one lock of our own over a wait of each system, which macOS has in public since 14.4 alone.
- **A thread is started for each call that finds a processor free, and none waits for work.**
  - Refused: a pool of waiting threads, state for the program's life, with a wait of each system's, until a program measures a need, as a start takes little ([measured](../../docs/research/2026-12-22-threads-and-self-hosting.md)).
- **`Threads` has one operation, `run(count, job)`**, which calls `job` with each number below `count`.
- **The closures of one call may run one after another, in any order, so none may wait for another.** No more threads run than the machine has processors, and what finds none free runs on its caller, as in [rayon](https://docs.rs/rayon/latest/rayon/fn.join.html): `join` inside `join` stays bounded, and the interpreter, which has one thread, runs a program right.
  - Refused: a thread for each closure, as Rust's [`thread::scope`](https://doc.rust-lang.org/std/thread/fn.scope.html), where a parallel sort starts thousands.
  - Cost: a loop that serves for the program's life may keep its neighbour from running, and belongs to `Tasks`.
- **`Threads.join` and `Threads.each` take each closure and each item by a count of their own**, not by the number `Threads.run` calls with, so an implementation that calls twice with one number breaks nothing `unsafe` code relies on.
  - Cost: an atomic operation an item, and no say over which item a call has.
- **A thread's stack is 8 MiB**, as the first one's, so recursion reaches as deep in each, and `Threads.with_stack` alone has another size, for one closure that is waited for. On Linux the library maps it, with a page below it that no one may touch, and the system clears a word at the thread's end, as Zig does.
- **Where a program for Linux loads a library, its threads are the C library's**, by `platform/linked.hype`, as a bare one shares `errno` and the allocator's cache with the thread that started it, and crashes. They are `libpthread.so.0`'s, a name musl answers to, and which has them before glibc [2.34](https://sourceware.org/pipermail/libc-alpha/2021-August/129718.html) and is an empty file that leads to them after.
- **A full stack is told by where the fault is**: at most 64 KiB from the stack pointer, where a program has memory for as long as its stack has room. One rule serves the first thread, those of ours, and C's, on Linux and macOS alike. Windows has an exception for it.
  - Refused: the bounds of the page that guards each thread, as [Rust](https://doc.rust-lang.org/nightly/src/std/sys/pal/unix/stack_overflow/handler_signal.rs.html) has them, asked of each system by calls of its own and kept for each thread.

## How a program starts and panics

- **`runtime_start` opens `/dev/null` for each standard stream that is closed**, as [Go's `checkfds`](https://go.dev/src/runtime/fds_unix.go) and Rust do: the next file opened would have its number, and be printed into.
- **`runtime_start` ignores `SIGPIPE`, and a child is given the system's own way back**, as in [Rust](https://doc.rust-lang.org/beta/unstable-book/compiler-flags/on-broken-pipe.html) and [Python](https://docs.python.org/3/library/signal.html#note-on-sigpipe), so a pipe that nobody reads is an error as any other, on any system. An ignored signal stays so in the program a child becomes, which would then write on where nobody reads. The backend calls the function before `main`, so no write asks for it.
  - Refused: to end by it where the pipe is a standard stream, as [Go](https://pkg.go.dev/os/signal#hdr-SIGPIPE), by which `Out.write` never gives its error.
  - Cost: a program its parent has ignore the signal does not pass that on.
  - Cost: `program | head` ends with a panic's line.
- **It takes back an ignored `SIGCHLD`**, by which [the system forgets how a child ended](https://pubs.opengroup.org/onlinepubs/9799919799/functions/wait.html) and a wait has nothing to give.
  - Refused: to pass it on to the children, which would lose the ends of theirs.
- **A panic writes its thread's number into a word before it prints**, and a thread that finds another's there stops for good. A panic inside a panic's message finds its own.
- **A panic's message is written by the library in every executable**, by `runtime_panic`, which the compiler's `panic_text` calls. The line of a failed check, in a program that may have no library, is written by the backend, as bytes.
- **A panic's message is written the same way, from the stack**: the heap may be what ran out.
- **Windows is asked through `kernel32.dll`, for the network and a wait through `ws2_32.dll` and [`ntdll.dll`](src/net/AGENTS.md), for a [name in an open folder](src/fs/AGENTS.md#paths-on-windows) through that too, for its clock through what `kernelbase.dll` alone has, and for random numbers through `bcryptprimitives.dll`**, as [Rust's `std`](https://github.com/rust-lang/rust/pull/121337) does. The library splits the command line itself.
  - Refused: `CommandLineToArgvW`, which loads `shell32.dll` into every program that reads its arguments.

## Arguments and output

- **`Env.args()` gives a `Result` of a `&[&Str]` that lives as long as the program**, or the error that an argument is not UTF-8 or that there is no memory for the list.
- **`Env.var(name)` reads a variable of the environment**: `None` where it is not set, as no name that is empty or holds a `=` is, and an error for a value that is not UTF-8, or on Windows where there is no memory for the environment. A program sets none.
- **A program's arguments and environment are made UTF-8 on Windows at the first use of `Env`**, into the words the start of a program writes on the other systems, so `Env` is one code. Half a surrogate pair is the three bytes that are not UTF-8, which `ArgsError` and `VarError` then report, as in Rust's [WTF-8](https://simonsapin.github.io/wtf-8/).
- **`Env.var` ignores the case of a name on Windows**, as the system decides what a variable's name is and usually writes `Path`.
  - Refused: case that counts everywhere, by which `var("PATH")` finds nothing on most Windows machines.
- **`VarError` and `ArgsError` are types of their own**: neither is a failure of I/O.
- **`Out.print` takes any value with `Show`, hands on 512 bytes at a time and keeps nothing after it returns.**
  - Refused: a buffer kept between calls, global state to flush at every way a program ends.
- **`Out.print` ends the line, and panics where nothing can be printed; `Out.write` gives that error back, and `Out.print_error` goes on**: a result that is lost is no success, and of an error nobody is left to tell, so the status says the rest.
  - Refused: a panic of both, as Rust's `eprintln!`, by which a program that ends with a status of its own for an error ends with that of a panic.
- **`Out.write` takes bytes**, as Rust's `Write` and Go's `io.Writer` do, so an archive or a picture goes to a pipe; a text is `text.as_bytes()`.
  - Refused: an error of a console, as [Rust](https://doc.rust-lang.org/std/io/struct.Stdout.html) has, by which a program that prints a name of a file fails there alone.
- **A text goes to a Windows console through `WriteConsoleW` and anywhere else as its UTF-8 bytes**, as Rust's `std` does.
  - Refused: `SetConsoleOutputCP`, which changes the console for the programs after this one.
- **`lossy.shown` has one U+FFFD for as much of a character as is there, and one for each byte that none starts with**, which is how the [Encoding Standard](https://encoding.spec.whatwg.org/#utf-8-decoder) decodes, and so [Rust](https://doc.rust-lang.org/std/string/struct.String.html#method.from_utf8_lossy) and [Unicode's own advice](https://www.unicode.org/versions/latest/core-spec/chapter-3/#G66453). The user's choice.
  - Refused: one for each byte, which tells how many are wrong and is none of these.

## Time

- **What passes is an `i64` of nanoseconds**, `Instant` and `Duration` alike, as Go's [`Duration`](https://pkg.go.dev/time#Duration): 292 years.
  - Refused: Rust's unsigned pair, where `a - b` the wrong way round panics.
- **`Clock.now` counts no time in which the machine sleeps, on any system**, so a timeout measures time in which the program could run. The user's choice, where [Go](https://pkg.go.dev/time) and [Rust](https://doc.rust-lang.org/std/time/struct.Instant.html) leave it to the system.
  - Refused: to count it everywhere, by which every timer fires at waking.
  - Cost: a connection that ended while the machine slept is found out only once its time is up awake.
- **A moment of the world's clock is a `Time`, a type beside `Instant`**, by `Clock.time()`, as the one is set back and the other measures. It is seconds and nanoseconds apart, as Go's [`Time`](https://pkg.go.dev/time#Time) and Java's [`Instant`](https://docs.oracle.com/en/java/javase/21/docs/api/java.base/java/time/Instant.html).
  - Refused: an `i64` of nanoseconds, from 1677 to 2262, where Windows' own zero is of 1601 and a file may be of any year.
- **A `Date` is in UTC, and its text is RFC 3339's with a `Z`**, one text for each date, written and read.
  - Refused: time zones, whose table changes some times a year and is another on Windows; a text with an offset, `+02:00`, of which the date would not be the one written.

## The small encodings

The facts are [here](../../docs/research/2026-12-26-encodings-log-terminal.md).

- **They are in `std`**, as the compiler, the language server, `hype.tls` and `hype.http` all need one of them. As Go.
- **What is written is a `Show` over the bytes**, `hex.of(&digest)`. It goes into a line, a `String` or a file with one way to write it, and allocates nothing.
  - Refused: a function that gives a `String`, a second way.
- **One value has one text in base 64.** The `=` have to be there in `Standard` and may not be in `Url`, as tokens have it; bits that no byte has are 0; a space or a line end is an error.
  - Refused: to read it loosely, by which two texts that differ are [one value](https://eprint.iacr.org/2022/361).
- **Base 16 is read in either case**, as people paste both. Two texts of one value are then possible, and a program that compares does so by the bytes.
- **`percent.of` leaves letters, digits and `-._~`, and by `Keep.Slashes` the `/` too**, with capitals after the `%`, as [RFC 3986](https://www.rfc-editor.org/rfc/rfc3986#section-2.3).
  - Refused: the eight sets of the URL Standard, one for each place, of which the wrong one is easily picked: what is escaped too much is still read right.
- **A `+` is a `+`.** That it is a space holds in what a form sends alone, which waits for a program.
- **`Uuid.by_time` is the one for the key of a row**, with 12 bits of the time below the millisecond, so those of one thread come in order as far as the clock tells them apart. Nothing is kept between two calls. **`by_chance` is for an id that shall not tell when it was made.** Neither is a secret, as [the RFC](https://www.rfc-editor.org/rfc/rfc9562#section-8) has it: a token is made by `Random.fill`.
- **No name `Uuid.new`**, by which nobody chooses. Versions 1, 3, 5, 6 and 8 are read and shown, as any 16 bytes are, and not made.
- **A UUID is read with its hyphens, in either case, and in no other form.**
  - Refused: braces and `urn:uuid:`, as [Go's package](https://pkg.go.dev/github.com/google/uuid) reads.
- **`hype.tls` keeps its base 64**, translated and held to its source, which reads keys and looks nothing up by them.
- **Left out until a program needs one**: base 32 and 58, a text written or read as it comes, vector code.

## Grids

- **A `Grid` is for sizes that are known only as the program runs**, where `Array<T, (2, 3)>` has them in its type. It is in `std`, as it asks for nothing and few programs need it, by [`DESIGN.md`](../../docs/DESIGN.md#packages), "`core` is small".
- **A view has a step for each axis**, so a row, a column, a part and a transposed grid are views and copy nothing, as [`mdspan`](https://en.cppreference.com/w/cpp/container/mdspan) and [`ndarray`](https://docs.rs/ndarray/latest/ndarray/struct.ArrayBase.html).
- **What makes a view of another takes it by value**, so calls follow one another: `g.view().transposed().row(1)`. A `GridViewMut` is given away by it, or lent by its `view_mut()`, so no two that may be changed are there at a time.
  - Refused, until a program needs it: several at once, whose slices overlap where they are columns. Rows for several threads are cut from `as_mut_slice()`.
- **An array becomes a view by `GridView.of_rows`**, which takes a slice of arrays, so it takes a `Vec` of them too.
  - Refused: a trait with a `view()` that arrays and `Grid` have, by which each use of it takes a `use`.
- **Each index is checked against its own size**, so an `x` past the row is a panic and not the next row.
- **A grid whose sizes are of more values than a `usize` counts is an `OutOfMemory`**, and the sizes other than 0 are counted also where one is 0, so no step is past it.
- **An index of two and of three dimensions is written out, and a loop takes the others**, which made it three times as slow. By a view it is as fast as a place computed by hand, and by a `&Grid` a sixth slower than by hand in what is lent the same way. So a hot loop takes the view.
- **A view with one dimension less is a function for each rank**, as a type cannot say `RANK - 1`.
  - Refused, until a program needs it: arithmetic on a parameter in a type, by which two types are one only where two formulas are.
- **It has no arithmetic.** `hype.linear` has matrices, and a grid holds any type.

## Benches

- **`bench.move().run_on(make, job)` makes an input for each call, and gives it as a `&mut`.** Neither making nor ending one is timed. As [Divan](https://docs.rs/divan/latest/divan/struct.Bencher.html)'s.
  - Refused: a clock that is stopped and started, as Go's, two readings a call.
- **`hidden(x)` is `x`, of which the compiler knows nothing**, so a call with a constant is not computed beforehand. It serves benches alone: no safety may rest on it, as with Rust's [`black_box`](https://doc.rust-lang.org/std/hint/fn.black_box.html).
