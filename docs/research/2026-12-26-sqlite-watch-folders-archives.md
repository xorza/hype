# SQLite, file watching, temporary files, a program's folders and archives

2026-12-26. For the proposals on [SQLite](../proposals/sqlite.md), [watching files](../../library/std/src/watch/AGENTS.md), [temporary files](../../library/std/src/fs/AGENTS.md#temporary-folders-and-files-that-are-replaced-whole),
[a program's folders](../../library/std/src/fs/AGENTS.md#the-folders-of-a-program), [compression](../../library/compress/AGENTS.md), [archives](../../library/archive/AGENTS.md) and [files of a package](../proposals/package-files.md).

## What was tried

On x86-64 Linux, on a high-end laptop processor with an SSD.

- **SQLite 3.55 opened by `dlopen`, its functions a struct that reflection fills**, as `hype.platform` has Vulkan's. A named tuple is bound by its names, `(id:, name:, height: 1.5)` to `:id`, `:name` and
  `:height`, with nothing declared. 200,000 rows of three columns, in memory, in one transaction: 480 to 550 ns to write one and 94 to 103 ns to read one into a struct with a `String`. Python's `sqlite3`
  takes 1,200 and 380 ns.
- **A struct for a row needs a derive**: `T(comptime for f in T.fields { … })` is an error for a type parameter, and `Self(…)` in a trait's default is not.
- **SQLite takes a NaN and stores NULL**, and `SELECT "no_such_column"` gives the text `no_such_column`.
- **A commit in WAL mode** took 8 µs with `synchronous = NORMAL` and 870 µs with `FULL` (medians of 300).
- **A file of 4 KiB written beside another and moved over it** took 33 µs, and 670 µs with an `fsync` before the move (medians of 100).
- **21 MB of source text** become 4.70 MB by gzip at 6, and by zstd 5.25 at 1, 4.72 at 3 and 3.50 at 19. `libzstd` 1.6 unpacks them at 1.5 to 1.6 GB/s, and CPython's `zlib` at 0.64.

## SQLite

- **[The WAL-reset bug](https://sqlite.org/wal.html#the_wal_reset_bug)** can corrupt a database in WAL mode where two connections write or checkpoint at the same instant. It is in 3.7.0 to 3.51.2, and fixed in 3.51.3 of
  2026-03-13, 3.50.7 and 3.44.6. The developers call it rare, and advise to update all the same.
- **macOS 26.6 has [3.51.0](https://macosdb.com/macos/release/26.6-25G72/)** at `/usr/lib/libsqlite3.dylib`, by a site that reads the system's files. Whether Apple took the fix over is not known. Its build has
  [`fullfsync` ask for a barrier](https://mjtsai.com/blog/2025/09/05/sqlite-on-macos-not-acid/), which orders the writes and does not wait for the disk.
- **Windows 10 and 11 have [`winsqlite3.dll`](https://learn.microsoft.com/en-us/dotnet/standard/data/sqlite/custom-versions)**, reported as [3.43.2](https://learn.microsoft.com/en-us/answers/questions/5701478/c-windowssystem32winsqlite3-dll-cve-2025-6965-vuln),
  into which Microsoft carries single fixes, so its number does not say which it has. The answers there tell who needs a newer one to ship it.
- **Who ships what**: [rusqlite](https://github.com/rusqlite/rusqlite#notes-on-building-rusqlite-and-libsqlite3-sys) takes the system's by default and calls its own build "the right choice for most programs". .NET ships one by default and has a package for the system's.
- **[SQLite gives a built library](https://sqlite.org/download.html)** for Windows alone, in a zip, for Linux and macOS the tools, and for all of them the source as one file. Each has a SHA3-256.
- **Dart's [`sqlite3`](https://github.com/simolus3/sqlite3.dart/releases)** builds it in CI for 10 targets of Linux, macOS and Windows, as plain files of 1.3 to 2.1 MB on its releases, none of them for musl, and the package holds their SHA-256.
- **What is advised can be built in**: `SQLITE_DQS=0`, `SQLITE_TRUSTED_SCHEMA=0` and `SQLITE_DEFAULT_FOREIGN_KEYS=1` of [its options](https://sqlite.org/compile.html), and `SQLITE_DEFAULT_DEFENSIVE`, which only [its source](https://github.com/sqlite/sqlite/blob/master/src/main.c) has.
- **[Its own advice for a file that may be hostile](https://sqlite.org/security.html)**: `trusted_schema` off, `cell_size_check` on, and the defensive flag. [Double quotes as text](https://sqlite.org/quirks.html#dblquote) it calls a misfeature that a
  program should turn off. [Foreign keys](https://sqlite.org/pragma.html#pragma_foreign_keys) are off for each new connection. Node's [`node:sqlite`](https://nodejs.org/api/sqlite.html) turns foreign keys and the defensive flag on and
  double quotes off.
- **[`STRICT` tables](https://sqlite.org/stricttables.html)** hold a column to its type, since 3.37 of 2021.
- **`SQLITE_BUSY` in spite of a timeout** comes from a transaction that [starts by reading and then writes](https://berthub.eu/articles/posts/a-brief-post-on-sqlite3-database-locked-despite-timeout/). `BEGIN IMMEDIATE` waits instead.
- **[GRDB](https://github.com/groue/GRDB.swift/blob/master/GRDB/Documentation.docc/Concurrency.md)**: a file is opened once for the whole program, one connection writes, others read, and each access is a closure that is a transaction.
- **WAL does not work [over a network's file system](https://sqlite.org/wal.html)**. A connection may be used by [one thread at a time](https://sqlite.org/threadsafe.html) in the mode that takes no lock for each call.

## File watching

- **[inotify](https://man7.org/linux/man-pages/man7/inotify.7.html)** watches one folder and not those in it. A folder made meanwhile may have files before it is watched. Events that find the queue full are lost, and one says so. It tells nothing of what
  another machine does on a network's file system, nor of `/proc`. The two halves of a rename come apart, and pairing them is "inherently racy".
- **[`fanotify`](https://man7.org/linux/man-pages/man2/fanotify_mark.2.html)** watches a whole file system, which needs `CAP_SYS_ADMIN`.
- **[FSEvents](https://developer.apple.com/library/archive/documentation/Darwin/Conceptual/FSEvents_ProgGuide/UsingtheFSEventsFramework/UsingtheFSEventsFramework.html)** takes a tree, joins events, and may say "look at all below here again". What was made and removed since the last event
  comes as one event with both marks, so [Parcel asks the disk](https://github.com/parcel-bundler/watcher/blob/master/src/macos/FSEventsBackend.cc) and calls the answer not exact.
- **[`ReadDirectoryChangesW`](https://learn.microsoft.com/en-us/windows/win32/api/winbase/nf-winbase-readdirectorychangesw)** takes a tree. When its buffer overflows all of it is gone, and the caller is to list the tree. Over a network the buffer is 64 KiB at most.
- **Editors [write a new file and move it over the old one](https://github.com/fsnotify/fsnotify#watching-a-file-doesnt-work-well)**, so who watches the file itself loses it. The advice is to watch its folder.
- **[Parcel's watcher](https://github.com/parcel-bundler/watcher)** tells once for each file, with create, update or delete, and a rename as two. It waits for [50 ms of quiet and 500 ms at most](https://github.com/parcel-bundler/watcher/blob/master/src/Debounce.hh). [Deno](https://docs.deno.com/api/deno/~/Deno.watchFs) gives
  events as they come and says that their order differs between systems. Go's [`fsnotify`](https://github.com/fsnotify/fsnotify) takes no tree.
- **[notify](https://docs.rs/notify/latest/notify/#known-problems)** lists what goes wrong: network file systems, WSL, containers on a Mac, the limit on watches.

## Temporary files

- **[systemd's advice](https://systemd.io/TEMPORARY_DIRECTORIES/)**: names in `/tmp` are shared by all users, so one that can be guessed is a hole. `TMPDIR` goes first.
- **[Rust's `tempfile`](https://docs.rs/tempfile/latest/tempfile/)**: a cleaner may take a file of `/tmp` away after days, and another program may then put its own there. What a destructor removes stays after a signal. Its folders have the default mode, so others may read them.
  Go's [`MkdirTemp`](https://pkg.go.dev/os#MkdirTemp) makes them for their owner alone.
- **On Windows** the folder is each user's own. [`GetTempPath2W`](https://learn.microsoft.com/en-us/windows/win32/api/fileapi/nf-fileapi-gettemppath2w) gives a service of the system one that no one else can reach, and is on Windows 10 only with the updates of March 2025.
- **A file replaced whole** is written beside the old one, flushed and moved over it. Without the flush a power cut may leave [a file of length 0](https://pkg.go.dev/github.com/google/renameio/v2). [`atomic-write-file`](https://docs.rs/atomic-write-file/latest/atomic_write_file/) and Go's `renameio` flush. The latter
  has nothing for Windows, where it sees no way to do so reliably. On macOS [`fsync` does not reach the disk](https://developer.apple.com/library/archive/documentation/System/Conceptual/ManPages_iPhoneOS/man2/fsync.2.html).

## A program's folders

- **[The XDG specification](https://specifications.freedesktop.org/basedir-spec/latest/)** has config, data, state and cache, each a variable and a default below the home folder. A variable that is no absolute path is passed over.
- **[Apple](https://developer.apple.com/library/archive/documentation/FileManagement/Conceptual/FileSystemProgrammingGuide/FileSystemOverview/FileSystemOverview.html)** has `~/Library/Application Support` for settings and data, and `~/Library/Caches`, which backups leave out.
- **Windows** has [`%APPDATA%`](https://learn.microsoft.com/en-us/windows/win32/shell/knownfolderid), which may move with the user to another machine, and `%LOCALAPPDATA%`, which stays.
- **On a Mac the libraries differ.** Go's [`UserConfigDir`](https://pkg.go.dev/os#UserConfigDir) and Rust's [`directories`](https://docs.rs/directories/latest/directories/struct.ProjectDirs.html) take Apple's. [`platformdirs`](https://platformdirs.readthedocs.io/en/latest/api.html) takes Apple's unless an XDG variable is set.
  [`etcetera`](https://docs.rs/etcetera/latest/etcetera/) takes XDG's by default, as "most CLI tools" do, and [uv](https://docs.astral.sh/uv/reference/storage/) does.

## Archives

- **A zip is read in two ways that can disagree**, by its directory at the end or by the head before each file. [CVE-2025-54368](https://nvd.nist.gov/vuln/detail/cve-2025-54368) had uv install other files than pip saw. [PyPI](https://blog.pypi.org/posts/2025-08-07-wheel-archive-confusion-attacks/) refuses names that stand twice, and
  a directory that differs from the heads.
- **[A zip bomb with no nesting](https://www.bamsoftware.com/hacks/zipbomb/)** makes 281 TB of 10 MB by files that overlap.
- **A tar's size stands in two places**, and [CVE-2025-62518](https://nvd.nist.gov/vuln/detail/CVE-2025-62518) took the older one, by which a tar inside the tar was read as part of it.
- **Unpacking out of the folder** came back in Python in 2025, by [ways around its filter](https://mail.python.org/archives/list/security-announce@python.org/thread/MAXIJJCUUMCL7ATZNDVEGGHUMQMUUKLG/), most of them by links. Its
  [`data` filter](https://docs.python.org/3/library/tarfile.html#tarfile.data_filter) is the default since 3.14. Go has [`os.Root`](https://go.dev/blog/osroot), which opens every part of a path from the folder before it.
- **[zstd](https://www.rfc-editor.org/rfc/rfc8878)**: a reader is advised to take a window of 8 MiB, and [over HTTP](https://www.rfc-editor.org/rfc/rfc9659) no sender may ask for more. Zip has it as [method 93](https://pkware.cachefly.net/webdocs/casestudies/APPNOTE.TXT).
- **Written in a language's own code**: Zig's library [unpacks and does not pack](https://github.com/ziglang/zig/blob/master/lib/std/compress/zstd.zig). Go [has accepted](https://github.com/golang/go/issues/62513) a package with no `unsafe` and no assembly. Rust's
  [`ruzstd`](https://docs.rs/crate/ruzstd/latest) is 1.4 to 3.5 times slower than `libzstd` by its own account.
- **[xz](https://tukaani.org/xz/xz-file-format.txt)** states a window of 4 KiB to 4 GiB. A reader should know the checksums "none" and CRC-32, and may know CRC-64 and SHA-256; of one that it does not know it should warn. The presets 5 and 6 take 8 MiB and 9 takes 64, by the manual of XZ Utils. `zstd` unpacks by up to 128 MiB
  unless told otherwise, by its manual.
- **What is offered**: [Zig](https://ziglang.org/download/) `.tar.xz` for Linux and macOS, [Node](https://nodejs.org/dist/latest-v24.x/) `.tar.gz` and `.tar.xz`.
- **What a language's own library has**: Go [bzip2, flate, gzip, lzw and zlib](https://pkg.go.dev/compress); Python [zlib, gzip, bz2, lzma and zstd](https://docs.python.org/3.14/library/compression.html); .NET Deflate, gzip, Brotli and, since 11, [zstd](https://learn.microsoft.com/dotnet/core/whats-new/dotnet-11/libraries).

## Files of a package

- **[Julia](https://pkgdocs.julialang.org/v1/artifacts/)** has a file `Artifacts.toml` in a package: for each system and processor an address, the SHA-256 of what lies there and a hash of what it holds. One marked `lazy` is fetched as it is first used. [SQLite's](https://github.com/JuliaBinaryWrappers/SQLite_jll.jl/blob/main/Artifacts.toml) has 18 entries,
  glibc's and musl's apart.
- **[SwiftPM](https://github.com/swiftlang/swift-evolution/blob/main/proposals/0272-swiftpm-binary-dependencies.md)** has a target with an address and a checksum, which is required, so an attacker needs the server and the repository. It weighed asking for leave to use such files, and left it out, as a dependency's source is trusted no less; a package can refuse them all.
- **[Zig](https://ziglang.org/learn/build-system/)** names each dependency by address and hash, and fetches one marked lazy as the build asks for it.
- **[Dart](https://dart.dev/tools/hooks)** runs a program of the package as it is built, which may download or compile.
- **[NuGet](https://learn.microsoft.com/en-us/nuget/create-packages/native-files-in-net-packages)** holds the files of each system in the package, and the build copies those of its target beside the program.
- **Windows has [`curl`](https://devblogs.microsoft.com/commandline/tar-and-curl-come-to-windows/)** since version 10 of 2018.
