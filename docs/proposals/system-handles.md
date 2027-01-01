# Handles of the system

What the system opens for `std` is a type of its own, and no number. One that changes hands is `@must_close`, and one that ends where it was opened ends by itself. A handle of the GPU stays as it is.

## Why

A `File` has to be closed, and the number in it does not. So the compiler helps whoever uses `std`, and nobody who writes it. Every function of `library/` that opens a file, a socket, a handle of Windows or a GPU was read for this, and seven left something open: a folder, a watch, a device of the GPU. They are mended, each by an owner or by asking for the memory first, but nothing keeps the next one out.

They were of one kind: an error that has nothing to do with the handle leaves between the call that opened it and the value that owns it.

```
let number = Watches.start(heap, root, below)?
tree.ask("", .AllBelow)?.drop()             // no memory: the watch goes on, and nobody has its number
```

With the type, that is an error of the compiler:

```
let open = Watches.start(heap, root, below)?
tree.ask("", .AllBelow)?.drop()             // error: `open` is must-close, and is neither closed nor passed on here
```

## The types

**What an implementation of an effect gives out**, each beside its effect. The fields are exported, as a program may write an implementation of its own.

```
/// An open file, by a number of the `Fs` that opened it.
@must_close
export struct OpenFile { export number: i32 }

@must_close
export struct OpenSocket { export number: usize }       // of a `Net`
@must_close
export struct OpenWatch { export number: usize }        // of a `Watches`
@must_close
export struct OpenSignals { export number: usize }      // of a `Signals`
@must_close
export struct OpenScreen { export number: usize }       // of a `Screens`

/// A child, which `wait` ends. It is must-close with all its files closed too.
@must_close
export struct ChildFiles {
    export process: i64,
    export end: Option<OpenFile> = None,
    export output: Option<OpenFile> = None,
    export error: Option<OpenFile> = None,
    export rest: Option<Rest> = None,
}

export struct Bound { export socket: OpenSocket, export address: Address }      // no `Copy` any more
export struct Accepted { export socket: OpenSocket, export peer: Peer }         // nor this
```

An operation that opens gives the type, one that uses it borrows it, and one that ends it takes it:

```
export effect Fs {
    pub fn open(self: &Self, path: &Str, mode: OpenMode) -> Result<OpenFile, IoError>
    pub fn read(self: &Self, file: &OpenFile, into: &mut [u8]) -> Result<usize, IoError>
    pub fn close(self: &Self, file: OpenFile)
    …
}
```

`File`, `Stream`, `Listener`, `UdpSocket`, `Watch`, `StopRequest` and `Screen` hold theirs in place of the number. What a program calls stays as it is.

**What `std` has of the system, below the effects**

```
// platform/child.hype: neither is `Copy` any more
pub struct Pipe { export from: OpenFile, export to: OpenFile }

/// A program that runs: a number that has to be waited for, or on Windows a handle that has to be closed.
@must_close
pub struct Started { export process: i64, export end: Option<OpenFile> }

// net/calls.hype
/// A socket that the scheduler does not know yet.
@must_close
local struct RawSocket { number: usize }

// platform/windows.hype
/// A handle that `CloseHandle` ends, as of a file that is opened to be asked or removed.
pub struct OpenHandle { pub handle: isize }
impl Destroy for OpenHandle { … }
```

## Who owns what

```
File ── OpenFile ──────────── the system's file
Stream ── OpenSocket ── Source, of the scheduler ── the system's socket
Child ── ChildFiles ─┬─ process
                     └─ OpenFile, three at most
Removal, of `remove_all` ── Level, in a `Vec` ── OpenFolder ── the system's folder
Watch ── OpenWatch ── Watched, in the heap ─┬─ Source ── the file of inotify
                                            └─ or the handle of a folder, or a stream of events
```

A socket changes its type once, where the scheduler takes it:

```
calls.accept_from(…) -> Result<RawSocket, Failure>
socket.open(RawSocket, family) -> Result<OpenSocket, Failure>       // closes it where it fails
SystemNet.accept(…) -> Result<Accepted, NetError>
Listener.accept(…) -> Result<Stream, NetError>
…
Stream.close(self) -> Net.close(OpenSocket) -> socket.close(OpenSocket)
```

## Decisions

**The type**

