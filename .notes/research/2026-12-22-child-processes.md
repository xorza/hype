# Child processes and the standard input (2026-12-22)

Facts `run`, `test` and `fmt --stdin` of the compiler in Hype rest on. Each names its source; nothing here is a decision.

## What other languages give

- **Rust gives a `Child`**, which nobody waits for where it is dropped: it runs on, and once ended it stays a zombie
  ([`Child`](https://doc.rust-lang.org/std/process/struct.Child.html)). `output` runs one to its end and gives it an empty
  input ([`Command`](https://doc.rust-lang.org/std/process/struct.Command.html)).
- **Swift's `Subprocess.run` returns once the child has ended**, and gives a closure what there is to do meanwhile. A
  second function, `runDetached`, gives a process's number
  ([SF-0007](https://github.com/swiftlang/swift-foundation/blob/main/Proposals/0007-swift-subprocess.md)).
- **A child of the child may hold the pipe after the child's end.** Go then waits for it, for ever where `WaitDelay` is not
  set ([`os/exec`](https://pkg.go.dev/os/exec#Cmd.WaitDelay), [issue 23019](https://go.dev/issue/23019)).
- **A relative program with a folder for the child** is looked for in that folder by Go, and "ambiguous" in Rust, whose
  documentation asks for an absolute one.
- **Windows looks for a bare name in the current folder before `PATH`**
  ([`CreateProcessW`](https://learn.microsoft.com/en-us/windows/win32/api/processthreadsapi/nf-processthreadsapi-createprocessw)).
  Go refuses what is found so; Rust looks for the program itself.
- **A `.bat` file splits its arguments by rules of `cmd.exe`**, which no quoting is right for in every case
  ([CVE-2024-24576](https://blog.rust-lang.org/2024/04/09/cve-2024-24576/)).
- **`gofmt` with no path reads its standard input and writes to its standard output**
  ([gofmt](https://pkg.go.dev/cmd/gofmt)).

## What the systems have

- **Linux: `clone` with `CLONE_VM` and `CLONE_VFORK`** lends the child its parent's memory and stops the thread that
  asked until the child runs its program. [musl](https://github.com/kraj/musl/blob/master/src/process/posix_spawn.c) starts
  one so, on a stack of its own. `CLONE_PIDFD`, since 5.2, gives a file that `poll` finds readable once the child has ended
  ([`clone`](https://man7.org/linux/man-pages/man2/clone.2.html),
  [`pidfd_open`](https://man7.org/linux/man-pages/man2/pidfd_open.2.html)).
- **macOS: `posix_spawn`**, which closes every file but those named under `POSIX_SPAWN_CLOEXEC_DEFAULT`. Its action that
  changes the folder is `posix_spawn_file_actions_addchdir_np` since 10.15, and has the name without `_np` in the newest
  system alone ([`spawn.h`](https://github.com/apple-oss-distributions/xnu/blob/main/libsyscall/wrappers/spawn/spawn.h)).
  Rust starts a relative program with a folder another way, as that action may not find it
  ([`unix.rs`](https://github.com/rust-lang/rust/blob/master/library/std/src/sys/process/unix/unix.rs)). `kqueue` waits for
  pipes and for a child's end at once ([mirror of its page](https://keith.github.io/xcode-man-pages/kqueue.2.html)).
- **Windows: an anonymous pipe is read by one waiting call at a time**, with no asynchronous read
  ([pipes](https://learn.microsoft.com/en-us/windows/win32/ipc/anonymous-pipe-operations)). A named pipe has one, and Rust reads
  both outputs of a child on one thread so
  ([`child_pipe.rs`](https://github.com/rust-lang/rust/blob/master/library/std/src/sys/process/windows/child_pipe.rs)). A
  child gets the handles it is told alone by `PROC_THREAD_ATTRIBUTE_HANDLE_LIST`
  ([`UpdateProcThreadAttribute`](https://learn.microsoft.com/en-us/windows/win32/api/processthreadsapi/nf-processthreadsapi-updateprocthreadattribute)).
- **A read of no bytes waits until a pipe has some**, by Swift's
  [libdispatch](https://github.com/swiftlang/swift-corelibs-libdispatch/pull/501). Not in Microsoft's documents, and not tried.

## Tried in Hype, on Linux

A trial in a copy of the library, about 300 lines, on a high-end x86-64 laptop. macOS and Windows are not tried.

- Both outputs were read whole on one thread, 3 MB of one and then 2 MB of the other. A child whose own child kept the pipe
  for 2 s ended the reading after 1 ms. 64 children were started from `Threads.run` at once and each was read right.
- It was tried as one call with a closure and as a `@must_close` value with `read`, `wait` and `stop`. Both work. The
  value forgotten is an error, `must-close, and is neither closed nor passed on here`.
- A start and its wait, the mean of 200, by the memory the parent holds:

| memory held | lent, `CLONE_VM` | copied, as `fork` does |
|---|---|---|
| none | 0.31 ms | 0.55 ms |
| 100 MB | 0.32 ms | 1.9 ms |
| 400 MB | 0.33 ms | 4.6 ms |

- An executable for Linux that writes to a pipe nobody reads is ended by the system's signal, status 141 in a shell.

## Both compilers on this repository

The same machine, one run each: the 156 tests of the workspace take the compiler in Rust 3.0 s, its check 2.3 s. The check
takes the compiler in Hype 10.1 s, and building itself 10.4 s, so the tests should take it 11 to 13 s. An estimate.

## The repository's tests by the compiler in Hype

Built, on the same machine. The 167 tests take it 11.6 s as one workspace, and 11.3 s a member at a time side by side: the
driver 11.3 s, `codegen` 10.8 s, `sema` 10.2 s, each other 2.6 s or less. With every processor busy the same run takes 49 s,
its own processor time 52 s for 14. `cargo gate-self` takes 33 s without this test and 40 s with it.
