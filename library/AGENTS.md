# Library

Packages kept beside the compiler, as the items the compiler finds in `core` and `std` change with it, as Rust and Zig keep
theirs. `core` asks the system for nothing, and its text is in the compiler. The others are ordinary packages, which a program
elsewhere names by this repository and their folder: `std`, in `library/std`, asks the system, 
[`crypto`](crypto/README.md) is cryptography translated from Go's, [`tls`](tls/README.md) is rustls and webpki, translated,
[`http`](http/README.md) is written from the RFCs, [`platform`](platform/AGENTS.md) declares what the systems have for windows
and the GPU, [`window`](window/AGENTS.md) and [`gpu`](gpu/AGENTS.md) are what a program uses of them, [`linear`](linear/AGENTS.md)
has vectors and matrices, [`args`](args/AGENTS.md) reads a command line, [`serial`](serial/AGENTS.md) writes values as text and bytes and reads them, [`compress`](compress/AGENTS.md) packs and unpacks bytes, [`archive`](archive/AGENTS.md) reads and writes tar and zip, and [`image`](image/AGENTS.md) reads and writes pictures. What of `core` and `std` a program sees is in
[`DESIGN.md`](../docs/DESIGN.md), "Packages".

- **An intrinsic that a program names stands in the module it is named by**, as `size_of` in `mem` and `panic` in `panic`,
  and `intrinsics.hype` of each package has the others it needs, `pub`, so what both ask the compiler for is declared in
  both. Refused: all of them in the one file, by which a program writes `core.intrinsics.size_of` or a name has two homes;
  those of `core` exported for `std`, and so for every program.
