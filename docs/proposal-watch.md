# Watching files

`std.watch`: a program is told what changed in a folder and below it. The facts are [here](research/2026-12-26-sqlite-watch-folders-archives.md#file-watching).

## Why

A server that builds a page anew, a game that loads a picture again, a language server and `hype test` run at each save all need it. The three systems tell different things in different orders, and each may lose some.

## What it looks like

```
let watch = Watch.start(heap, "src", WatchOptions(skip: &[".git", "build"])).await()?
defer watch.close()
build_all()
loop {
    for change in &watch.next(heap).await()? {
        match change.kind {
            .Created, .Changed => build(change.path.as_str()),
            .Removed => forget(change.path.as_str()),
        }
    }
}
```

## The library

```
export struct WatchOptions {
    /// Folders of these names are not looked into, however deep.
    export skip: &[&Str] = &[],
    /// How long nothing has to change before `next` tells of what did.
    export quiet: Duration = Duration.from_ms(50),
}
@must_close
export struct Watch { number: usize, watches: &dyn Watches }
impl Watch {
    /// Watches a file, or a folder and all below it. What changes from here on is told.
    export async fn start(heap: Heap, path: &Str, options: WatchOptions) -> Result[Watch, WatchError] from Watches uses Watches
    /// Waits until something is another than it was last told, and gives each path once, in order.
    export async fn next(self: &mut Self, heap: Heap) -> Result[Vec[Change], WatchError] uses Watches
    export fn close(self: Self) uses Watches
}
export struct Change { export path: String, export kind: ChangeKind }
export enum ChangeKind { Created, Changed, Removed }
export enum WatchError { Stopped, NotFound, Gone, TooMany, NotTold, Io(IoError) }
export effect Watches { … }     // private operations by a number, as `Signals`
```

## Decided

- **A path was created, changed or removed**, as Parcel's watcher, chokidar and Deno say it. Refused: the path alone, by which each program that cares asks the disk.
- **The kind comes from what the disk has, held to what was last told, and never from the system's event**, which says only where to look. The watch keeps for each path its size, the time of its last change and the system's number for it. So the three systems give one answer, and there is no guess: what was made and removed
  between two calls is not told, and what was removed and made again is `Changed`. Refused: the events' own kinds, which macOS joins and Linux parts. Cost: `start` lists the whole tree on every system, and the watch holds some 100 bytes for each path.
- **Events that the system lost are found by listing the tree again**, so a program has no such case to handle. Refused: a case `All`, which each program has to answer and few would try. Cost: that `next` takes as long as `start`.
- **A rename is `Removed` and `Created`**, as Parcel's, since the two halves cannot always be paired. A folder that is moved in or out is told with all in it.
- **A folder is never `Changed`**: what is in it is told.
- **A tree of 1,000,000 paths at most**, and more is `TooMany`.
- **`next` waits for 50 ms of quiet, and for 500 ms at most**, as Parcel's. A save is several events, and a build that starts at the first reads half of it. The 500 are no option until somebody needs one.
- **Start, then read**, in this order, or a change between the two is lost. The documentation shows it so.
- **A tree is watched whole.** On Linux each folder is, and one that is made is watched first and then listed, so no file in it is missed.
- **The disk is asked on the threads of `Tasks.blocking`**, so a large tree holds up no other task, which is why `start` is `async`.
- **A file is watched by its folder**, so one that an editor moves into its place is told of. Refused: the file itself, as an editor's first save ends that.
- **The program names what is skipped**, as Linux takes a watch for each folder and has a limit. Refused: to read `.gitignore`, a format and a meaning of its own.
- **Links are told of and not followed**, as a tree may lead back into itself.
- **Where the system tells nothing, `start` is an error, `NotTold`**: on Linux and macOS a network's file system, by its type. Refused: silence; asking the disk over and over instead, which costs a machine without a word and which a program can do by `Clock` and `Fs.info`. Cost: a FUSE file system
  over a network is not recognized.
- **`TooMany` is the limit of the system's watches**, and its text names the setting on Linux.
- **It is in `std`**, as the sockets' `Poller` waits for it: inotify by `epoll`, `ReadDirectoryChangesW` by the completion port, FSEvents by a queue of `libdispatch` that calls a task. Refused: a package with a thread of its own for each watch.
- **In a `World` it is a panic that says what to put in its place**, as `Signals` is.
- **Refused of the systems**: `fanotify`, which needs rights a program has not; `kqueue`, which takes an open file for each file.

## The plan

1. **`Watches` and what is the same on each system**: the list of paths, its bound, the quiet, `close` during `next`. Tests by a fake that is told events, a `World`'s clock and a list of files that is set: each kind; made and removed between two calls; removed and made again; an event for what did not change, which is not told; 2 within 49 ms; a stream of them cut at 500 ms; events that were lost.
2. **Linux.** Tests on files: a write, a move over a file, a tree of three levels made at once, a folder moved in and out, one that is skipped, the watched folder removed, a queue that overflows.
3. **Windows**, and 4. **macOS**, by the same tests in CI. FSEvents gives real paths, `/private/tmp` for `/tmp`, which are told as below the path that was given.
5. **`examples/server` or a new example** that builds at each save.