- **What changes hands is `@must_close`.** What an effect gives out is closed by the implementation that gave it, and [a destructor can't ask an effect](../DESIGN.md#destructors). A `Pipe`, a `Started` and a `RawSocket` become such a value, and the compiler holds the step to it.
  - Refused: a destructor here too, as Rust's [`OwnedFd`](https://doc.rust-lang.org/std/os/fd/struct.OwnedFd.html) has. Each effect would then need a second type and a step that gives up the first. Forgotten, that step closes a number that by then may be another file's, and no error tells.
  - Cost: a failure closes by hand, `catch why { from.move().close(); fail why }`, as it does today.
- **What ends where it was opened has a destructor**: a folder that is listed or emptied, and a handle of Windows that is opened to ask one thing. Neither reaches an effect, so every `?` may leave, and no line closes it. `hype.tls` and `hype.window` have such types already.
  - `OpenFolder` is one, so `remove_tree` keeps its levels in a `Vec`, which ends them on every way out.
  - Refused: `@must_close` here too. No list holds such a value, so the levels would be numbers, and each call on a folder would make one of its number and take it apart again.
- **Each effect has a type of its own.** So a socket is not closed as a watch. Refused: one `Open<E>` for all, which says no more and reads worse.
- **Whoever can name the type can also take it apart and lose the number.** An implementation has to, and nobody else gets one, as the operations that open are not exported. Refused: [`@sealed`](../DESIGN.md#modules), by which no program could write an implementation of its own.

**Where a number stays**

- **What only uses a file below the effects takes its number**, `files.read(file.number, …)`, as the standard streams are read and written by the same functions and are never closed. An effect's operations borrow the type instead, which also keeps a file from being read after it is closed.
  - Refused: a borrowed number of its own, as Rust's [`BorrowedFd`](https://rust-lang.github.io/rfcs/3128-io-safety.html). It would hold the `unsafe` code of one package to a rule that nothing there was found to break.
- **A function of the system takes and gives numbers**, as an `extern` takes no other type. Whoever calls it to open something makes the type of the number at once, on the line that checks for a failure.
- **What keeps several sockets has their numbers**, as [no list holds a must-close value](../../library/std/src/tasks/AGENTS.md): the queue of a `World`, and the records of the scheduler, which each are closed by their number. Where a `Monitor` has the first connection of several, a [`Given`](../../library/std/src/given.hype) has its socket instead.
- **The file of a watch is a number until the scheduler has it**, which is the next call, and its one failure closes it. The watch asks for its own memory before, so nothing else can fail while the file is open.
- **What lives as long as the program is no handle**: the scheduler's queue, `/dev/null` in the place of a closed standard stream, a library that was loaded.

**The GPU**

- **`Buffer`, `Texture`, the pipelines, `RayMesh` and `RayScene` are not must-close.** The GPU may still use one as the program lets go of it, so its end is no call at a place in the program: it goes to the device, which ends it once the commands are done. They need no effect for that, and a program keeps them in lists. `Device` and `Swapchain` are must-close already.
- **The driver's `ImageHandle`, `ViewHandle` and the like stay `Copy`.** They are types already, so a view is not given for an image. Each has an owner, one of the values above, and is named by every command that is recorded. A must-close handle would make its owner must-close too.
  - What holds them to an owner is the order in which things are made: the owner first, then the handle straight into it, so the owner's end ends it.

**`hype.window`**

- **Each file it asks Linux for is a `File` of `linux/pipe.hype`**, which ends by itself: the layout of the keyboard and the memory of a picture are numbers now. The folder of gamepads has one like it.

## Left out

- **Objects of Objective-C, COM and Wayland**, which were not all read. The first two are counted, and `window` and `gpu` release them by hand at a hundred places in 20 files. An owned `Id` with a destructor would do for those what this does for files. It is a piece of work of its own.
- **Threads and their signals on Windows**, whose handles go through a word that is an address on the other systems. None was found left open.

## Plan

Each batch stands alone and passes the gate.

1. **`Fs` and `Processes`**, which share their files: `OpenFile`, `OpenHandle`, `ChildFiles`, `Pipe` and `Started`, with the implementations in `std`, in the compiler and in the cases. `make_anew`, which makes a file or a folder, takes a must-close type.
2. **`Net`**: `OpenSocket`, `RawSocket`, `Bound` and `Accepted`, in the system's and in the `World`'s.
3. **`Watches`, `Signals` and `Screens`**, and `File` in `window`.

With the last one, [the rule of the library](../../library/AGENTS.md) that an implementation's number keeps a reference to it no longer says that a file's number is a number to the compiler, and gains what is decided here of the two kinds of type, of lists and of numbers. The `File` that [the design](../DESIGN.md#destructors) shows holds an `OpenFile` too. What is decided of the GPU goes to [its notes](../../library/gpu/AGENTS.md).
