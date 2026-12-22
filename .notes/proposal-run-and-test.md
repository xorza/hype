# `run`, `test` and `fmt --stdin` in the compiler in Hype

The library starts a child process and reads the standard input. With them the compiler in Hype gets its last commands and is
`hype`; the one in Rust loses `run` and `test`. Facts and measurements are in
[`research/`](research/2026-12-22-child-processes.md).

```
use std.process.{Child, ChildRead, Command, Ended, Processes, Streams}

let command = Command(program: "build/game", args: &["--fast"], folder: None, streams: Streams.Read)
mut child = Child.start(&command)?
loop {
    match child.read(&mut room, until)? {
        ChildRead.Output(count) => out.append(&room[0..count]),
        ChildRead.Error(count) => err.append(&room[0..count]),
        ChildRead.Late => until = None,
        ChildRead.Ended => break,
    }
}
let ended = child.wait()
```

`DESIGN.md` has settled that both are plain calls, not `async`. The user has settled the four decisions marked so.

## Decisions: the child process

- **A program is started as a `Child`** (settled), as in [Rust](https://doc.rust-lang.org/std/process/struct.Child.html), Go and Zig, so
  one may serve in the background. Refused: one call that ends with the child, as Swift's `Subprocess.run`; events of
  several children in one loop, beside the one `Tasks` is to have. Cost: several children at once are read by a thread each.
- **`Child` is `@must_close`, ended by `wait` or `stop`**, so one that is forgotten does not compile, where Rust's runs on and
  stays a zombie. `stop` kills it at once and waits; asking it to end waits for its first user. Cost: a program that panics
  leaves its children running.
- **`read` gives the next piece of either output**, so one thread reads both and no closure of `Threads` waits for another.
  Refused: a file for each output, where reading one to its end leaves the other's pipe full.
- **`wait` reads what is left and drops it**, so a child whose output nobody asked for ends too. Refused: Rust's, which waits for ever
  for a child that waits for its reader.
- **The outputs end when the child does** (settled), after all the child itself wrote. Refused: once each pipe is closed, as Go and Rust
  do, where a program the child left behind [holds the reader for ever](https://go.dev/issue/23019). Cost: what such a program
  writes later is not heard.
- **`read` takes an `Instant` it returns by, `Late`**, so a loop need not work out what is left of the time. By it `test` names a slow
  test. Refused: a `Duration`, which starts again with each piece.
- **`Clock.now` takes `&Self`**, as a thread's closure uses the shared effects alone, and a worker of `test` asks the time. Cost: a clock
  made for a test counts in an `Atomic`.
- **`Streams` is `Shared` or `Read`**: this program's three streams, or an empty input and both outputs read. Refused: each stream chosen
  by itself, and writing to a child's input, until a program needs one.
- **The effect `Processes` names a child by plain numbers, and `Child` is a struct over them**, as `File` is over `Fs`. A wrong number is an
  error and nothing `unsafe`. Its operations take `&Self`, so threads share it.
- **`program` is a path, from this program's folder**, whatever `folder` the child gets. Refused: a bare name looked for in `PATH`
  by the same field, which Windows looks for in the current folder first. A function that finds one comes with `git`, as Go's
  [`LookPath`](https://pkg.go.dev/os/exec#LookPath).
- **`Ended` is `Exited(status)`, a `u32`, or `Killed(signal)`**, which Windows never gives: a crash there is a status. `start` gives an
  `IoError` where nothing ran.
- **A `.bat` or `.cmd` is an `InvalidPath`**: `cmd.exe` splits arguments by
  [rules no quoting meets](https://blog.rust-lang.org/2024/04/09/cve-2024-24576/). Refused: quoting that is right most of the time.
- **The child gets the files it is told and no other**, on each system, whatever other threads open meanwhile.
- **Linux lends the child its memory until its program starts**, on a stack of its own, as musl does: 0.3 ms whatever the parent holds,
  where a copy takes 4.6 ms at 400 MB. It takes an intrinsic in both compilers, `clone_child`, beside `clone`. Refused:
  `clone` with a stack shared by both, which an optimizing backend may break; the thread's entry, which then carries the
  child's code into every program with threads.
- **macOS is asked by `posix_spawn` and `kqueue`, Windows by `CreateProcessW` and named pipes read asynchronously**, all in
  `kernel32.dll`. A `read` on Windows waits by a read of no bytes, which takes nothing where it is called off, so no state lives
  between two calls. Refused: `NtCreateNamedPipeFile`, by which Rust needs no name, of a second library.
- **`hype interpret` starts no child**, and says so. Refused: answers for three systems' calls, in a compiler that is to stay
  small. The tests are the library's `@test`s, which start their own executable, and the driver's.

## Decisions: the standard input

- **It is an effect of its own, `In`** (settled), of one operation, `read`, as `Fs.read`; `read_text(heap)` over it reads to the end. Refused: file 0
  of `Fs`, by which a function that asks a person reads as one that opens files; a part of `Out`, whose every implementation
  would answer it. A line at a time waits for its first user, as it takes a buffer kept between calls.
- **A `read` is given 4 bytes or more**, and less is a panic on each system. A Windows console gives characters, not bytes, and what
  did not fit would have to be kept with no owner. Refused: the console's bytes in its code page, which lose characters.

## Decisions: the commands

- **`run` and `test` do what they do in the compiler in Rust**, texts and statuses alike, but for these:
  - **`--jobs` says at most how many tests run at once, and never more than the machine has processors**, as a test takes one
    of `Threads`' threads. Cost: tests that mostly wait gain nothing from a larger number.
  - **What ended a test is told in the library's words**, `signal 11`.
  - **An argument that is not UTF-8 is an error**, as `Env.args` has it, where the one in Rust hands it on.
- **`run` waits for its program.** Refused: becoming it, as Cargo does on Linux and macOS, which Windows has nothing for.
- **`fmt --stdin` writes the text in the one style to the standard output**, as [gofmt](https://pkg.go.dev/cmd/gofmt). A text with an error
  writes nothing there, its errors name `<stdin>`, and the status is 1. It goes with no folder and no `--check`.
- **It tells a manifest from a module by what parses.** A text of comments alone is both, and is written alike. Where neither
  parses, the errors are of the one that got further, a module's where they are even. Refused: an option for it, or a file's
  name, which an editor would have to pass.

## Decisions: which one is `hype`

- **`executable = "hype"` in a manifest names the package's executable** (settled), as
  [Cargo's `[[bin]]`](https://doc.rust-lang.org/cargo/reference/cargo-targets.html#the-name-field) has a `name`; without it, it is the package's part of
  `name`, as now. The package stays `hype.compiler`. Refused: `hype.hype`, a name that says little.
- **Its value is written as a part of a package's name is**, so it holds no `.` and no path, and never meets the executable of the
  tests, which stays `<package>.test`.
- **In a package with no `fn main` it is an error**, as it names nothing. Refused: no word of it, where `main.hype` is misspelled.
- **The one in Rust builds `bootstrap`**, so no two programs are called `hype`: `cargo run --bin bootstrap -- build
  compiler/hype/driver`.
- **`run` and `test` leave it with `RunError`, their options and the report**, about 700 lines. What an executable of tests starts
  at stays in its check: `check --dump mir` prints it, and holds the one in Hype to it.
- **The gate runs the repository's tests by the compiler in Hype**, in `gate-self`, and an executable of a case by itself, not
  through `run`. The tests of `run` and `test` themselves move to `gate-self`. Cost: some 12 s for 3, beside tests that take
  23 s.

## Decisions while it is built

- **`wait` and `stop` give a `Result`**: where this program was started with its children's ends ignored, the system keeps no
  status, and [`wait4`](https://man7.org/linux/man-pages/man2/wait4.2.html) says so. Refused: a status made up. Rust's, Go's and Zig's
  `wait` may fail too.
- **What is left of the outputs is counted as the child ends**, and no more is read, so a program it left behind that never stops
  writing holds nobody. Refused: reading until the pipes are empty for a moment.
- **`Late` goes before anything there is to read**, so a child that prints without a pause is late as well.
- **Linux 5.9 is the oldest a child is started on**, which has
  [`close_range`](https://man7.org/linux/man-pages/man2/close_range.2.html): it closes the files this program was itself started with.
  Refused: leaving those open with no word, as Rust and Go do.
- **An argument that holds a zero byte is an `IoError.InvalidArgument`.**
- **Windows waits for two pipes by a read of no bytes from each**, as planned: it waits, and takes nothing, on Windows 11. What is
  there is asked of [`PeekNamedPipe`](https://learn.microsoft.com/en-us/windows/win32/api/namedpipeapi/nf-namedpipeapi-peeknamedpipe) before
  and after, as a program may write no bytes, which ends such a read too.
- **Windows adds no `.exe` to a program's path**, as Rust does: a path is a file's on every system. Cost: who names a program for
  every system adds it.
- **macOS says that a child ended by a `kqueue` that is asked by `poll`** beside the two pipes, so it is one wait with Linux's. A child
  that ended before it was asked for is not found, and the queue is then made readable by hand.

## Plan

- [ ] **4. `run` and `test`** in the driver: the report and its unit tests, then the tests of the command line, asked of both
  compilers while both have them. About 700 lines.
- [ ] **5. `executable` in the manifest**, in both compilers, with a case of each error. About 200 lines.
- [ ] **6. It is `hype`**: the two names, the gate's use of them, `README.md`, each `AGENTS.md`, `ARCHITECTURE.md` and the documents of the
  repository.
- [ ] **7. `run` and `test` leave the compiler in Rust**, and their tests go over to the other. The time of `gate-self` is measured
  before and after; past what it takes now, the tests run a member at a time, side by side.
- [ ] **8. The documents**: `DESIGN.md` gets the rules of the child, of the input and of `executable`, less its open point, `--jobs` and
  the examples of `Clock`; `library/AGENTS.md` how each system is asked. This proposal is deleted.

Done when `hype test`, built by `bootstrap`, passes this repository's tests on the four systems of CI, and
`bootstrap run` is no command.

## Risks

- **The code for macOS and Windows runs in CI alone**, unless a machine of each is lent for steps 1 to 3.
- **A thread that starts a child stops until the child's program has begun**, on Linux. The other threads go on.