- **An `@intrinsic` of `core` that has a body is an ordinary function a backend may have an instruction for**, as those of
  `simd.hype`: the interpreter and the bootstrap run the body and learn nothing new, and it says what the
  operation gives. As Rust's intrinsics with a [fallback
  body](https://doc.rust-lang.org/unstable-book/language-features/intrinsics.html). Refused: each operation in the
  interpreter too, written twice.
- **The tests of `core` run with the workspace's**, as what says which test to run is an item of `std`. Refused: a copy of
  it in `core`, which would have to ask the system for its argument.
- **The benches stand in `std.bench`, those of `core`'s code too**, as `core` cannot name what times one, and the bootstrap
  leaves out a file that has one. Cost: a private part has none beside it.
- **What `core` has for `std` alone is an `export`**, as they are two packages:
  `text_buffer.show_buffered`. Refused: a word by which one package shows an item to another it names.
- **A release is a tag `v<version>` of this repository**, on a commit where the manifest of each package but `core` states that version, which
  a test of the gate adds to a program in a folder of its own. Refused: a repository of the library alone, where a change to
  an item the compiler finds is two commits that have to meet.
- **A file that is translated names its sources and their commit**, `//! Go <commit>: <path>`, a line for each. `scripts/upstream.py` lists those that the
  newest release upstream has changed, once a day in CI, and no version is released while it lists one: the change is carried over, or read and found
  not to matter, and the line has the newer commit then. Refused: the main branch upstream, where most changes are no release yet.
- **`export` is what a program names, and `pub` what a package's own files share**: `platform`, the pools, `big` and
  `decimal` export nothing, so no program depends on them.
- **An `export enum` that a system, a protocol or a later feature may extend is `@non_exhaustive`**, as `OpenMode`, `FileKind`, `Streams` and
  the errors, as Rust's [`ErrorKind`](https://doc.rust-lang.org/std/io/enum.ErrorKind.html). One that stays closed though it looks as if it may grow says why in its comment, as `Ended`, `ChildRead`, `Ip` and `Ordering`; so does
  `StopError`, as a `_` outside would drop the child that a case gives back. Refused: open unless marked closed, against the
  [language's rule](../docs/DESIGN.md); by taste. Cost: a `_` arm in each `match` outside.
- **A private part is tested beside its code**, by a `test`; what a program sees of the library is a case
  of `tests/cases/run/`, which every compiler is held to and the interpreter runs too. What computes for
  long is a `test` all the same, as the interpreter would take a second over it. Refused: `export` on
  a part for a case's sake, which programs then use.
- **What an implementation gives out, to be given back to it, keeps a reference to it**, as a `File`, each socket and a `Child`
  do, and as a connection of a database of a package's own is to. What is only read, as an `Instant` or an `Address`, keeps none. The
  compiler does not hold a type to it, as a file's number is a number to it. Refused: the implementation in force at each
  call, as Zig, by which a file is closed by one that never opened it.
- **A file that asks one system for something is under that system's condition**, and `platform/system.hype` alone tells
  them apart. What asks nothing of it is a file of its own with none, as `windows_command.hype`, so its tests run on any.
  `linked.hype` has none either, as the compiler names what is in it.
- **An effect and its types are in one file and what asks the system for them in another**, `fs.hype` and `fs/system.hype`, so
  `platform` names the types of the first and is named by the second alone. Refused: both in one file, by which each effect and the
  whole of `platform` name each other, and to read one is to read all.
- **A pool cuts blocks up to 4 KiB from aligned 64 KiB runs**, as
  [mimalloc](https://www.microsoft.com/en-us/research/blog/mimalloc-a-high-performance-scalable-memory-allocator-for-the-modern-era/)
  groups blocks of one size. On the last free the pool detaches the run without scanning the others.
  Mapping each 4 KiB block separately [costs four times as much space](../docs/research/2026-12-25-heap-runs.md)
  on a system with 16 KiB pages.
- **Empty runs and free blocks over 4 KiB through 1 MiB share a limit of 4 MiB per pool**, counted in bytes asked
  of the system before page rounding. Any small size can reuse an empty run. Keeping every run retained a burst
  indefinitely, while [keeping one per size](../docs/research/2026-12-25-heap-runs.md) brought back the cost of
  [repeated mapping](../docs/research/2026-12-23-optimizing-backend.md).
- **`list.insert(at, value)` and `list.remove(at)` keep the order and panic past the end**, as `list[at]` does. Refused, until
  needed: one that puts the last value in the gap.
- **A sorted slice is searched by `count_before`**, which gives the place, and one comparison says whether the value stands
  at it. Refused: a second search beside it.
- **`text.replace(heap, wanted, other)` gives a `String`, and an empty `wanted` panics**, as `split` does. Refused: `other`
  before each character and at the end, as Rust and Python have it, which no caller means.
- **A `Map` fills three in four of its places.** Refused: seven in eight, as a search for a key that is not there goes
  through 32 of them then and not 8, a tenth of the compiler's check.
- **The heap is 64 such pools, each with a lock**, and a thread takes the one its stack's address says, so two
  seldom meet. A block goes back to the pool it came from, which the start of its run names, so a thread that frees what
  another asked for leaves nothing behind. Refused: one lock over one pool, where every thread waits; a pool a
  thread, with no lock, which needs what is a thread's own and grows for ever between one that asks and one that
  frees. Cost: two atomic operations a call, in a program of one thread too, and a header in each run.
- **An `Arena` keeps where it is behind a pointer**, as it allocates through `&`.
- **A lock is the system's: a futex, `os_unfair_lock`, an `SRWLOCK`**, each in 8 bytes that are zero where nobody
  holds it. Refused: `WaitOnAddress` on Windows, of another library than `kernel32.dll`; one lock of our own over
  a wait of each system, which macOS has in public since 14.4 alone.
- **A thread is started for each call that finds a processor free, and none waits for work.** One count for the program
  says how many more may start, and the thread that asks works too, each taking the number of the next call from an
  `Atomic`. Refused: a pool of waiting threads, state for the program's life, with a wait of each system's, until a program
  measures a need, as a start takes little
  ([measured](../docs/research/2026-12-22-threads-and-self-hosting.md)).
- **`Threads.join` and `Threads.each` take each closure and each item by a count of their own**, not by the number
  `Threads.run` calls with, so an implementation that calls twice with one number breaks nothing `unsafe` code relies
  on. Refused: an effect that is `unsafe` to implement. Cost: an atomic operation an item, and no say over which item a
  call has.
- **A thread's stack is 8 MiB**, as the first one's, so recursion reaches as deep in each, and `Threads.with_stack` alone has another
  size, for one closure that is waited for. Refused: a size for every thread, as Rust's
  [`stack_size`](https://doc.rust-lang.org/std/thread/struct.Builder.html#method.stack_size), as no thread is started by hand here. On Linux the library maps it,
  with a page below it that no one may touch, and the system clears a word at the thread's end, as Zig does.
- **Where a program for Linux loads a library, its threads are the C library's**, by `platform/linked.hype`, as a bare one shares `errno`
  and the allocator's cache with the thread that started it, and crashes. They are `libpthread.so.0`'s, a name musl answers to, and which has them before glibc
  [2.34](https://sourceware.org/pipermail/libc-alpha/2021-August/129718.html) and is an empty file that leads to them after.
- **A panic writes its thread's number into a word before it prints**, and a thread that finds another's there stops for
  good. A panic inside a panic's message finds its own. Refused: a lock of the system's, which ends the program where a
  thread takes it twice.
- **An `Atomic` is 8 bytes whatever it holds**, so one form of each operation serves all. Linux waits on the low 4 of
  such a word, as in [glibc's semaphore](https://sourceware.org/git/?p=glibc.git;a=blob;f=nptl/sem_waitcommon.c).
- **`Atomic.compare_swap` gives a `Result`, with what is held where it is refused**, as Rust's `compare_exchange`, so a loop
  goes on from there. `add`, `sub` and `swap` give what was held before.
- **The containers are written in Hype over raw pointers.** Refused: a list the compiler knows, more for
  each compiler to write.
- **What holds values in a row has `Eq`, `Ord`, `Hash` and `Show` where they have it, and has it by the slice's own**: `[T]`, `Array`
  and `Vec` compare, hash and show alike, and a `Deque` as they do, so one stands for another in a test or a `Map`. A `Box` has what its value has, and `()` all
  four. A row shows as `[1, 2, 3]`, each value as it stands inside another, as Swift's
  [`description`](https://developer.apple.com/documentation/swift/array/description). Refused: a row
  with no `Show`, as Rust's `Display` has it, where an `assert` names the type and not the values.
- **A `Map` goes through its keys in the order they came in**, as Python's
  [`dict`](https://docs.python.org/3/library/stdtypes.html#mapping-types-dict), as no result may depend on a random seed
  or on how a key hashes. Refused: no stated order. Cost: a removed key leaves a gap, closed when as many are gaps.
- **A `Set[T]` is a `Map` with no values**, so its values are found as keys are and stand in the order they came in, those of `union`,
  `intersection` and `difference` too, which lend them and make no set. Refused: `Map[T, ()]` alone, which the compiler wrote 27 times and each
  reader has to take for a set.
- **A `Deque[T]` is a ring whose room is a power of two**, that takes and gives a value at both ends. Refused: a second end for `Vec`, whose values
  are then no slice; a list of links, as [`std::list`](https://en.cppreference.com/w/cpp/container/list), which asks for memory with each value.
- **`OrderedMap[K, V]` is a B-tree of up to 11 keys a node**, as Rust's
  [`BTreeMap`](https://doc.rust-lang.org/std/collections/struct.BTreeMap.html), walked from either end and by `iter_from(&key)` from a key on.
  Refused: a `Map` whose keys are sorted at each change. Cost: a key among 100,000 is found in [82 ns, where a `Map` takes 9.5](../docs/research/2026-12-27-core-measured.md#searches). A key is searched by what stands among
  the keys as it does, an `OrderOf[K]`, so one of `String` by a `&Str`.
- **A `SlotMap[T]` names each value by an `Id[T]`, a slot and its version, which finds nothing once the value is gone.** It stands where another language has
  a counted reference, which [`DESIGN.md`](../docs/DESIGN.md) refuses, and an index into a `Vec` that names whatever took the place of what is gone. Refused: one type of id for
  all, as [`thunderdome`](https://docs.rs/thunderdome/latest/thunderdome/) has, by which a widget's finds an item. Cost: the id of one `SlotMap[Item]` may
  find an item in another; a number of the map in each id would catch it, for four bytes more in every one.
- **A slot whose versions have run out is not taken again**, so an id is never another's, which [`slotmap`](https://docs.rs/slotmap/latest/slotmap/) and
  [Bevy](https://docs.rs/bevy/latest/bevy/ecs/entity/struct.EntityGeneration.html) do not promise, as theirs start over. Cost: a slot lost after four billion values.
- **The slots stand in `Runs`, each run twice the last, and never move**, as in Odin's
  [`handle_map`](https://github.com/odin-lang/Odin/blob/master/core/container/handle_map/dynamic_handle_map.odin): the slowest `add` of a million took
  [0.2 to 0.3 ms](../docs/research/2026-12-27-slot-map.md), where a `Vec` that is copied took 6.5. Refused: the values side by side, as `DenseSlotMap`, for a second step at each
  search. Cost: the memory is kept until the map ends, as a run given back would forget the versions of its slots.
- **A bit for each slot says where a walk goes**, 64 slots at a time, so a walk of a map with one in ten left takes a fifth of a full one. Refused: a way of its own
  for slots that are all taken, which was tried and gained nothing. Cost: a full walk takes 2 ns a value, and that of a `Map` 1.
- **`update(id, |item, others| ...)` moves the value out and lends it beside the map**, whose slot awaits it, so a closure that clears the map or puts another in its
  place ends no value that is lent. Refused: `get_two_mut(a, b)`, which does for two and no third; `detach` and `reattach`, as `slotmap` has, where one forgotten leaves the
  item out. Cost: two moves of the value.
- **A `SideTable[T, V]` is of one kind, for data that most items have and that few have**: a number by slot, and the values side by side. Refused:
  `slotmap`'s `SecondaryMap` and `SparseSecondaryMap`, among which each user has to choose. Its `insert` gives what the table does not hold after it, also what an older id
  had, as users of `slotmap` [ask for](https://github.com/orlp/slotmap/issues/55). It is told of no value that leaves the map, and `sweep(&map)` ends those that are gone. Refused:
  a table the map keeps, by which each `remove` reaches every table. Cost: `remove` changes the order.
- **The numbers of a `SideTable` stand in pages of 256, each made as one of its slots is first used**, as
  [EnTT](https://github.com/skypjack/entt/wiki/Entity-Component-System) has them. Refused: a number for each slot up to the last, by which the first value
  for the last of a million took [13 to 20 ms](../docs/research/2026-12-27-slot-map.md#as-built), and takes 0.05 at most now. Cost: 1 KiB for a table of one value.
- **What finds by a key is equal to another where both hold the same**, of a `Map` and a `Set` in whatever order they were filled, as Python's
  [`dict`](https://docs.python.org/3/library/stdtypes.html#mapping-types-dict) and Rust's `HashMap`, and shows as `{"a": 1}`, a `Set` as `{"a"}`, the way both write them. Neither has a `Hash`
  or an `Ord`, which two that are equal and filled in another order would have to share. `for` over one given away gives what it owns, a key too.
- **A key is hashed by rustc's FxHash until a block of 512 places is full, and then by SipHash-1-3 with a key of the map's own**, which the system
  gives. Keys that someone chose to be slow, 30,000 of them, take 1.2 ms for 660, and others what they took: keys nobody chose fill no such
  block. No result depends on it, as a map goes through its keys in the order they came. .NET's
  [`Dictionary`](https://raw.githubusercontent.com/dotnet/runtime/main/src/libraries/System.Private.CoreLib/src/System/Collections/Generic/Dictionary.cs)
  goes over to a random hash so. Refused: the steps of a search alone as the sign, by which keys that come each to a free place build a run
  that a search for one that is not there goes through; [SipHash](https://doc.rust-lang.org/std/collections/struct.HashMap.html) from the first key, as
  Rust, which each program pays for and which asks the system before the first key; a second map that is safe, which the one who needs it has to
  know of. Cost: 48 bytes a map, and some 1.5 ns a search for a number.
- **Bytes are copied by `runtime_copy`, in blocks of 64**, which the backend copies as it does a struct. It is code of `core`, so both processors have
  the one, and `copy_from`, `push_all`, `filled` and a list that grows go by it. A number of bytes that is written in the call is copied in its place.
  Refused: a loop by value, 20 ms for 100 MB, which take 8 so; the processor's own instruction for it, which one of the two always has.
- **A slice is sorted where it lies, and equal values stay as they came**, by merges that take no memory, as Go's
  [`sort.Stable`](https://pkg.go.dev/sort#Stable). Refused: a merge sort with room for half, which takes an allocator at
  each call; a sort that is not stable beside it, a second to choose from. Cost: more steps for a long slice.
- **`Fs.list` gives a `Result` for each name**, the texts in order, which each system has its own way of, and then an error with U+FFFD in it for
  each that is no UTF-8. So one such name hides no other, and none goes by untold, as with
  [camino's](https://docs.rs/camino/latest/camino/struct.Utf8Path.html#method.read_dir_utf8) `read_dir_utf8`. Refused: the whole listing as the error, by which one
  file loses a folder of certificates; the names that are texts beside the others, or alone, by which a file is passed over unseen, as [Deno](https://github.com/denoland/deno/pull/4004)
  did for a time; a type for any name, as Rust's [`OsString`](https://doc.rust-lang.org/std/ffi/struct.OsString.html), which every path would be. Cost: no
  program opens such a file, and each caller says what it does about one.
- **A path is a `&Str`, and its parts are functions of `core.path`.** Refused: a type, which each call that takes a path
  would convert to. A `/` parts names on every system, and on Windows a `\\` too.
- **On Windows a path is absolute with a drive and a separator, `C:/a`, or as a share, `//server/share`**, and `/a` is not, as it
  is read from the drive a program runs on: joined to a folder it is on that one's drive or share. A path with a drive stays itself,
  and `C:` joined with `a` is `C:a`. As [Rust](https://doc.rust-lang.org/std/path/struct.Path.html#method.is_absolute),
  [Go](https://pkg.go.dev/path/filepath#IsAbs) and Python
  [since 3.13](https://docs.python.org/3/library/os.path.html#os.path.isabs). Refused: one answer to `/a` on every system, which says
  that a path is fixed where it is not. Cost: it differs between the systems, as they do.
- **A path of any length goes to Windows, which a program sees nothing of**: one that is long, or relative and so perhaps long, is made whole
  by `GetFullPathNameW`, and is marked by a `\\?\` from 248 units on, [as Rust does](https://github.com/rust-lang/rust/blob/1.84.0/library/std/src/sys/path/windows.rs),
  in the one place that makes a path UTF-16. One that is marked already is left as it is, a `/` or a `..` in it too. Refused: the bit in the
  process's own block that Go sets, which nobody documents; the manifest's `longPathAware`, which works only where the machine's owner has set the
  registry too; the mark on every path, after which `/` and `..` mean something else. Cost: a call for each relative path, which asks no disk.
- **What is only to be read is moved over and taken away on Windows too**, as on the other systems the rights of its folder
  alone say so: the system is told to pass over the mark, and a disk that knows no such way has it taken off first and put back.
  Refused: to take it off on every disk, by which the file's other names lose it.
- **A file of Windows that is written from its start is opened and then cut**, [as Rust does](https://github.com/rust-lang/rust/issues/115745),
  since the system makes none anew that is hidden.
- **A file may be run as a program where the system says so, `Fs.is_program`**, by which `find_program` passes over the others as a
  shell does. On Windows every file may, as none is marked.
- **A file is made one a program is run from as it is opened**, by `OpenMode.WriteProgram`, as Windows has no such mark.
- **`Box` is reached through two functions the compiler finds**, so the pointer and its `unsafe` stay
  here.
- **`Fs.rename` puts a file in the place of a file, and nothing in that of a folder**, on every system. Refused:
  what each system does, as POSIX
  [replaces an empty folder](https://pubs.opengroup.org/onlinepubs/9799919799/functions/rename.html) and Windows does not.
- **It moves first and asks after a refusal, and a link is a file, whatever it leads to.** Refused: a check before the move, which
  is old when the move comes. Cost: on Windows a link to a folder is taken away before a file comes in its place, as the
  system does not do the two at once.
- **A folder opened to be read is `IsAFolder`**, on every system. Refused: what each does, as Linux and macOS open it and fail the first
  read.
- **`Fs.remove_all` is an operation, and the walk goes by open folders and follows no link**, as Rust's does since
  [CVE-2022-21658](https://blog.rust-lang.org/2022/01/20/cve-2022-21658.html) and
  [Go's](https://github.com/golang/go/blob/go1.25.0/src/os/removeall_at.go). Refused: a function beside `Fs`, which would name each file by a
  path that another program may lead elsewhere; operations to open and list a folder by its number, three more for every fake; a
  check before each step, which is old when the step comes.
- **It holds 32 folders open at most, and reaches one that was closed again from the top.** Refused: one for each level, which ends
  at the limit of open files, 256 by default on macOS; `..` with a check of where it leads, which Windows has no form of.
- **A folder that is not empty once its names are gone is listed again, 16 times at most and only while something went**, as a system may pass over
  names of a folder that changes under the reader ([Go issue 20841](https://github.com/golang/go/issues/20841)).
- **On Windows a name in an open folder is opened by its whole path, without following a link at its end, and is then asked where it is**:
  what is not in the folder is left alone. Refused: `NtOpenFile` from a handle on, as Rust and Go have it, which is in
  `ntdll.dll`, where the C bootstrap links `kernel32.dll` alone. Cost: three calls more for each name, and a tree deeper
  than 32,767 units is an error.
- **`Fs` names an open file by a number, and `File` is a struct over it and the `Fs` that gave it.** The operations
  that take the number are private, so `File` alone calls them. Refused: an effect that gives a
  `File`, which only the library could implement, or whose exported field lets any code end a file unclosed.
- **`File.close` gives no error**, so `defer f.close()` stands alone, as Rust's `File` ignores it too. A
  `sync` that says so comes with its first user.
- **An operation that may fail returns an `IoError`, `Out.write` too**, or a full disk goes unseen. Its
  cases are the same on every system, and `Other(code)` holds the system's own number: Windows gives one
  for a path below a file and one below no folder, so there the library asks again.
- **`VarError` and `ArgsError` are types of their own**: neither is a failure of I/O.
- **What passes is an `i64` of nanoseconds**, `Instant` and `Duration` alike, as Go's
  [`Duration`](https://pkg.go.dev/time#Duration): 292 years. Refused: Rust's unsigned pair, where `a - b`
  the wrong way round panics.
- **A moment of the world's clock is a `Time`, a type beside `Instant`**, by `Clock.time()`, as the one is set back and the other measures. It is
  seconds and nanoseconds apart, as Go's [`Time`](https://pkg.go.dev/time#Time) and Java's
  [`Instant`](https://docs.oracle.com/en/java/javase/21/docs/api/java.base/java/time/Instant.html). Refused: an `i64` of nanoseconds, from
  1677 to 2262, where Windows' own zero is of 1601 and a file may be of any year.
- **A `Date` is in UTC, and its text is RFC 3339's with a `Z`**, one text for each date, written and read. Refused: `Time` alone, by which each program
  computes the calendar; time zones, whose table changes some times a year and is another on Windows; a text with an offset, `+02:00`, of
  which the date would not be the one written.
- **What a text states whole is read by the trait `Parse`**, as a number is: an `Ip`, an `Address`, a `Date` and a `Method` of `http`, each with an error of
  its own that has a text, as Rust's [`FromStr` for `IpAddr`](https://doc.rust-lang.org/std/net/enum.IpAddr.html). A number in an address has no zeros before it, a
  port neither, which some read as the mark of base 8. Refused: an `Option`, a second shape for one thing. A `Url` takes a heap, and the names of `tls` borrow
  their text, which the trait cannot give.
- **A `Duration` is written `Duration.from_s(5)`, `from_ms` or `from_us`**, beside `Duration(ns:)`. Refused: `Duration.s(5)`, which reads as a field; more units, which
  a number times 60 has.
- **Random numbers are one effect, `Random`, with one operation, 64 bits**, and `below`, `fraction`, `pick`, `shuffle` and `fill` are written over it once. A
  program starts with the system's, which nobody can guess, and a test or a game puts a `SeededRandom` in the place, or a `HandedRandom`, which gives the words it was handed and then zeros. Refused: an effect for secrets and a
  generator passed by hand, as [Go](https://go.dev/blog/randv2) and [Rust](https://docs.rs/rand/latest/rand/) part them, two ways to ask for a number;
  a buffer of the system's numbers, global state. Cost: a caller can hand a library that makes a key numbers that can be guessed, and each of the
  system's is a call to it.
- **A `SeededRandom` is [SplitMix64](https://doi.org/10.1145/2660193.2660195).** Its state is
  one count, so threads share it with no lock. Refused: PCG and xoshiro, as [NumPy](https://numpy.org/doc/stable/reference/random/bit_generators/index.html) and
  Rust have, whose state of 128 bits and more asks for one; a choice of generators. Cost: no number comes twice in 2^64, which a simulation of
  some 2^32 draws could tell from chance.
- **`Made` makes a value of any type by chance, for the tests that take one, and zeros make the simplest**: `@derive(Made)` is enough where every
  part has it. So a failure is made smaller by lowering the numbers a value was made of, as
  [Hypothesis](https://hypothesis.works/articles/compositional-shrinking/) does, and a type states nothing for it. Refused: a `shrink` for each type,
  as QuickCheck's, which gives values that break the type's own rule.
- **The numbers of a test follow from its name, and a case has two rows of them**, one for its values and one for what it asks `Random` for itself, so
  one more of either moves none of the other. Its values are made of 4,096 by chance and then zeros, so one that holds its own type ends, and
  of more than 65,536 is a panic. The test's own go on by chance. Refused: zeros there too, by which a test that shuffles a long list would
  shuffle a part of it, and not say so. `CaseNumbers`
  is exported for the compiler, which makes the same ones to look for a smaller case.
- **What runs the cases is three `@lang` functions of `std.random`**, which the compiler's own start of a test calls, so a test that takes nothing by
  chance has none of it. What an executable of tests is asked for by its arguments is theirs to read.
- **A made number has first a count of bits and then those, and is an end of its type one time in ten**, so 3 comes as often as what is past 2^62.
  A list has one value more 7 times in 8. Refused: every number as likely, by which none is ever small.
- **`Fs.info(path)` gives the kind, the size and the time of the last change by one question to the system**, of what a link leads to. Refused: a
  function for each, as `is_folder`, between which the file may change. What is no file has the size 0, as each system has another number
  for a folder.
- **`Fs.make_link(path, to)` makes a link, its own path first as in every operation, and `File.set_modified(time)` sets the time by the open file**, as [Rust's](https://doc.rust-lang.org/std/fs/struct.File.html#method.set_modified) does.
  What unpacks an archive is a package of its own, so both are there for any program. Refused: private operations, which no other package may ask; the time by a path, which another
  program can have turned into a link by then; a function for a link to a file and another for one to a folder, as [Rust has for Windows](https://doc.rust-lang.org/std/os/windows/fs/fn.symlink_dir.html), by which a
  program is of one system. On Windows the folder that a link leads to is to be there first, as [Go's](https://pkg.go.dev/os#Symlink) has it, and the account may lack the right, which is `NoPermission`.
- **A mode both new and of a program, `OpenMode.WriteNewProgram`, beside `WriteNew` and `WriteProgram`.** Refused: a permission set on a file that is there, which Windows has none of.
- **`Out.print` takes any value with `Show`, hands on 512 bytes at a time and keeps nothing after it
  returns.** Refused: a buffer kept between calls, global state to flush at every way a program ends.
- **`Out.write` takes bytes**, as Rust's `Write` and Go's `io.Writer` do, so an archive or a picture goes to a pipe; a text is
  `text.as_bytes()`. A console of Windows shows U+FFFD for what is no UTF-8. Refused: an operation for texts beside it, which each
  stand-in has to have too; an error of a console, as [Rust](https://doc.rust-lang.org/std/io/struct.Stdout.html) has, by which a
  program that prints a name of a file fails there alone.
- **A panic's message is written the same way, from the stack**: the heap may be what ran out.
- **`panic` and `assert` are supplied by the compiler, so each is placed where it is called**: a call of
  `panic`, and an `assert` of a comparison that does not hold, becomes one of the library's `panic_at` and
  `assert_failed_at` with the place. Refused: a hidden parameter, as Rust's
  [`#[track_caller]`](https://rustc-dev-guide.rust-lang.org/backend/implicit-caller-location.html), a rule
  of the language for two functions.
- **A search takes a character or a text, by one trait, `Pattern`**, and a condition has a name of its own,
  `find_where(|c| c.is_ascii_digit())`. Refused: a closure under the same name, which the compiler does not
  take where a trait is asked for; a text alone, where a `char` is made one first. The trait says what is
  looked for and one search reads both: a result depends on `self` alone, so it cannot give a character's
  bytes in a buffer it is handed.
- **A text is split into parts of itself, as they are asked for, with no memory.** `""` split by `,` is one
  empty part: there is one more than there are commas. Splitting by an empty text is a panic, as Zig has it.
  Refused: the characters, as Go; those and an empty text at each end, as Rust.
- **A line ends at `\n` or `\r\n`, and one at the end of the text opens no line.**
- **White space is Unicode's 25 characters for `trim` and `split_whitespace`**, as in Rust and Go, and
  `trim_ascii` is for a format that names its own, source code among them. Cost: two, and who reads a format
  has to choose. They are written out in the code: a table and its script are more than the list.
- **The search for a text is Two-Way**, linear for any text and with no memory. Refused: comparing at each
  place, quadratic for a text someone chose to be.
- **A `char`'s method says `ascii` where Unicode has a wider answer.** A name of a format, as a header of HTTP, is compared by
  `eq_ignoring_ascii_case`.
- **`text.to_upper(heap)` and `text.to_lower(heap)` go by Unicode's whole rules**: `ß` is `SS`, and a sigma that ends a word is `ς`.
  Refused: a rule of one language, as Turkish has for `i`, which neither is told; the system's language, by which one program
  gives two results; a case for titles, until a program asks.
- **`a.eq_ignoring_case(b)` compares by Unicode's whole folding, and `text.fold_case(heap)` gives the text it compares by**, for the
  key of a `Map`, as Python's [`casefold`](https://docs.python.org/3/library/stdtypes.html#str.casefold). Unicode
  [promises](https://www.unicode.org/policies/stability_policy.html) that no folding changes. Refused: the comparison alone, as Go
  has it, by which people take `to_lower`, and `straße` and `STRASSE` are two keys; Go's folding of a character to one, by which
  104 differ from their own upper case, where here `ı` alone does. Cost: `é` in one character and in two are not the same.
- **`c.to_upper()` and `c.to_lower()` of a `char` give an iterator**, as Rust's, as one may become three. Cost: a text put together
  from them has the wrong sigma at the end of a word.
- **The tables of upper and lower case are written by the script of the widths**, `unicode.hype`, so the two are never of different
  versions, and `UNICODE_VERSION` says which. The folding has none, as it is the lower case of the upper case but for five runs.
  A program that calls nothing of it has none of them, and one that calls `to_upper` or `to_lower` has 3 or 4 KB
  ([measured](../docs/research/2026-12-24-c-musl-paths-case-bench.md#upper-and-lower-case)).
- **An `Iterator` has `map`, `filter`, `take`, `skip`, `enumerate`, `zip`, `rev` and `collect`**, under
  [Rust's](https://doc.rust-lang.org/std/iter/trait.Iterator.html) names, each a method of the trait that gives a struct over
  it. What it gives of two is a tuple with names, `(at:, item:)` and `(first:, second:)`, as a `Map`'s `(key:, value:)`. Refused: only
  what a `for` cannot say, as in [Go](https://pkg.go.dev/slices), by which a list made of another takes three lines. Cost: two
  ways to write most loops, and one with a closure that captures is held in a name only once the closure has one.
- **A list is made by `collect(heap)`, a method of the iterator.** Refused: `Vec.from_iter(heap, …)`, whose `T` would have to be the
  iterator's `Item`, which no bound says.
- **`left_min` says how many are left at the least**, so `collect` asks for room once; an iterator that knows nothing says 0. Refused:
  the most beside it, as Rust's [`size_hint`](https://doc.rust-lang.org/std/iter/trait.Iterator.html#method.size_hint), which nothing
  asks for.
- **`rev` is a `DoubleEndedIterator`'s**, of a slice, a list given away, a `Map`, a text's characters and a range of integers.
  **A range is an iterator itself**, as `(0..count).rev()` is written of one. It holds no mark that it is at its end: past the
  last value a `RangeInclusive` goes from a number to a smaller one.
- **`any`, `all`, `find` and `position` of an `Iterator` take a `&mut fn`**, as Rust's take an
  [`FnMut`](https://doc.rust-lang.org/std/iter/trait.Iterator.html#method.all): one call runs at a time, so the closure may change what is
  around it. Refused: a `&fn`, by which a check that notes what it found is a loop written by hand.
- **`b.then(|| x)` is `Some(x)` or `None`**, as Rust's [`then`](https://doc.rust-lang.org/std/primitive.bool.html#method.then),
  and calls the closure only where `b` is `true`. Refused: `then_some(x)` beside it, a second spelling that computes `x` either
  way. Cost: a result that is a reference takes `move ||`, as a closure captures by reference.
- **`parse_digits(text, base)` reads a `u64` in a base from 2 to 36, with no sign**, and `T.checked_from` makes
  it any other type. Refused: `parse` with a base, which means nothing for a float.
- **`Writer.write` takes a `Fmt`, not a `T: Show`**: given a `T`, it could keep it, so the borrow check
  would hold every value to the writer.
- **A float is written and read with whole numbers of any size, as
  [Steele and White](https://dl.acm.org/doi/10.1145/93542.93559) do**: exact, with no table and no heap.
  Refused: [Ryū](https://dl.acm.org/doi/10.1145/3192366.3192369), faster, for ten kilobytes of tables in
  each program that prints a float, and
  [Eisel and Lemire's](https://arxiv.org/abs/2101.11408) reading, for as many, with the slow way still beside
  it. Of a text's digits 768 are read, and whether one after them is not zero.
- **`sin`, `exp`, `ln`, `pow` and the others of a float give the exact result, rounded once**, so every system and the compiler give one
  number, however it is worked out. They are methods of `core`, as they ask the system for nothing. Refused:
  [musl's](https://git.musl-libc.org/cgit/musl/tree/src/math), off by less than one place in the last digit, where a better way to work it out changes what programs
  compute; the system's, which differ.
- **Those of an `f32` are [CORE-MATH](https://core-math.gitlabpages.inria.fr/)'s**, under its MIT license, computed in `f64`.
- **Those of an `f16` are the `f64`'s, rounded again**, which is the exact result [rounded once for every
  input](../docs/research/2026-12-25-f16.md#is-it-rounded-once), all 65,536 of each held by a test. Refused: the `f32`'s, wrong for 29 of them; code of its own,
  faster, until a program needs it.
- **An `f16` has a module of its own, and `core` names the type nowhere else but in an `impl` for it**, as [the bootstrap](../compiler/c/AGENTS.md)
  knows no such type. `Piece.F16` holds an `f32`, which has the number exactly, and `parse` hands the bits over by a pointer. `show_f16` and `parse_f16_bits` are exported for the
  compiler, which the bootstrap builds, so it prints and reads one with no `f16`.
- **Those of an `f64` have a first step in two floats, right to 2^-72 of the result, and one second step for all**, in numbers of 320 bits, which
  says on which side of the middle between two floats the result is, [Ziv's](https://dl.acm.org/doi/10.1145/114697.116813) way. The bound the first is trusted to is
  2^-68, 16 times what [was measured](../docs/research/2026-12-24-hidden-tags-and-library.md#functions-of-floats) at the most. `asin`, `acos`, `atan` and `atan2` are one function of a point. Refused:
  CORE-MATH's, a second and a third step of its own for each function, some 690 KB of C where these are 45 KB, with inputs listed one by one.
  Cost: [13 to 65 ns](../docs/research/2026-12-27-core-measured.md#elementary-functions), and one call in some 20,000 takes 6 to 17 µs.
- **One of these that changes is run against [MPFR](https://www.mpfr.org/)** by `library/core/tests/elementary.py`: one of an `f32` for each of the 2^32 there are, by `--each`,
  and the others for some million random numbers of each kind and CORE-MATH's lists of the hardest, of which CI takes some thousands. The case `tests/cases/run/float_functions` has sums of the results of
  each and the hardest ones, by MPFR. The lists are of a
  [copy](https://github.com/mockingbirdnest/core-math) of CORE-MATH's repository, as the server of that turns most who ask away. Refused: a proof of each step, kept beside it.
- **Windows is asked through `kernel32.dll`, for the network and a wait through `ws2_32.dll`, `mswsock.dll` and [`ntdll.dll`](#the-network), and for random
  numbers through `bcryptprimitives.dll`**, as [Rust's `std`](https://github.com/rust-lang/rust/pull/121337) does. Each is loaded by a program that uses it alone. The library splits the
  command line itself. Refused: `CommandLineToArgvW`, which loads `shell32.dll` into every program that
  reads its arguments.
- **A program's arguments and environment are made UTF-8 on Windows at the first use of `Env`**, into the
  words the start of a program writes on the other systems, so `Env` is one code. Half a surrogate pair is
  the three bytes that are not UTF-8, which `ArgsError` and `VarError` then report, as in Rust's
  [WTF-8](https://simonsapin.github.io/wtf-8/).
- **`Env.var` ignores the case of a name on Windows**, as the system decides what a variable's name is and
  usually writes `Path`. Cost: a program may find there what it does not find on Linux. Refused: case that
  counts everywhere, by which `var("PATH")` finds nothing on most Windows machines.
- **An open file's number on Windows is its handle's low 32 bits**, which is the
  [whole handle](https://learn.microsoft.com/en-us/windows/win32/winprog64/interprocess-communication). 1 and
  2 stay the standard streams: a handle is a multiple of 4.
- **A text goes to a Windows console through `WriteConsoleW` and anywhere else as its UTF-8 bytes**, as
  Rust's `std` does. Refused: `SetConsoleOutputCP`, which changes the console for the programs after this one.
- **A panic's message is written by the library in every executable**, by `runtime_panic`, which the
  compiler's `panic_text` calls. The line of a failed check, in a program that may have no library, is
  written by the backend, as bytes.
- **An error's text is short, in lower case, with no full stop**, as it follows `error: `.
- **`runtime_start` opens `/dev/null` for each standard stream that is closed**, as [Go's
  `checkfds`](https://go.dev/src/runtime/fds_unix.go) and Rust do: the next file opened would have its number, and be printed into.
  It ends the program where that does not open.
- **It takes back an ignored `SIGCHLD`**, by which [the system forgets how a child
  ended](https://pubs.opengroup.org/onlinepubs/9799919799/functions/wait.html) and a wait has nothing to give. My own choice. Refused: to
  pass it on to the children, which would lose the ends of theirs.
- **`runtime_start` ignores `SIGPIPE`, and a child is given the system's own way back**, as in Rust. An ignored signal stays so
  in the program a child becomes, which would then write on where nobody reads. The backend calls the function
  before `main`, so no write asks for it. Refused: a handler that does nothing, as
  [Zig](https://github.com/ziglang/zig/blob/0.14.1/lib/std/start.zig) has, which a child does not get, but by which each write to a pipe
  nobody reads runs it; the signal held back around each write, several system calls more. Cost: a
  program its parent has ignore the signal does not pass that on.
- **A full stack is told by where the fault is**: at most 64 KiB from the stack pointer, where a program has memory for as long as its stack has room.
  One rule serves the first thread, those of ours, and C's, on Linux and macOS alike. Windows has an exception for it. Refused: the bounds of the
  page that guards each thread, as [Rust](https://doc.rust-lang.org/nightly/src/std/sys/pal/unix/stack_overflow/handler_signal.rs.html) has them, asked of each system by calls of
  its own and kept for each thread. What a fault is told on is 64 KiB of pages for each thread, of which none is touched before. Cost: two system calls more as
  a thread starts, and two as it ends.

## Its tests and scripts

- **What holds a package to another program stands in the package's `tests/`**: `<name>.py`, and beside it a folder `<name>/` with the programs it runs, `ours/` being
  what is written over the package and `peer/` the other one. A name says what is done: `compare` gives both the same made inputs, `connect` has them speak with each other. The packages there are members of the
  workspace, so the gate checks them, and jobs of CI run the scripts, as a developer's machine needs neither Go nor the network for the gate. Cost: a mistake that only
  the comparison finds is told by CI alone. What the scripts do alike is in [`tests/peers/`](../tests/AGENTS.md). Refused: a folder of each package in `tests/` at the root,
  by which what holds a package lies far from it, among the cases of the compilers; the same in `src/`, which a program that names the package reads.
- **What they compare with is fetched by its job, at a commit it names**, and not kept here. Who names `std` fetches every file
  of a commit, and Wycheproof's are 34 MB.
- **A script that writes a file of a package is in the package's `scripts/`**, and in `library/scripts/` where it writes for several: `unicode.py`, and `upstream.py`, which writes none. The file says which script
  wrote it.

## What is translated

- **`crypto` and `tls` are packages in this folder**, so what they need of `std`, of `core`, of the compiler or of each other is one commit with them, and a change
  of the compiler by which a secret decides a branch fails the CI of that change. Go has [`crypto/tls`](https://pkg.go.dev/crypto/tls) beside its compiler, and Zig
  its [`std.crypto.tls`](https://ziglang.org/documentation/master/std/). Refused: a repository of their own, by which a change of `std` that they need is two
  commits, and what the compiler makes of them is seen after its release. Cost: [one tag is the version of all](../docs/DESIGN.md#packages), so a mended hole is a
  release of `std` and of the compiler, as Go's [minor ones](https://go.dev/doc/devel/release) are.
- **Neither is a part of `std`**, so a program that names neither checks none of their lines.
- **A translation has no audit, and says so.** The README in its folder names the source, its commit and its audits, and that nobody has audited the
  translation.
- **It keeps to its source**: the same files, functions, names and order, so a reader compares the two side by side, and a change there is carried over. What
  differs, as a slice for a pointer or a named result for two, is listed in the README with its reason. Refused: code as Hype would have it, which nobody
  can compare.
- **It is held to more than its source's tests**: those run with the workspace's, and vectors, made inputs, other programs at the other end and Valgrind in a
  [job of CI apart](../tests/AGENTS.md).
- **The license is that of the source**, whose text each folder has, and the README of the repository names them.

## Tasks

`std.tasks` is what an `async` `main` runs on. A `Scheduler` has a `Worker` for each processor, each with a `Queue` of the
tasks that are ready and the `Timers` of those it ran, and there is a `Pool` of threads for what does not wait. Which worker
waits and which is called is `Idle`'s to say, which asks the system nothing, so a test drives it over chance. A task lies in the frame of who waits for it,
and all that waits goes on by `Task.call`.

- **`join`, `race`, `timeout` and `blocking` are functions of the effect over its operations**, as `join` and `each` are of
  `Threads`: a generic operation has no place in the effect's table. A closure an implementation did not run, or a result it
  did not give, is a panic. An implementation is `std`'s alone, as nobody else can run a `Job`. `join` and `race` are the two ends of one operation for two closures,
  `both`, which needs no memory. Refused: one for a slice of them, as `each` is for a list whose length the program computes.
- **`timeout` runs its closure in the task it is called in**, and a timer marks what waits in it as stopped. So the closure is
  not asked to be `Send`, and may use the caller's arena. Refused: a task beside a `sleep`, as a `race`.
- **`timeout` hands back an `Ok` however late, and an error that comes once the time is up is `TimedOut`**, by the error's
  `From[TimedOut]`. So one `?` is enough, the value may be must-close, and its own end is told from a stop that came from
  outside, which stays `Stopped`. As
  [Trio's `fail_after`](https://trio.readthedocs.io/en/stable/reference-core.html#cancellation-and-timeouts) raises only where work
  was cut short. Refused: a late success dropped, as [Tokio's](https://docs.rs/tokio/latest/tokio/time/fn.timeout.html), by which
  no deadline stands around what opens a socket. Cost: an error with a place for it, and no closure that gives anything but a
  `Result`.
- **With no time a `timeout` stops its closure as it first waits, and not before**, or once it has done as much as fits in a turn, so a program learns what
  has come by now, as whether a kept connection was closed. Its timer is set as the turn ends. As
  [Tokio's](https://docs.rs/tokio/latest/tokio/time/fn.timeout.html), which asks the closure before the time. Refused: a timer like any other, by which one
  in 128 of them ended before it began; a second form of each operation that does not wait, on every system.
- **`Tasks.each` runs a number of tasks that changes, with a bound**, and an item is an argument of its closure, so it may be
  must-close. Refused, until a program has tasks that differ: a group to start tasks in, as
  [Trio's](https://trio.readthedocs.io/en/stable/reference-core.html#nurseries-and-spawning) and Swift's, an allocation a task and
  [no bound](https://github.com/swiftlang/swift-evolution/blob/main/proposals/0381-task-group-discard-results.md).
- **Each place of `each` has a copy of the closure, byte for byte**, as a closure runs one call at a time, in the room it has for its
  run. What it captures is `Sync` and only read, and the copy ends nothing. The next item takes the place of one whose run has ended, so
  a server asks for memory only as more connections are open at once than ever before.
- **`Net.serve` is `each` for a library that hands what it has opened to its caller**, as a server does each request. The type of its closure
  declares `dyn Clock`, `dyn Net`, `dyn Random` and `dyn Tasks`, as what is handed over holds the library's own, which the caller's closure may ask by
  [no other way](../docs/DESIGN.md#side-effects). It is here as a closure is copied by `unsafe` alone, which `hype.http` has none of, and `Net`'s as what is
  handed over is of `Net`, so that `tasks` names nothing of the network. Each place has a copy of that closure too, and none is made for an item. Refused: those
  effects in the type of `each`, by which every closure is called through a table; a closure that makes one for each request, which could capture nothing by
  reference; a trait for a handler, by which each server is a type.
- **A group of tasks belongs to the scope it was opened in**, so a `timeout` around the `accept` of a server that `each` runs stops that
  alone, and one around the `each` stops every connection.
- **A `Channel` declares no effect, as a `Mutex` does not**, and hands a value from task to task where one waits, so each is served
  in the order it came. A value in it is not must-close, as one that nobody received is dropped with the channel. Refused: one with no
  bound, which hides that the receiver is slower; a value given back where `send` failed, more for each caller to take apart.
- **`try_send` of a `Channel` waits for nothing**, and gives the value back where it is not taken, as [Tokio's](https://docs.rs/tokio/latest/tokio/sync/mpsc/struct.Sender.html#method.try_send).
  So a turn is a channel of one: who takes the value out has it, and puts it back also where its task was stopped, when each wait fails.
- **`try_receive` of a `Channel` is the same for who takes, and gives an `Option` that does not tell a closed one from an empty one.** Who has to know asks
  `receive`. Refused: a `Result` with a case for each, as [Rust's](https://doc.rust-lang.org/std/sync/mpsc/enum.TryRecvError.html), until a caller tells the two
  apart.
- **`Leases` keeps what must be closed behind a `&`, as the open connections of a client**: a lease is one use of a value, the last to end one of
  a value that is retired is given it to close, and `close` hands out what is left. It is `unsafe` once for all, as no list holds a must-close
  value and none can be shared but by who outlives its users. Refused: an `Arc`, a second way to own a thing, by which nobody sees who closes it; a `Vec`
  that takes what is must-close, whose own end would lose it. Cost: an allocation for each value, and one that is looked for is found by asking each. `find` tells how many leases a value has, so a pool
  needs no mark of its own beside the count. Refused: a method of `Lease`, which tells it once the choice is made.
- **A `Monitor` is a value that a task waits at until it is in some state, which the waiting task states as a closure**, as the connection of HTTP/2 that a hundred
  requests share. Whoever changes the value asks the closures of those that wait, so none misses a change or wakes for nothing, and what is waited for is
  taken in the same moment. It is Brinch Hansen's [`await`](https://dl.acm.org/doi/10.1145/361932.361937) of a monitor, and Tokio's
  [`wait_for`](https://docs.rs/tokio/latest/tokio/sync/watch/struct.Receiver.html#method.wait_for), whose waiters each wake to look. Refused: a channel beside a
  `Mutex` for each task that waits, by which the two are kept in step by hand; a condition variable, whose wait has to be asked again in a loop. Cost: a
  change asks each closure there is.
- **The 128th operation in a row that has not waited ends the turn as it starts, however the others ended**, as
  [Tokio's budget](https://docs.rs/tokio/latest/tokio/task/coop/index.html), so what is always ready does not starve the others.
- **`join` stops neither where one fails**, as `Threads.join` does not. Refused, until a program needs it: one that stops the
  rest at the first error, as Swift's and Trio's groups.
- **`sleep` is an operation of `Tasks`.** Refused: of `Clock`, whose file the bootstrap needs, so it can hold nothing
  `async`; an effect of its own, which a test gives another in the place of.
- **`Tasks.blocking` has 512 threads at most**, as
  [Tokio](https://docs.rs/tokio/latest/tokio/runtime/struct.Builder.html#method.max_blocking_threads), and more wait their turn. They
  are not counted among the processors' threads, as most wait for the system. A stop does not end one, so it gives no `Stopped`.
- **A task goes on on whichever thread is free, and its frame stays where it is.** Refused: a task that stays on its worker,
  which gives the network one core. Cost: what tasks share holds a `Mutex`.
- **The task of `main` alone stays on one thread, the first**, which runs others while that one waits, as `main` may use an
  effect that is not made for sharing. Cost: `main` may wait for a task that computes there.
- **A task that another wakes is run next by the same worker**, once that one waits, 3 times in a row at most, and is any worker's to run once
  the other has done 8 more operations. As [Tokio's slot](https://docs.rs/tokio/latest/tokio/runtime/index.html#multi-threaded-runtime-behavior-at-the-time-of-writing).
  Refused: a worker called for each task that is woken, [four times as long](../docs/research/2026-12-23-async.md#two-tasks-by-turns) for two that
  hand a number to and fro. Cost: one that computes with no operation holds the one it woke up while other workers are idle. What is no
  `async` function does not know its worker, as `Monitor.lock`, `try_send` and `close`, so for what these wake one is called.
- **`join` calls a worker for its second half alone**, as the task that asks ends its turn at once and so runs the first. Refused: none, by which two that compute
  would run one after the other.
- **Each worker has a queue, and one with nothing to do takes half of another's**, 128 at the most, as the lock is held meanwhile. As Go's and Tokio's. Refused: one queue for
  all, which Go [rejects](https://github.com/golang/go/blob/go1.24.0/src/runtime/proc.go) as it "would inhibit scalability". A
  queue is a list through the tasks themselves, so nothing is allocated for a wait or a wake.
- **A worker is started when a task is ready and none is idle**, up to the number of processors, in one count with `Threads`. One
  that waits gives its place back, so `Threads.join` in a task finds it. While one that was called looks for work, no other
  is, as in Go and Tokio: the last to find some calls the next, also for what another that found some before it left. A program that never waits starts none.
- **The threads live until the program ends**, as Windows cancels what a thread asked for when it ends.
- **One idle worker waits in the `Poller`, for the sockets and the first timer, and the others until they are called**, so an event
  or a time that is up wakes one. It runs what it wakes itself, calls another only where that is more than one, and has the next of those that wait
  take the poller meanwhile: a second thread, and 2.2 µs for a message where nothing else runs. Where every
  worker is busy, each looks at both every 64 turns, as
  [Tokio's `event_interval`](https://docs.rs/tokio/latest/tokio/runtime/struct.Builder.html#method.event_interval) has it. One has the
  poller at a time, as what ends a wait there ends that of one, and with two it could be the wrong one.
- **A thread that the system refuses is asked for again by the next call for a worker**, and not by the round that follows the refusal, so a limit that
  is lifted later is no loss for good. Refused: no more threads after the first refusal, by which a server runs on those it had. Cost: a call that
  fails for each task made ready while no worker waits.
- **A task that is called while its turn has not ended is run again after it**: its state says so, and no lock is held for a
  turn. Who calls one holds the lock that the task takes before it leaves what it waits on, so none is called that has ended.
- **What waits looks again each time it goes on**, at what it waits for and at whether it is stopped, so a call for no reason
  does no harm.
- **A `World` runs tasks in an order left to chance, and its clock jumps to the next timer once all wait**, so a server is tested in a
  hundred orders by `@cases(100)`, and an hour's timeout takes no time. It is a `Scheduler` with one worker and a loop of its own, which `Random`
  alone tells what to do: so a failure repeats, and is made smaller towards zeros, the order that the tasks became ready in with nothing late. As
  [FoundationDB](https://apple.github.io/foundationdb/testing.html) and [turmoil](https://github.com/tokio-rs/turmoil) do. Refused: the clock
  alone, as Go's [`synctest`](https://pkg.go.dev/testing/synctest), by which nothing decides the order and a server needs a `Net` of
  each test's; a seed of the world's own, and a schedule printed to be run again, as
  [Shuttle](https://github.com/awslabs/shuttle)'s; every order in turn, as [Loom](https://github.com/tokio-rs/loom), whose number grows past any
  test's time. Cost: who forgets `with Clock` reads the real one, and nothing says so.
- **A turn in a world has 128 operations, halved 0 to 7 times by chance**, so tasks are parted where nothing waits too. A race between two atomic
  operations is not found.
- **A world's network is one machine's that has every address, in memory**, for TCP, UDP and paths. What is sent is late, in pieces, and with
  a `Weather` that says so cut, lost or there twice. It holds a program to the strictest of the systems: who closes an
  end with bytes left to read has the other lose what it had not read. What is sent takes 10 µs at the least, so a task that asks over and over
  has time pass. Refused: none for the least, by which a `timeout` around such a one never ends. Cost: one that asks nothing of the network and
  never waits holds the clock still.
- **What a world does not have is a panic that says what to put in the place**: the system's sockets and requests to stop, by which the clock would
  stand still or jump past what comes. `Fs`, `Threads` and a child are the system's there too. `Tasks.blocking` runs its closure where it stands, as
  another thread would bring an order that nobody picks.
- **`World` is for a program as for a test**: a game may run its rules so.
- **Where every task waits for another, the program panics**, as Go's
  [`checkdead`](https://github.com/golang/go/blob/go1.24.0/src/runtime/proc.go): no timer is set, and no other thread works.
- **A timer lies in the frame of who waits for it**, in a heap through those frames, as
  [libuv's](https://github.com/libuv/libuv/blob/v1.49.2/src/heap-inl.h). Each worker has a heap of its own, as
  [Go's](https://github.com/golang/go/blob/go1.24.0/src/runtime/time.go) processors have, and shows the time of its first to the
  others. Refused: one heap for all, by which a `timeout` around each read
  [cost 40%](../docs/research/2026-12-23-async.md#an-echo-server-measured) of a server's speed, and now 13 to 20%.
- **A worker waits by a futex on Linux, a semaphore of `libdispatch` on macOS and an event on Windows**, as
  [Rust's `Parker`](https://github.com/rust-lang/rust/tree/1.84.0/library/std/src/sys/sync/thread_parking) does on macOS. Refused:
  a wait on an address there and on Windows, for the reasons a lock is none.
- **The scheduler is made as it is first asked for**, by the entry of an `async` `main` or by `Net.listen`, and its place is one of the
  words the program starts with, as those of `Env` are: a socket is opened and closed in plain code, where no task says whose it is.

## Requests to stop

`std.signals` is the effect `Signals`, and `tasks/requests.hype` what it is on each system.

- **`Signals.listen()` gives a must-close value, and while one is open a request to stop ends each wait on it and does nothing else.** `close`
  gives the system its own way back, so a second Ctrl-C ends a program that hangs as it cleans up. As Go's
  [`NotifyContext`](https://pkg.go.dev/os/signal#NotifyContext). Refused: a wait alone, as
  [Tokio's](https://docs.rs/tokio/latest/tokio/signal/fn.ctrl_c.html), which takes Ctrl-C for the rest of the run with no word; tasks stopped
  unasked, by which one that never waits cannot be ended.
- **A request is one thing on each system**: Ctrl-C, a service manager's, and the terminal closed. That is `SIGINT`, `SIGTERM` and `SIGHUP`, and on
  Windows Ctrl-C, Ctrl-Break and the window closed. How Windows asks a service to stop is another way, not covered. Refused: `SIGHUP` as a word to
  read the settings anew, which Windows does not have; which of them it was, until a program needs it.
- **A request stays made**: each `wait` on that value returns at once from then on, whoever asks and however often. Refused: a wait that uses it up,
  as Tokio's, by which a server that took a connection at that moment waits for ever. Cost: a prompt that takes many Ctrl-C opens a new value for
  each.
- **One that was ignored as the program started stays so**, as [`nohup`](https://pubs.opengroup.org/onlinepubs/9799919799/utilities/nohup.html)
  has it.
- **Linux has a handler that ends the wait of the poller, macOS tells of the signal in its `kqueue`, and Windows calls a function.** Refused:
  `signalfd`, for which every thread has to hold the signal back, those of a C library too. On macOS a handler that does nothing keeps the
  system from ending the program. Refused there: the signal ignored, which it then is in a child too.
- **No other call notices it, nor a signal whose handler a loaded library has**: the handlers have `SA_RESTART`, and a call that one without it
  cuts short is begun again, as [Go does](https://github.com/golang/go/issues/38033), with a wait for a child, which [never is by
  itself](https://man7.org/linux/man-pages/man7/signal.7.html). On Linux a child is started with the signals held
  back until it has the system's own way, as it runs in this program's memory.
- **After the window is closed Windows ends the program in 5 s, or as soon as the function it called returns**, so that never does, as
  [Go's](https://github.com/golang/go/blob/go1.24.0/src/runtime/os_windows.go).
- **Who waits for a request waits for the outside, as for a socket**, so it is no "every task waits". Cost: tasks that wait for each other beside it
  are not told of.

## The network

`std.net` is the effect `Net`, whose sockets are records of the scheduler, `Source`. `net/calls.hype` has the calls of each system,
none of which waits; `net/socket.hype` what is one for all; `net/readiness.hype` what waits on Linux and macOS, and
`net/completion.hype` on Windows; `net/names.hype` which addresses a name is of.

- **What waits is `async`, with no plain twin, and files stay plain.** No file is waited on with
  [epoll](https://man7.org/linux/man-pages/man2/epoll_ctl.2.html), so an `async` `Fs` is a pool of threads nobody named, and makes
  every program that opens a file `async`. Refused: both forms of what waits, a library above them written twice.
- **`TcpListener`, `TcpStream`, `UdpSocket`, `UnixListener` and `UnixStream` are must-close structs over a number and the `&dyn Net` that made it**, as `File` is over `Fs`. `close`
  neither waits nor fails, and `stream.finish()` says that no more is written; one whose other end is gone has none to tell, and gives no error,
  as [tokio](https://github.com/tokio-rs/tokio/blob/tokio-1.48.0/tokio/src/net/tcp/stream.rs)'s `shutdown_std` does. A stream a listener gave is closed before that is.
- **`read` and `write` take `&self`, so one task reads while another writes.** Two that read one socket at once take turns, in the
  order they came. `write` writes every byte, and one that was stopped has written some, so the stream is then only closed.
- **`write_some` waits until the system takes at least one byte and gives how many**, as [Rust's
  `write`](https://doc.rust-lang.org/std/io/trait.Write.html#tymethod.write). One that is stopped has written nothing, so whoever shares a connection
  goes on from there. On Windows it asks for room by the call that [libuv](https://github.com/libuv/libuv/blob/v1.x/src/win/winsock.c) and
  [mio](https://github.com/tokio-rs/mio/blob/master/src/sys/windows/afd.rs) go by, and then writes at once, since a write that waits there may have sent some where it is
  stopped. Refused: `ProcessSocketNotifications`, which starts with Windows 10's build 20348. Cost: a second call beside `write`, whose number a caller may forget.
- **`try_write` waits for nothing, and gives 0 where there is no room or another task writes**, for a last word that is no reason to wait. The name is
  [Tokio's](https://docs.rs/tokio/latest/tokio/net/struct.TcpStream.html#method.try_write), which gives an error there. Refused: that error, which each caller
  would turn into 0; a `write_some` with a mode, as that is `async` and this is not.
- **A lack of memory for a socket is `OutOfMemory`**, which a server waits out as it does `TooManyOpen`. Refused: told as that, whose cause is another.
- **Linux waits by epoll, macOS by kqueue, each told of a socket once, by its edges**, as
  [Go](https://github.com/golang/go/blob/go1.24.0/src/runtime/netpoll.go). An operation asks the system first and waits only
  where there is nothing yet. Refused: `io_uring`, which Docker's
  [default profile blocks](https://docs.docker.com/engine/security/seccomp/), so a second path is needed beside it. Cost: a system
  call for each read.
- **The oldest Linux for a task that waits is 5.11, for
  [`epoll_pwait2`](https://man7.org/linux/man-pages/man2/epoll_wait.2.html)**, which takes the time to the nanosecond, as a `sleep` has it.
  Refused: `epoll_wait` as well, a second way that rounds a time up to the millisecond, or a `timerfd` set for each wait.
- **A sleep on Windows ends by a timer of its own that tells the completion port**, a
  [waitable timer](https://learn.microsoft.com/en-us/windows/win32/api/synchapi/nf-synchapi-createwaitabletimerexw) of high resolution tied to it by
  `NtAssociateWaitCompletionPacket`, as in [Go](https://github.com/golang/go/blob/go1.24.0/src/runtime/netpoll_windows.go): the port's own time is of ticks
  of 15.6 ms, by which 100 sleeps of 1 ms took 1.6 s. The port's time stays above it, for a system before version 1803 and where the timer of the last
  wait is on its way. Refused: `timeBeginPeriod`, which has the whole system tick faster.
- **Windows waits by a completion port, into the program's own buffer.** One that is stopped is canceled and
  [waited for](https://devblogs.microsoft.com/oldnewthing/20110202-00/?p=11613), so the system never writes to a buffer that is
  gone. A future that can be dropped has to copy.
- **On Windows a connection is made by
  [`ConnectEx`](https://learn.microsoft.com/en-us/windows/win32/api/mswsock/nc-mswsock-lpfn_connectex)**, which tells the port, as
  [Go's](https://github.com/golang/go/blob/go1.24.0/src/internal/poll/fd_windows.go) are. It is asked for by its number each time, a call that
  never waits, so nothing keeps it. Refused: a thread of the pool that waits for `connect`, of which there are 512 at most. Cost: the socket is given an address first, so all the connections of a machine share
  its ports, where `connect` has them for each address it reaches. One to a path is the plain call, which `ConnectEx` does not take and nothing
  says never waits.
- **The record of a socket is used again and its memory never given back**, as an event the system gave before the socket was closed
  may be looked at after. That calls the next one's task for no reason, which does no harm. Refused: a count of the uses beside the
  pointer, as Go's `fdseq`, by which such an event is told apart.
- **A listener at `Address.any(port)` takes IPv6 and IPv4**, as [Go's](https://pkg.go.dev/net#Listen), whatever the system's own default,
  and shows one that came over IPv4 by its plain address. Where the machine has no IPv6 it takes the other alone.
- **A connection to no machine's address is one to this machine**, as [Go's](https://pkg.go.dev/net#Dial): Linux and macOS take it so and
  Windows refuses it.
- **An IPv4 address written as IPv6, `::ffff:192.0.2.1`, is the IPv4 one** from where a program hands it over, in `Ip.parse`, `listen`, `bind`,
  `connect_to` and `send`, so two addresses that lead to one place are equal and are written alike. Refused: two values, as
  [Rust's](https://doc.rust-lang.org/std/net/enum.IpAddr.html#method.to_canonical), whose caller makes one of them where it remembers to.
- **A connection for which this machine has no address or no port is `Unreachable`**, where systems say the same as of a `bind` to another machine's address,
  `NotLocal`, which speaks of an address that the caller named.
- **A small write goes at once, `TCP_NODELAY`**, as Go's, since `write` is given all there is to write.
- **A `TcpStream` asks after 15 s of silence whether the other end is there, again each 15 s, and gives up after 9**, as
  [Go](https://pkg.go.dev/net#KeepAliveConfig) has it unasked, so a `read` from a machine that lost its power ends, with `TimedOut` on every
  system. `stream.keep_alive` changes it or turns it off. Refused: the systems' own two hours; `TCP_USER_TIMEOUT` and its like, which on Linux
  also cut one that lives and reads nothing for that long. Cost: four system calls for each connection, and where what was written has not
  come the system's own bound counts, [13 to 30 minutes](https://man7.org/linux/man-pages/man7/tcp.7.html) on Linux, and `Tasks.timeout` is
  the way to a shorter one. Windows 10, version 1709, is [the oldest that has
  it](https://learn.microsoft.com/en-us/windows/win32/winsock/ipproto-tcp-socket-options).
- **A time of a `KeepAlive` is rounded up to a second, and one out of bounds is a panic**, by the bounds of Linux, the narrowest, on every
  system.
- **Each `UdpSocket` may send to a whole network**, which systems refuse until a socket asks, as
  [Go's](https://github.com/golang/go/blob/go1.24.0/src/net/sockopt_linux.go). Refused: a switch for what the address says. Cost: one sent
  there by mistake is no error.
- **Refused, each until a program needs it**: the sizes of a socket's buffers, which systems choose better by themselves, but for the messages of macOS, where it
  is the longest that may be sent, 9216 bytes unasked; `SO_REUSEPORT`, whose
  meaning differs from system to system; joining a group of receivers; `SO_LINGER`, which
  [Tokio](https://docs.rs/tokio/latest/tokio/net/struct.TcpSocket.html) calls "always incorrect" for its sockets.
- **A listener takes a port whose last connections are not forgotten yet, `SO_REUSEADDR`**, on Linux and macOS as Go's, so a server starts
  again at once. Windows does so unasked, and the option there gives one port to two programs. A `UdpSocket` does not, as
  Linux gives one port to two that both ask for it.
- **A message with too little room for it is `NetError.TooLong` on every system, and lost.** Refused: its start alone, as Linux and
  macOS give unasked and [Go](https://pkg.go.dev/net#UDPConn.ReadFromUDP) passes on, which reads as a whole one.
- **A `UdpSocket` is not told that what it sent reached nobody.** Windows tells it as an error of the next message received,
  which it is [asked not to](https://learn.microsoft.com/en-us/windows/win32/winsock/winsock-ioctls#sio_udp_connreset-opcode-setting-i-t3),
  as the socket has other senders to hear.
- **`Net.connect(heap, name, port)` tries the addresses of a name one after another, of IPv6 and IPv4 in turn, the next after 250 ms or
  a failure**, as [RFC 8305](https://www.rfc-editor.org/rfc/rfc8305#section-5) has it, so a dead IPv6 route costs that much.
  `Net.connect_to` takes an address. Refused: the order of [RFC 6724](https://www.rfc-editor.org/rfc/rfc6724) computed here, whose use
  is to put what cannot be reached last, and that fails at once.
- **A `Connector` opens connections by the `Net` in force where it was made**, for who keeps them beside it, as the effect in force at a later call
  may end sooner, and no signature says that it does not. Refused: a connection opened by whichever is in force and kept anyway, an error of the
  borrow checker's.
- **macOS and Windows are asked for a name, on a thread of the pool, and Linux has a resolver of the library's**, `net/names/`, as an
  executable there holds no outside code: `/etc/hosts`, then the servers of `/etc/resolv.conf` over UDP, and over TCP where an answer
  is cut, as [Go's](https://pkg.go.dev/net#hdr-Name_Resolution). Cost: what only the C library knows, as a name by mDNS, is not found
  there. Both files are read for each name, as a network that changed writes them anew.
- **What the resolver asks goes through an `Exchange`, one question to one server**, so whom it asks, for what and in which order is tested in a `World`, whose
  clock says how long it takes. Refused: the resolver over `Net`, a layer above itself; the test over real sockets alone.
- **Where no server says anything the ends of `search` are passed over**, and the name as it is alone is asked for yet, as each name waits for as long. As
  [glibc](https://github.com/bminor/glibc/blob/master/resolv/res_query.c) ends a search that nobody answers.
- **A question tells that an answer over UDP has room for 1232 bytes**, by [EDNS](https://www.rfc-editor.org/rfc/rfc6891), the size that
  [no network cuts](https://www.dnsflagday.net/2020/), so a long answer needs no TCP. A server that does not understand it is asked again without.
- **An answer of no address by a server that neither knows by itself nor asks others is no answer**, as
  [glibc](https://github.com/bminor/glibc/blob/master/resolv/res_send.c) has it, and the next server is asked.
- **A name has 16 addresses of each kind at the most**, the first of them, on every system.
- **`localhost`, and each name that ends in it, is this machine on every system and in a `World`**, and no server is asked for it, as
  [RFC 6761](https://www.rfc-editor.org/rfc/rfc6761#section-6.3) has it. On Linux the file of hosts goes first.
- **A name whose server answers for one kind of address alone waits for the other to the end**, 10 s unasked, as Go and glibc do. Refused: 50 ms more, by
  [RFC 8305](https://www.rfc-editor.org/rfc/rfc8305#section-3), by which what a program gets depends on how busy a server is.
- **A lookup that is stopped returns at once, and its thread throws the answer away**, as no system ends the call. So what is asked lies
  in a block of its own, and not in the frame.
- **A socket takes IPv6 without a scope**, so `Ip.parse` refuses `fe80::1%eth0`, and a link-local address of another machine is not
  reached. Refused, until a program needs it. The resolver of Linux alone keeps the number of a link beside the address of a server, as routers
  give such addresses for one, and without it a program there finds no name.
- **A name nobody answered for is `NetError.NoAnswer`, beside `NameNotFound`**, as trying again helps with the one and not with the other.
- **What a call of Windows gives is not whether a packet comes for it.** A message with no room is an error of the call and still
  [comes through the port](https://lenholgate.com/blog/2010/01/file-skip-completion-port-on-success-and-datagram-socket-read-errors.html),
  which Microsoft's page of [`WSARecvFrom`](https://learn.microsoft.com/en-us/windows/win32/api/winsock2/nf-winsock2-wsarecvfrom) does
  not tell, so the status the system wrote decides.
- **`Net.listen_at(path)` and `Net.connect_at(path)` are streams between programs of one machine, on every system**, `UnixListener` and
  `UnixStream`. Refused: messages over a path, which
  [Windows does not have](https://devblogs.microsoft.com/commandline/af_unix-comes-to-windows/), and the names of Linux that are no files.
- **`UnixListener.close` leaves the file**, as [Tokio's](https://docs.rs/tokio/latest/tokio/net/struct.UnixListener.html), since another
  program may have made it anew. Refused: to remove it, as [Go](https://pkg.go.dev/net#UnixListener.SetUnlinkOnClose) does unless told
  not to. Cost: a program removes what an earlier run left before it listens.
- **A path nobody listens at is `Refused` whether or not a file is there**, as Windows does not part the two, and so is one where too
  many wait to be accepted, which Linux alone tells apart.
- **A name is refused before it is asked for where systems would differ**: one that ends in a number, `127.1`, which some read as an
  address, one with `:`, `%`, `/` or a bracket, as an address that is written wrong has, and one not in ASCII, whose `xn--` form is the caller's to give.

## Child processes and the standard input

- A program is started as a `Child`, as in [Rust](https://doc.rust-lang.org/std/process/struct.Child.html), Go and Zig,
  so one may serve in the background. Refused: one call that ends with the child, as Swift's `Subprocess.run`; events of
  several children in one loop, beside the one of `Tasks`. Cost: several children at once are read by a thread
  each.
- A `Child` is `@must_close`, ended by `wait` or by `stop`, which kills it: one that is forgotten does not compile,
  where Rust's runs on. One that may not be killed, as a program that runs for another user, comes back in the error of
  `stop`, so it is still waited for. Refused: to wait for it unasked, which may last for ever. Asking a child to end waits for its first user. Cost: a program that panics leaves its children
  running.
- `read` gives the next piece of either output, so one thread reads both and no closure of `Threads` waits for another.
  Refused: a file for each output, where reading one to its end leaves the other's pipe full. `wait` drops what is left,
  so a child whose output nobody asked for ends too, where Rust's `wait` may last for ever.
- The outputs end when the child does, after all the child itself wrote. Refused: once each pipe is closed, as in Go and
  Rust, where a program the child left behind [holds the reader for ever](https://go.dev/issue/23019). Cost: what such a
  program writes later is not heard.
- `read` takes an `Instant` it returns by, and is then `Late`, whether or not there is something to read. Refused: a
  `Duration`, which starts again with each piece.
- `Streams` is `Shared` or `Read(input)`: this program's three streams, or an input of the bytes given and both outputs read. Refused: each
  stream chosen by itself, and writing to a child's input as it runs, until a program needs one.
- An input has 65,536 bytes at most, what a pipe holds on macOS and Windows, and more is an
  `InvalidArgument`. So all of it is there before the child starts, and neither `start` nor `read` waits for the child to take it. On Linux it is a file in
  memory, as [a new pipe of a person with many is small](https://man7.org/linux/man-pages/man7/pipe.7.html). Refused: the
  rest written by `read`, which then has the input to keep, and by a thread; a file on a disk.
- **A program has its three standard streams from its start on each system**: one it was started without has nothing and keeps nothing, by
  `/dev/null` or `NUL`. So no file it opens has a stream's number, and a service of Windows may print.
- **A stream that another program set not to wait is waited for**, as a program that shares it with this one does so for both. Refused: the error of the system,
  by which `Out.print` ends a program for what another did.
- A child gets the files it is told and no other, on each system, whatever other threads open meanwhile.
- `program` is a path from this program's folder, whatever `folder` the child gets, and is a file's as it stands:
  Windows adds no `.exe`. Refused: a bare name looked for in `PATH` by the same field, which Windows looks for in the
  current folder first. `find_program(heap, name)` looks through `PATH`, whose folders may stand in quotes on Windows, and adds the `.exe`, and passes over a folder
  that is not named from the root, as Go's [`LookPath`](https://pkg.go.dev/os/exec#LookPath) refuses one.
- The `folder` a child gets on Windows is made whole and never marked, which [it does not take there](https://bugs.python.org/issue36213), and
  one of more than 258 units is an `InvalidPath`. Cost: `hype test` runs no test of a package in such a folder.
- A child has this program's environment, and `vars` adds to it or takes the place of a variable there, or takes one away by no value. Refused: an
  environment written whole, by which who sets one variable forgets another, as Windows starts little without
  `SystemRoot`; a list beside `vars` of those taken away, where a name could stand in both.
- `Ended` is `Exited(status)`, a `u32`, or `Killed(signal)`, which Windows never gives: a crash there is a status. Where
  nothing ran, `start` gives an `IoError`; where the system kept no status, as for a program started with its children's
  ends ignored, `wait` and `stop` do. Refused: a status made up.
- A `.bat` or a `.cmd` is an `InvalidPath`: `cmd.exe` splits arguments by [rules no quoting
  meets](https://blog.rust-lang.org/2024/04/09/cve-2024-24576/). Refused: quoting that is right most of the time.
- The standard input is an effect of its own, `In`: `read`, `is_ready`, which says whether a read would wait for who
  writes it, and `read_text(heap)` over the first, which reads to the end. A program that has work to do while nobody
  asks it anything, as a server of an editor, asks the second between two pieces of it. Refused for that: a thread that
  reads, and stops the work through a word both share, a second thread for a question the system answers. Refused: file
  0 of `Fs`, by which a function that asks a person reads as one that opens files; a part of `Out`, whose every
  implementation would answer it. A line at a time waits for its first user, as it takes a buffer kept between calls.
- A `read` of the input is given room for 4 bytes or more, and less is a panic on each system: a Windows console gives
  characters, and what did not fit would have to be kept with no owner. Refused: the console's bytes in its code page,
  which lose characters.
- **`Processes` names a child by plain numbers, and `Child` is a struct over them**, as `File` is over `Fs`. An
  implementation outside the library makes those numbers, so a wrong one is an error and nothing `unsafe`.
- **Linux lends the child its memory until its program starts**, on a stack of its own, as musl does: 0.3 ms whatever the
  parent holds, where a copy takes 4.6 ms at 400 MB
  ([measured](../docs/research/2026-12-22-child-processes.md)). It takes an intrinsic, `clone_child`, beside `clone`.
  Refused: `clone` with a stack shared by both, which an optimizing backend may break; the thread's entry, which then
  carries the child's code into every program with threads. Cost: the thread that starts a child stops until its
  program has begun.
- **Linux 5.9 is the oldest a child is started on**, which has
  [`close_range`](https://man7.org/linux/man-pages/man2/close_range.2.html): it closes the files this program was itself
  started with. Refused: leaving those open with no word, as Rust and Go do.
- **macOS starts a child by `posix_spawn`, and a `kqueue` says that it ended**, asked by `poll` beside the two pipes, so it is
  one wait with Linux's. A child that ended before it was asked for is not found, and the queue is then made readable
  by hand.
- **Windows starts a child by `CreateProcessW`, with named pipes**, as an anonymous one has no wait. It waits for both by a
  read of no bytes from each, which takes nothing, so no state lives between two calls. What is there is asked of
  [`PeekNamedPipe`](https://learn.microsoft.com/en-us/windows/win32/api/namedpipeapi/nf-namedpipeapi-peeknamedpipe) before and
  after, as a program may write no bytes, which ends such a read too. Refused: `NtCreateNamedPipeFile`, by which Rust
  needs no name, of a second library.
- **What is left of a child's outputs is counted as it ends**, and no more is read, so a program it left behind that never
  stops writing holds nobody. Refused: reading until the pipes are empty for a moment.
- **The interpreter starts no child**, and says so. Refused: answers for three systems' calls, in a compiler that is to
  stay small. What holds the code is `tests/cases/packages/children`, a program that starts itself, and the tests here.

## The log

`log.hype` has the effect `Log` and those of its implementations that need nothing beside it, `log/logged.hype` what a field is, and `log/log_line.hype` a record as a
line for people, which `LineLog`, `FileLog` and `KeptLog` write.

- **`std` has a log from the start**, so that all agree on one: Go had [several](https://go.dev/blog/slog) before its library had one.
- **It is an effect, and a function that logs says `uses Log`.** Swapping it is `with`, for a part of a program or all of it, and a test needs no more. Refused: one
  logger for the process that is set once, as Rust's `log`, which two tests share; an effect that no signature names, the one exception in the language. Cost: the first `Log.debug`
  deep in a program adds a word to each function above it.
- **Fields for all that a request does are put around it**, `with Log = Log.under((request: id))`, so they stand on a library's records too. Refused: a value `log` that is handed on,
  which no library sees, and by which there are two ways to log.
- **Fields are a tuple**, `(path:, status: 200_u16)`, so a name is written once and a wrong one is no text. They stand in the order of their names, as
  [a tuple's do](../docs/DESIGN.md), so the lines of two calls agree. Refused: names and values in turn, as `slog`, where a missing one is found as the program runs; fields in the text alone, which no
  program can search.
- **A field's type has `Logged`**, which says whether it is a number, a `bool` or a text, so that it is one in JSON too. `f32` and `f64` stand apart, as the one is not the other's shortest text.
- **Four levels**, as Go and Zig. Refused: `Trace` and more, between which nobody chooses alike.
- **What is off costs one call**, [2.3 ns](../docs/research/2026-12-26-encodings-log-terminal.md). Its fields are worked out all the same, so what is dear stands under `if Log.is_on(Level.Debug)`.
- **`main` starts with a log on the standard error, of `Info` and above.** A tool's result is on the standard output, and nobody has to set up anything. Refused: none until one is set, as Rust, by
  which the first question is why nothing is shown; the standard output, as twelve-factor has it.
- **One form of line, in a terminal and in a file**, told apart by the color alone. What a reader could take for a part of something else
  stands in quotes with escapes, so [no value makes a second record](https://cheatsheetseries.owasp.org/cheatsheets/Logging_Cheat_Sheet.html).
- **Another form of line is a `LogForm`**, which `LineLog` and `FileLog` are given: that of JSON is [`hype.serial`](serial/AGENTS.md)'s. Refused: a log for each pair of a form and a place, and an effect in
  a package that has a form alone, which each program that names it would have to grant.
- **The level has a color where the standard error shows some**, and the time and the names of the fields are dim, so that what the program says stands out. A file never has any, as the form that a `FileLog` takes has no `Paint`.
- **A record of up to 4 KiB is one write.** A longer one is several, under the lock of a `LineLog` or a `FileLog`. The log a program starts with keeps no state and has no lock, as a
  `@default` has no fields, so there the parts of two threads may mix.
- **A record that cannot be written is lost, and the program goes on.** A full disk ends no server. Cost: nobody is told.
- **The time is the system's own, in UTC**, and no `Clock` in force changes it. No variable of the environment is read: a program takes the level from its own arguments. Refused: `RUST_LOG`, a
  setting that no program's help shows.
- **`FileLog` asks the `Fs` that opened its file**, so [whoever puts it in force](../docs/DESIGN.md#side-effects) says `uses Fs`, and what logs does not.
- **No package of the library logs yet, `hype.http` neither.** Each that does puts `uses Log` on the functions of its callers, and a program has to grant it by `allow_effects`. It waits for
  somebody who misses it.
- **Left out until a program needs one**: files that turn over, sending over a network, records kept and written later, levels for each library, spans with a start and an end.

## The terminal

`terminal.hype` has the effect `Terminal`, `terminal/colors.hype` which colors a stream shows, `terminal/paint.hype` text in them, and `terminal/width.hype` the cells that text takes.
`terminal/screen.hype` has the effect `Screens`, by which a program has each key: `screen/device` is the terminal of each system, `screen/sequences.hype` makes events of its bytes, and
`screen/shown.hype` reads it and puts it back.

- **It is an effect of its own.** Refused: a part of `Out`, whose every implementation would answer it, as `In` is none. A test puts in a terminal of a size.
- **Color is off where the stream is no terminal, `TERM` is `dumb` or not set, or [`NO_COLOR`](https://no-color.org/) is set, and on by [`FORCE_COLOR`](https://force-color.org/)**, both to whatever is not empty.
  `NO_COLOR` wins over the other, as [CLICOLOR](https://bixense.com/clicolors/) has it. A program's own argument comes before all, by a `Paint` made of a `Colors`.
- **A terminal on Windows shows all colors**, as none sets `TERM` there and [each that knows the sequences](https://devblogs.microsoft.com/commandline/24-bit-color-in-the-windows-console/) shows them.
- **`Rgb` becomes the nearest color that there is**, so a program names one color for every terminal. The sixteen with a name follow the theme that a person has picked, so the library's own lines and the compiler's take no others.
- **`Painted` writes nothing but the text where there is no color.** So a line is written once for a person and for a file, and no text of a program holds an escape sequence.
- **On Windows by escape sequences too**, which `Out` turns on in the console, as [Microsoft advises](https://learn.microsoft.com/en-us/windows/console/classic-vs-vt). A console that cannot has no color. Refused:
  the old calls for each color, a second way for consoles before 2016.
- **`cells` goes by each character alone**, by the table that the compiler has for its messages. Refused: a sequence joined by U+200D measured whole, as the crate [`unicode-width`](https://docs.rs/unicode-width) does, which is wrong on each terminal that does not join it. Cost: a family of emoji is counted for each of its members on one that does.
- **`Screens` is an effect beside `Terminal`**, so who asks for a width does not say that it takes the keys, and a test with a width answers for no key. Refused: `Terminal.open`, one effect for both, which the bootstrap
  would [leave out](../compiler/c/AGENTS.md) too, and with it the colors of the compiler's own messages.
- **It is in `std`, as a panic has to put the terminal back.** A panic unwinds nothing, and leaves a shell that shows nothing of what is typed. What a program changed outside itself is a `Change`, whose place is
  [one of the words the program starts with](std/src/platform/system.hype): a panic, a fault and a request to stop that nobody listens to put it back before the program says or does anything more. A program without a `Screen`
  holds nothing of it. No other package can do so, and nothing helps against `SIGKILL`.
- **A panic, a signal and `close` may all put it back at once**: whoever is first does, with no lock and no memory, as a signal comes at any place.
- **What is typed is read by a thread of [the pool](std/src/tasks/pool.hype), for one `next` at a time.** So what is typed after `close` is the next program's, and the system holds what waits, as it does for each program.
  Refused: a thread that reads ahead into a queue, which takes from the shell what was typed for it, and has to be ended; the poller of the tasks, with a way of its own for each system, as Windows' terminal does not go through its port.
- **A `next` that is stopped loses nothing**: it ends the wait of its thread by a byte in a pipe, by an event on Windows, and what it has of a sequence stays. A new size ends the wait so too, by `SIGWINCH`, and the size is
  asked for then. So many sizes at once are one event, and one byte is in the pipe at most.
- **Every key is a sequence that one reader takes, on Windows too**: `ReadConsoleInputW` with the sequences turned on, as that alone tells of a new size. The reader has no system in it, so its tests cut each sequence at each byte.
- **[Kitty's protocol](https://sw.kovidgoyal.net/kitty/keyboard-protocol/) is asked for, and no answer waited for**: a terminal without it passes over that. With it Esc is itself at once, and Ctrl-I is no Tab. Without it an Esc after
  which nothing comes for 50 ms is the key, as [Vim's `ttimeoutlen`](https://vimhelp.org/options.txt.html#%27ttimeoutlen%27). Refused: a question first, by which a terminal that does not answer has each program start late.
- **Shift is in the character**, `A` and no `a` with Shift, as many terminals tell nothing else. What is held is `held`, as `with` is a word of the language.
- **Ctrl-C is a key while a `Screen` is open**, as in [crossterm](https://docs.rs/crossterm/latest/crossterm/terminal/index.html#raw-mode).
- **A line that is printed still starts at the left**, unlike after `cfmakeraw`, so `Out.print` does what it does everywhere, on Windows too.
- **Pasted text comes whole**, up to 1 MiB in one event and the rest in more, so a line end in it presses no Enter. Its lines end with `\n`.
- **The keys come from whichever standard stream is a terminal**, the input first, so `ls | pick` has both. Refused: `/dev/tty`, for which macOS has [no `poll`](https://github.com/crossterm-rs/crossterm/issues/500).
- **A terminal whose `TERM` is `dumb` or not set gives an error**, as sequences would stand there as text. Windows, where nothing sets it, is asked whether it takes them.
- **Left out until a program needs one**: the mouse, lines with a history, a secret typed unseen, a key held or let go, and all that draws. Widgets are a package's, over this. A program that is stopped by `SIGSTOP`
  finds the terminal as the shell left it.

- **It is held to a terminal** by `library/std/tests/terminal.py`, which types at a pseudo one, as a person does, and compares what the program there tells of
  in a file, as the terminal has the rest. It looks at what the terminal was sent, and whether it is as it was after the end, after a panic and after a signal. On Windows it goes by a
  pseudo-console, which has the keys of any terminal and takes the rest for itself.

## The small encodings

`hex.hype`, `base64.hype` and `percent.hype` write bytes and text for another place and read them back, `uuid.hype` makes names. The facts are [here](../docs/research/2026-12-26-encodings-log-terminal.md).

- **They are in `std`**, as the compiler, the language server, `hype.tls` and `hype.http` all need one of them. As Go. Refused: a package of its own, which each of those then depends on for a page of code.
- **What is written is a `Show` over the bytes**, `hex.of(&digest)`. It goes into a line, a `String` or a file with one way to write it, and allocates nothing. Refused: a function that gives a `String`, a second way.
- **One value has one text in base 64.** The `=` have to be there in `Standard` and may not be in `Url`, as tokens have it; bits that no byte has are 0; a space or a line end is an error. Refused: to read it loosely, by which two texts that differ are
  [one value](https://eprint.iacr.org/2022/361). Cost: a text broken into lines is joined first.
- **Base 16 is read in either case**, as people paste both. Two texts of one value are then possible, and a program that compares does so by the bytes.
- **`percent.of` leaves letters, digits and `-._~`, and by `Keep.Slashes` the `/` too**, with capitals after the `%`, as [RFC 3986](https://www.rfc-editor.org/rfc/rfc3986#section-2.3). Refused: the eight sets of the URL Standard, one for each place, of which the wrong one is
  easily picked: what is escaped too much is still read right.
- **A `+` is a `+`.** That it is a space holds in what a form sends alone, which waits for a program.
- **`Uuid.by_time` is the one for the key of a row**, with 12 bits of the time below the millisecond, so those of one thread come in order as far as the clock tells them apart. Nothing is kept between two calls. Refused: a counter, which is state for all of the program.
  **`by_chance` is for an id that shall not tell when it was made.** Neither is a secret, as [the RFC](https://www.rfc-editor.org/rfc/rfc9562#section-8) has it: a token is made by `Random.fill`.
- **No name `Uuid.new`**, by which nobody chooses. Versions 1, 3, 5, 6 and 8 are read and shown, as any 16 bytes are, and not made.
- **A UUID is read with its hyphens, in either case, and in no other form.** Refused: braces and `urn:uuid:`, as [Go's package](https://pkg.go.dev/github.com/google/uuid) reads.
- **`hype.tls` keeps its base 64**, translated and held to its source, which reads keys and looks nothing up by them.
- **Left out until a program needs one**: base 32 and 58, a text written or read as it comes, vector code.

## The folders of a program

`folder.hype` says where a program's settings, data, state and cache lie. The facts are [here](../docs/research/2026-12-26-sqlite-watch-folders-archives.md#a-programs-folders).

- **An enum with one function**, as the four are a closed set and are asked one way. Refused: a struct with all four paths, which fails for a variable that the program does not need.
- **macOS has Apple's places**, as Go's [`UserConfigDir`](https://pkg.go.dev/os#UserConfigDir) and Rust's [`directories`](https://docs.rs/directories/latest/directories/struct.ProjectDirs.html) have, so an app with windows is where a person and a backup look
  for it, and the cache is in none of the backups. The user's choice. Refused: Linux' places there too, as uv and `etcetera` have them; a word by which each program picks. Cost: who works in a terminal finds settings further away than in `~/.config`.
- **The XDG variables count on Linux alone.** Refused: to take them on a Mac where they are set, as [`platformdirs`](https://platformdirs.readthedocs.io/en/latest/api.html) does, by which a program finds its settings or does not by how it was started: one that
  is opened from the Dock has none of a shell's variables.
- **Where a system has one place for several, each has a folder of its own below the program's**, or a file of the settings and one of the data could have one name. On Windows `Config` alone may follow the person to another machine.
- **A path that is not absolute counts as not set**, of `HOME` too, as [the specification](https://specifications.freedesktop.org/basedir-spec/latest/) has it, and so does an empty one. Go gives an error for the first.
- **A missing `HOME` is an error that names it.** Refused: the system's list of users, which needs a C library on Linux; the folder the program runs in, a guess.
- **Nothing is made**, so a program that only looks for settings leaves no empty folder behind.
- **`program` is one name of a folder**, and one with a `/` or a `\` in it is a panic on every system. Refused: an organization and a qualifier beside it, as `directories` asks for, which two of three systems do not use.
- **Left out until a program needs one**: the folder for sockets, `$XDG_RUNTIME_DIR`, which macOS and Windows have none of; those of the whole machine; pictures, downloads and the like.

## Temporary folders, and files that are replaced whole

`temp.hype` has `TempFolder`, and `fs.hype` has `Fs.replace`. The facts are [here](../docs/research/2026-12-26-sqlite-watch-folders-archives.md#temporary-files).

- **A folder is the one temporary thing**, and a file is a file in it. The folder is its owner's alone, so names inside need not be hard to guess and another program can be handed them. Refused: a temporary file of its own, as each library has too, by which there are two types, four questions of who
  removes it, and a path in a folder that all users share.
- **It is made for its owner alone, by a name with 80 bits of `Random`**, and a name that is taken is passed over, 100 times at most. A `Random` that can be guessed costs nothing but tries, as a folder that is there is never taken for ours: so the compiler, whose bootstrap has no `Random` of the
  system's, goes by a `SeededRandom` of the clock.
- **`close` removes all of it and gives no error**, as `File.close`, so `defer` stands alone. Cost: on Windows a file that another program holds stays, unseen.
- **A panic or a kill leaves it there**, as nothing is unwound. The system's cleaner takes it days later. Refused: a list of what to remove, kept for a signal, which is global state and helps against no kill.
- **`TMPDIR`, then `/tmp`**, where it is a path from the root; on macOS the user's own folder where the variable is missing; on Windows what `GetTempPathW` gives, which reads variables of its own. Refused:
  [`GetTempPath2W`](https://learn.microsoft.com/en-us/windows/win32/api/fileapi/nf-fileapi-gettemppath2w), which keeps a service out of a folder that others write to and which not every Windows 10 has: ours is safe there by its rights and its name.
- **On Windows its rights are the owner's, the system's and an administrator's**, as [Python's](https://docs.python.org/3/library/os.html#os.mkdir) of the mode `0o700`. What is moved out of it keeps them, as a file there has the rights it was made with, so the compiler builds an executable in a folder of its own.
- **`replace` takes a closure**, and whether it gives an error says whether the file is replaced. Refused: a `NewFile` with `commit` and `close`, of which a `defer` can call only the one that throws the work away; a second function that takes bytes.
- **It flushes the file before the move.** That is 0.7 ms here against 0.03, and without it a power cut may leave an empty file. On macOS it asks for a barrier, `F_BARRIERFSYNC`, as the order alone matters. Refused: to flush the folder too, by which the *new* file is certain to be there; that is a database's need.
- **The new file is read, written and run by whom the old one was, and a link stays a link**: what it leads to is replaced. So a script stays one that can be run, and settings that are linked from elsewhere stay linked. On Windows the new file has the rights of its folder and is hidden where the old one was, and other
  names of the old file keep the old text on every system.
- **One that the program may not write is not replaced**, though its folder may be written, so a file that a person marked to be read alone stays, as with `OpenMode.Write`. Refused: to replace it, as Go's [`renameio`](https://pkg.go.dev/github.com/google/renameio/v2) does. What is no file is `AlreadyExists`, as in `rename`, or a
  link to `/dev/null` would cost the device; and a link to nothing is `NotFound`.
- **A file that is about to go is none**, though Windows says that there is no right to it, or that it is there and leads to nothing. One that is refused is held and asked for again: where it stays all the same, there is no right to it, and else it is waited for, up to 50 ms. Where a link leads to is asked of links alone. Refused: to ask `RtlGetLastNtStatus` for the reason, as [LLVM](https://github.com/llvm/llvm-project/blob/main/llvm/lib/Support/ErrorHandling.cpp) does, as the bootstrap knows no library but the system's own.
- **`Fs.real_path` opens the file again where the path that the system tells does not lead to it.** Linux and Windows are asked by an open file, and one that was replaced meanwhile is said to be at `a (deleted)` or in a folder of the disk's own.
- **Left out**: a file with no name, `O_TMPFILE`, which is of use once a file is read back from a place in it; a buffer that moves to the disk when it grows.

## Watching files

`watch.hype` tells a program what changed in a folder and below it, and [`examples/rerun`](../examples/rerun/src/main.hype) runs a command by it. The facts are [here](../docs/research/2026-12-26-sqlite-watch-folders-archives.md#file-watching).

- **A path was created, changed or removed**, as Parcel's watcher, chokidar and Deno say it. Refused: the path alone, by which each program that cares asks the disk.
- **The kind comes from what the disk has, held to what was last told, and never from the system's event**, which says only where to look: `watch/tree.hype` keeps for each path its size, the time of its last change and the system's number for it. So the three systems give one answer, what was made and removed
  between two calls is not told, and what was removed and made again is `Changed`. Refused: the events' own kinds, which macOS joins and Linux parts. Cost: `start` looks at the whole tree, 4 µs a path here, and the watch holds some 150 bytes for each; and a write that leaves a file its size within one tick of the disk's clock,
  2 s on a memory card, is not told.
- **What the system lost is found by looking at the root again**, as any folder that came, so a program has no such case to handle. Refused: a case `All`, which each program has to answer and few would try. Cost: that `next` takes as long as `start`.
- **A folder whose event says that it came is looked at whole**, known or not, as it may have been moved out, changed and moved back.
- **On Windows a folder tells of its files at once**, a fifteenth of what it takes to open each. It tells what was so before a file was opened that is written still, so one that seems to be another is opened.
- **A hint counts for the name as the disk writes it**, so on a disk that tells no case apart `a` renamed `A` is `Removed` and `Created`, as on another.
- **A rename is `Removed` and `Created`**, as Parcel's, since the two halves cannot always be paired. A folder that is moved in or out is told with all in it.
- **A folder is never `Changed`**: what is in it is told. A file in the place of a folder is.
- **A tree of 1,000,000 paths at most**, and more is `TooMany`, which on Linux is the limit of the system's watches too and names the settings.
- **`next` waits for 50 ms of quiet, and for 500 ms at most**, as [Parcel's](https://github.com/parcel-bundler/watcher/blob/master/src/Debounce.hh). A save is several events, and a build that starts at the first reads half of it. The 500 are no option until somebody needs one.
- **Start, then read**, in this order, or a change between the two is lost. The documentation says so.
- **A tree is watched whole.** On Linux each folder is, and one that is made is watched first and then listed, so no file in it is missed.
- **The disk is asked on the threads of `Tasks.blocking`**, so a large tree holds up no other task, which is why `start` is `async`.
- **A file is watched by its folder**, so one that an editor moves into its place is told of, and one that goes may come back. Refused: the file itself, as an editor's first save ends that.
- **The program names what is skipped**, as Linux takes a watch for each folder and has a limit. A skipped folder itself is told of. Refused: to read `.gitignore`, a format and a meaning of its own.
- **Links are told of and not followed**, as a tree may lead back into itself; but the path that is given is followed, once, as it starts.
- **`Gone` once what was in the root was told as `Removed`**, and from then on. Refused: to wait for another folder in its place, which each system tells by another way or none. Cost: on Windows a root that is moved elsewhere is `Gone` only as something in it changes.
- **`next` takes the watch as `&mut`**, so two do not wait at one, and nobody closes it meanwhile. One that was stopped or failed loses nothing.
- **Where the system tells nothing, `start` is an error, `NotTold`**: a network's file system, by its type on Linux and by its mark on macOS, and `/proc`. Refused: silence; asking the disk over and over instead, which costs a machine without a word and which a program can do by `Clock` and `Fs.info`. Cost: a FUSE file system
  over a network is not recognized.
- **It is in `std`**, as the sockets' `Poller` waits for it: `inotify` by `epoll`, `ReadDirectoryChangesW` by the completion port, FSEvents by a queue of `libdispatch` that calls a task. Refused: a package with a thread of its own for each watch.
- **In a `World` it is a panic that says what to put in its place**, as `Signals` is.
- **Refused of the systems**: `fanotify`, which needs rights a program has not; `kqueue`, which takes an open file for each file.
