# Watching files

`watch.hype` tells a program what changed in a folder and below it, and [`examples/rerun`](../../../../examples/rerun/src/main.hype) runs a command by it. The facts are [here](../../../../docs/research/2026-12-26-sqlite-watch-folders-archives.md#file-watching).

- **A path was created, changed or removed**, as Parcel's watcher, chokidar and Deno say it.
  - Refused: the path alone, by which each program that cares asks the disk.
- **The kind comes from what the disk has, held to what was last told, and never from the system's event**, which says only where to look: `watch/tree.hype` keeps for each path its size, the time of its last change and the system's number for it. So the three systems give one answer, what was made and removed between two calls is not told, and what was removed and made again is `Changed`.
  - Refused: the events' own kinds, which macOS joins and Linux parts.
  - Cost: `start` looks at the whole tree, 4 µs a path here, and the watch holds some 150 bytes for each; and a write that leaves a file its size within one tick of the disk's clock, 2 s on a memory card, is not told.
- **What the system lost is found by looking at the root again**, as any folder that came, so a program has no such case to handle.
  - Refused: a case `All`, which each program has to answer and few would try.
  - Cost: that `next` takes as long as `start`.
- **A folder whose event says that it came is looked at whole**, known or not, as it may have been moved out, changed and moved back.
- **On Windows a folder tells of its files at once**, a fifteenth of what it takes to open each. It tells what was so before a file was opened that is written still, so one that seems to be another is opened.
- **A hint counts for the name as the disk writes it**, so on a disk that tells no case apart `a` renamed `A` is `Removed` and `Created`, as on another.
- **A rename is `Removed` and `Created`**, as Parcel's, since the two halves cannot always be paired. A folder that is moved in or out is told with all in it.
- **A folder is never `Changed`**: what is in it is told. A file in the place of a folder is.
- **A tree of 1,000,000 paths at most**, and more is `TooMany`, which on Linux is the limit of the system's watches too and names the settings.
- **`next` waits for 50 ms of quiet, and for 500 ms at most**, as [Parcel's](https://github.com/parcel-bundler/watcher/blob/master/src/Debounce.hh). A save is several events, and a build that starts at the first reads half of it. The 500 are no option until somebody needs one.
- **Start, then read**, in this order, or a change between the two is lost.
- **A tree is watched whole.** On Linux each folder is, and one that is made is watched first and then listed, so no file in it is missed.
- **The disk is asked on the threads of `Tasks.blocking`**, so a large tree holds up no other task, which is why `start` is `async`.
- **A file is watched by its folder**, so one that an editor moves into its place is told of, and one that goes may come back.
  - Refused: the file itself, as an editor's first save ends that.
- **The program names what is skipped**, as Linux takes a watch for each folder and has a limit. A skipped folder itself is told of.
  - Refused: to read `.gitignore`, a format and a meaning of its own.
- **Links are told of and not followed**, as a tree may lead back into itself; but the path that is given is followed, once, as it starts.
- **`Gone` once what was in the root was told as `Removed`**, and from then on.
  - Cost: on Windows a root that is moved elsewhere is `Gone` only as something in it changes.
- **`next` takes the watch as `&mut`**, so two do not wait at one, and nobody closes it meanwhile. One that was stopped or failed loses nothing.
- **Where the system tells nothing, `start` is an error, `NotTold`**: a network's file system, by its type on Linux and by its mark on macOS, and `/proc`.
  - Refused: silence; asking the disk over and over instead, which costs a machine without a word and which a program can do by `Clock` and `Fs.info`.
  - Cost: a FUSE file system over a network is not recognized.
- **It is in `std`**, as the sockets' `Poller` waits for it: `inotify` by `epoll`, `ReadDirectoryChangesW` by the completion port, FSEvents by a queue of `libdispatch` that calls a task.
  - Refused: a package with a thread of its own for each watch.
- **In a `World` it is a panic that says what to put in its place**, as `Signals` is.
- **Refused of the systems**: `fanotify`, which needs rights a program has not; `kqueue`, which takes an open file for each file.
