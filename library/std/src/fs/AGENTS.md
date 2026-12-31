# Files

`fs.hype` beside this folder is the effect `Fs`, `temp.hype` has `TempFolder`, and `folder.hype` says where a program's settings, data, state and cache lie.

## Opening

- **`Fs` names an open file by a number, and `File` is a struct over it and the `Fs` that gave it.** The operations that take the number are private, so `File` alone calls them.
  - Refused: an effect that gives a `File`, which only the library could implement, or whose exported field lets any code end a file unclosed.
- **`Fs.read_all`, `Fs.read_text` and `Fs.write_all` take a path**, as in [Go](https://pkg.go.dev/os#ReadFile), Rust and Python. `write_all` writes where the file lies, as each of those, and `Fs.replace` is for one that is to be whole at every moment.
- **`File.close` gives no error**, so `defer f.close()` stands alone, as Rust's `File` ignores it too.
- **An operation that may fail returns an `IoError`, `Out.write` too**, or a full disk goes unseen. Its cases are the same on every system, and `Other(code)` holds the system's own number: Windows gives one for a path below a file and one below no folder, so there the library asks again.
- **`Fs.info(path)` gives the kind, the size and the time of the last change by one question to the system**, of what a link leads to.
  - Refused: a function for each, as `is_folder`, between which the file may change.
- **`Fs.info` is of what a link leads to and `Fs.info_itself` of the link**, as [Go's](https://pkg.go.dev/os#Lstat) `Stat` and `Lstat`, so `Link` is a kind that only the second gives, and `Fs.list`.
- **`Fs.list` gives the kind beside each name**, as Go's [`ReadDir`](https://pkg.go.dev/os#ReadDir), since each system tells it with the names, and a program that walks a tree asks the disk once for a folder and not once more for all that it holds. Where a disk does not tell, the library asks for it.
- **What is read as a link and is none is `NotALink`**, on every system, where each has a number of its own.
- **`File.flush` returns once the disk keeps the file**, as Go's and Rust's do, which on macOS takes `F_FULLFSYNC`, as `fsync` there leaves it in the disk's own memory. Within `std` a file that takes another's place asks for the order alone, `Flushed.Ordered`.
  - Cost: the name of a new file may still be lost with the power on Linux and macOS, where a folder would be flushed for it.
- **`Fs.list` gives a `Result` for each entry**, those with a text for a name in order, which each system has its own way of, and then an error with U+FFFD in it for each that is no UTF-8. So one such name hides no other, and none goes by untold, as with [camino's](https://docs.rs/camino/latest/camino/struct.Utf8Path.html#method.read_dir_utf8) `read_dir_utf8`.
  - Refused: the whole listing as the error, by which one file loses a folder of certificates; a type for any name, as Rust's [`OsString`](https://doc.rust-lang.org/std/ffi/struct.OsString.html), which every path would be.
  - Cost: no program opens such a file, and each caller says what it does about one.
- **A folder opened to be read is `IsAFolder`**, on every system.
  - Refused: what each does, as Linux and macOS open it and fail the first read.
- **A move to another disk is `OtherDisk`, and what another program holds is `InUse`**, so a program can copy, or try again, on every system by one word.
- **A file of Windows that is written from its start is opened and then cut**, [as Rust does](https://github.com/rust-lang/rust/issues/115745), since the system makes none anew that is hidden.
- **A file is made one a program is run from as it is opened**, by `OpenMode.WriteProgram`, as Windows has no such mark.
- **A mode both new and of a program, `OpenMode.WriteNewProgram`, beside `WriteNew` and `WriteProgram`.**
  - Refused: a permission set on a file that is there, which Windows has none of.
- **A file may be run as a program where the system says so, `Fs.is_program`**, by which `find_program` passes over the others as a shell does.
- **`Fs.make_link(path, to)` makes a link, its own path first as in every operation, and `File.set_modified(time)` sets the time by the open file**, as [Rust's](https://doc.rust-lang.org/std/fs/struct.File.html#method.set_modified) does. On Windows the folder that a link leads to is to be there first, as [Go's](https://pkg.go.dev/os#Symlink) has it, and the account may lack the right, which is `NoPermission`.
  - Refused: the time by a path, which another program can have turned into a link by then; a function for a link to a file and another for one to a folder, as [Rust has for Windows](https://doc.rust-lang.org/std/os/windows/fs/fn.symlink_dir.html), by which a program is of one system.
- **What asks files of another implementation is counted by one around it, `CountedFs`**, which stands in `std` as the operations that take a file's number are seen by `std` alone.

## Moving and removing

- **`Fs.rename` puts a file in the place of a file, and nothing in that of a folder**, on every system.
  - Refused: what each system does, as POSIX [replaces an empty folder](https://pubs.opengroup.org/onlinepubs/9799919799/functions/rename.html) and Windows does not.
- **It moves first and asks after a refusal, and a link is a file, whatever it leads to.**
  - Refused: a check before the move, which is old when the move comes.
  - Cost: on Windows a link to a folder is taken away before a file comes in its place, as the system does not do the two at once.
- **What is only to be read is moved over and taken away on Windows too**, as on the other systems the rights of its folder alone say so: the system is told to pass over the mark, and a disk that knows no such way has it taken off first and put back.
  - Refused: to take it off on every disk, by which the file's other names lose it.
- **`Fs.remove_all` is an operation, and the walk goes by open folders and follows no link**, as Rust's does since [CVE-2022-21658](https://blog.rust-lang.org/2022/01/20/cve-2022-21658.html) and [Go's](https://github.com/golang/go/blob/go1.25.0/src/os/removeall_at.go).
  - Refused: a function beside `Fs`, which would name each file by a path that another program may lead elsewhere.
- **What may be taken away goes, whatever else stays**, and the first error is given, as Go's `RemoveAll` has it.
- **It holds 32 folders open at most, and reaches one that was closed again from the top.**
  - Refused: one for each level, which ends at the limit of open files, 256 by default on macOS.
- **A folder that is not empty once its names are gone is listed again, 16 times at most and only while something went**, as a system may pass over names of a folder that changes under the reader ([Go issue 20841](https://github.com/golang/go/issues/20841)).

## Paths on Windows

- **A path of any length goes to Windows, which a program sees nothing of**: one that is long, or relative and so perhaps long, is made whole by `GetFullPathNameW`, and is marked by a `\\?\` from 248 units on, [as Rust does](https://github.com/rust-lang/rust/blob/1.84.0/library/std/src/sys/path/windows.rs), in the one place that makes a path UTF-16.
  - Refused: the bit in the process's own block that Go sets, which nobody documents; the manifest's `longPathAware`, which works only where the machine's owner has set the registry too; the mark on every path, after which `/` and `..` mean something else.
- **On Windows a name in an open folder is opened by `NtOpenFile` from the folder's handle on**, as [Rust](https://github.com/rust-lang/rust/blob/1.84.0/library/std/src/sys/pal/windows/fs.rs) and Go have it, so it is the one in that folder wherever that is moved to, and a tree may be deeper than a path is long.
- **An open file's number on Windows is its handle's low 32 bits**, which is the [whole handle](https://learn.microsoft.com/en-us/windows/win32/winprog64/interprocess-communication). 1 and 2 stay the standard streams: a handle is a multiple of 4.

## Temporary folders, and files that are replaced whole

`temp.hype` has `TempFolder`, and `fs.hype` has `Fs.replace`. The facts are [here](../../../../docs/research/2026-12-26-sqlite-watch-folders-archives.md#temporary-files).

- **A folder is the one temporary thing**, and a file is a file in it. The folder is its owner's alone, so names inside need not be hard to guess and another program can be handed them.
  - Refused: a temporary file of its own, as each library has too, by which there are two types, four questions of who removes it, and a path in a folder that all users share.
- **It is made for its owner alone, by a name with 80 bits of `Random`**, and a name that is taken is passed over, 100 times at most. A `Random` that can be guessed costs nothing but tries, as a folder that is there is never taken for ours: so the compiler, whose bootstrap has no `Random` of the system's, goes by a `SeededRandom` of the clock.
- **`close` removes all of it and gives no error**, as `File.close`, so `defer` stands alone.
  - Cost: on Windows a file that another program holds stays, unseen.
- **A panic or a kill leaves it there**, as nothing is unwound. The system's cleaner takes it days later.
  - Refused: a list of what to remove, kept for a signal, which is global state and helps against no kill.
- **`TMPDIR`, then `/tmp`**, where it is a path from the root; on macOS the user's own folder where the variable is missing; on Windows what `GetTempPathW` gives, which reads variables of its own.
  - Refused: [`GetTempPath2W`](https://learn.microsoft.com/en-us/windows/win32/api/fileapi/nf-fileapi-gettemppath2w), which keeps a service out of a folder that others write to and which not every Windows 10 has: ours is safe there by its rights and its name.
- **On Windows its rights are the owner's, the system's and an administrator's**, as [Python's](https://docs.python.org/3/library/os.html#os.mkdir) of the mode `0o700`. What is moved out of it keeps them, as a file there has the rights it was made with, so the compiler builds an executable in a folder of its own.
- **`replace` takes a closure**, and whether it gives an error says whether the file is replaced.
  - Refused: a `NewFile` with `commit` and `close`, of which a `defer` can call only the one that throws the work away.
- **It flushes the file before the move.** That is 0.7 ms here against 0.03, and without it a power cut may leave an empty file. On macOS it asks for a barrier, `F_BARRIERFSYNC`, as the order alone matters.
  - Refused: to flush the folder too, by which the *new* file is certain to be there: a database's need.
- **The new file is of the old one's owner and group and is read, written and run by whom that was, and a link stays a link**: what it leads to is replaced. So a script stays one that can be run, and settings that are linked from elsewhere stay linked. On Windows the new file has the rights of its folder and is hidden where the old one was, and other names of the old file keep the old text on every system.
- **A file whose owner and group the new one may not be given is not replaced**, which is `NoPermission`, so nobody else comes to read it and nothing is lost with no word. The user's choice.
  - Refused: to keep what may be kept, by which the old group loses its access and no error says so; to write into the old file, as [Vim](https://vimhelp.org/options.txt.html#%27backupcopy%27) may, which is not at once.
  - Cost: a file that another user owns is not replaced, though it and its folder may be written.
- **One that the program may not write is not replaced**, though its folder may be written, so a file that a person marked to be read alone stays, as with `OpenMode.Write`. What is no file is `AlreadyExists`, as in `rename`, or a link to `/dev/null` would cost the device; and a link to nothing is `NotFound`.
  - Refused: to replace it, as Go's [`renameio`](https://pkg.go.dev/github.com/google/renameio/v2) does.
- **A file that is about to go is none**, though Windows says that there is no right to it. `RtlGetLastNtStatus` tells the two apart, as [LLVM](https://github.com/llvm/llvm-project/blob/main/llvm/lib/Support/ErrorHandling.cpp) asks it.
- **What is in the way for a moment alone is waited for, up to 50 ms**: a file that is about to go where its name is to be taken, and one that another program holds, as one that looks for viruses does, where it is to be moved or removed.
- **`Fs.real_path` opens the file again where the path that the system tells does not lead to it.** Linux and Windows are asked by an open file, and one that was replaced meanwhile is said to be at `a (deleted)` or in a folder of the disk's own.
- **Left out**: a file with no name, `O_TMPFILE`, which is of use once a file is read back from a place in it; a buffer that moves to the disk when it grows.

## The folders of a program

`folder.hype` says where a program's settings, data, state and cache lie. The facts are [here](../../../../docs/research/2026-12-26-sqlite-watch-folders-archives.md#a-programs-folders).

- **An enum with one function**, as the four are a closed set and are asked one way.
  - Refused: a struct with all four paths, which fails for a variable that the program does not need.
- **macOS has Apple's places**, as Go's [`UserConfigDir`](https://pkg.go.dev/os#UserConfigDir) and Rust's [`directories`](https://docs.rs/directories/latest/directories/struct.ProjectDirs.html) have, so an app with windows is where a person and a backup look for it, and the cache is in none of the backups. The user's choice.
  - Refused: Linux' places there too, as uv and `etcetera` have them; a word by which each program picks.
  - Cost: who works in a terminal finds settings further away than in `~/.config`.
- **The XDG variables count on Linux alone.**
  - Refused: to take them on a Mac where they are set, as [`platformdirs`](https://platformdirs.readthedocs.io/en/latest/api.html) does, by which a program finds its settings or does not by how it was started: one that is opened from the Dock has none of a shell's variables.
- **Where a system has one place for several, each has a folder of its own below the program's**, or a file of the settings and one of the data could have one name. On Windows `Config` alone may follow the person to another machine.
- **A path that is not absolute counts as not set**, of `HOME` too, as [the specification](https://specifications.freedesktop.org/basedir-spec/latest/) has it, and so does an empty one.
- **A missing `HOME` is an error that names it.**
  - Refused: the system's list of users, which needs a C library on Linux.
- **Nothing is made**, so a program that only looks for settings leaves no empty folder behind.
- **`program` is one name of a folder**, and one with a `/` or a `\` in it is a panic on every system.
  - Refused: an organization and a qualifier beside it, as `directories` asks for, which two of three systems do not use.
- **Left out until a program needs one**: the folder for sockets, `$XDG_RUNTIME_DIR`, which macOS and Windows have none of; those of the whole machine; pictures, downloads and the like.
