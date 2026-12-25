# core-std: `library/core` and `library/std`

Paths under `core/` and `std/` below are short for `library/core/src/` and `library/std/src/`. "By reading" marks a bug that no run has shown, with
the system that would show it.

## 1. Root causes

- **A path is asked twice.** The library looks at a path, decides, and then acts on the same text, while the thing at the path changes or the system reads the
  text another way. `remove_all` deletes outside the tree, `rename` follows a link, a batch file starts under another spelling, and an attribute is
  taken off a file nobody asked about. The cure is one form: act first or act on an open handle, and ask only after a refusal.

- **Arithmetic on the caller's room and on limits stands inside a system call.** The console read, the resolver, the negative time of a world and the wait of idle
  workers can only be run with a real console, network or thread, so no test holds their edges. Each needs its rule as a function or a type that asks
  the system nothing.
- **Each system's rule is known at the call and not at the boundary.** A stream that does not wait, a signal, an empty message in a pipe, a missing standard stream, a
  sending buffer of 9216 bytes, a mixed IPv4 address: each reaches the program as an error or a wrong answer on one system alone. `platform` and
  `net/calls` have to give one behavior.
- **What the library exports is not built to grow.** An effect cannot gain an operation, enums that a system extends are closed, errors have no place for a timeout, and
  names and shapes differ from sibling to sibling. Each is cheap before the first release and a break after it.
- **A condition on the caller stands in a comment.** Functions that are safe only if a pointer outlives something, a field that a second thread writes, a layout that
  nothing promises: the checker could hold most of these if the types said them.
- **One lock and one wake for the whole program.** Each task made ready wakes a thread, each scope takes one lock, and each wait counts in one word.
  It is right and does not scale.

## 2. Target

### 2.1 Data structures

**`std/platform/console_text.hype`** (new, no condition, so its tests run on every system). It turns what a console gives into UTF-8 in the caller's room.
```
/// Fills `into`, of 4 bytes or more, with whole characters. `read_units` fills what it is handed and gives how many units came.
pub(parent) fn read_console_text(
    into: &mut [u8],
    read_units: &mut fn(&mut [u16]) -> Result[usize, IoError],
) -> Result[usize, IoError]
```
- It asks for `clamp(into.len() / 3 - 1, 1, CONSOLE_PIECE)` units, and for one more where the last is the first half of a pair. `3 * (asked + 1)` bytes are room for
  the worst case from 6 bytes on. Held by the slice, as each byte is written by `into[at]`.
- With 4 or 5 bytes it asks for one unit. A high half is completed by the next unit, or dropped if the next one does not complete it, and that one goes on in its place.
- A half with no other is U+FFFD. Ctrl-Z ends the text as today.

**`std/fs.hype`**: `remove_all` becomes an operation. The call `Fs.remove_all(heap, path)` stays as it is written today.
```
export effect Fs {
    …
    /// Takes away a file, or a folder with all it holds. A link goes, and what it leads to stays, also where another program
    /// puts one in a folder's place meanwhile.
    export fn remove_all(self: &Self, heap: Heap, path: &Str) -> Result[(), IoError]
}
```

**`std/platform/remove_tree.hype`** (new). The one walk for every system. It names nothing below the first folder by a path.
```
pub unsafe fn remove_tree(heap: Heap, path: &Str) -> Result[(), IoError]

struct Removal {
    heap: Heap,
    /// The names of the folders still to go into, each with a zero after it, those of the deepest level last.
    names: Vec[u8],
    /// From the top down to where it is.
    levels: Vec[Level],
    open_count: usize,
}

struct Level {
    /// `None` where it was closed to stay within `FOLDERS_OPEN_MAX`.
    folder: Option[OpenFolder],
    /// Where its own name starts in `names`, and where those of the folders in it start.
    name: usize,
    below: usize,
    passes: u32,
    has_removed: bool,
}

comptime FOLDERS_OPEN_MAX = 32_usize
comptime PASSES_MAX = 16_u32
```
- `open_count <= FOLDERS_OPEN_MAX`, held by `Removal.enter`, the one place that opens. The top stays open until the end, held by `Removal.close_shallowest`.
- Every open folder is closed on each way out, held by one `defer removal.close_all()`.
- A name is one part: not empty, `.` or `..`, and without a separator. Asserted in `Removal.push_name`.

**`std/platform/system.hype`** gains the calls under it, each one `comptime match`:
```
/// A folder held open: a file's number on Linux, a `DIR *` on macOS, a handle on Windows.
@derive(Copy)
pub struct OpenFolder { place: usize }

@derive(Copy, Eq)
pub enum Removed { File, Folder }

pub unsafe fn open_top(path: &Str) -> Result[OpenFolder, IoError]                       // follows no link at its end
pub unsafe fn open_below(folder: OpenFolder, name: &[u8]) -> Result[OpenFolder, IoError] // `NotAFolder` for a link
pub unsafe fn read_names(folder: OpenFolder, from_start: bool, give: &mut fn(&[u8], bool)) -> Result[bool, IoError]
pub unsafe fn remove_below(folder: OpenFolder, name: &[u8], what: Removed) -> Result[(), IoError]
pub unsafe fn close_folder(folder: OpenFolder)
```
`read_names` gives one buffer of names, each with whether it is a folder, and whether there may be more. `platform/windows_folder.hype` (new) has the Windows side.

**`std/tasks/idle.hype`** (new). Who waits and who is to be called. It asks the system nothing and knows no `Worker`.
```
@derive(Copy, Eq) pub(parent) enum At { Signal, Poller }
@derive(Copy, Eq) pub(parent) enum Standing { NotStarted, Busy, Searching, Waiting(at: At, is_settled: bool, after: Option[usize]) }
@derive(Copy, Eq) pub(parent) enum Look { GoOn, Wait(at: At), Dead }
@derive(Copy, Eq) pub(parent) enum Wake { Nobody, Signal(nth: usize), Poller, Start(nth: usize) }
@derive(Copy, Eq) pub(parent) enum MayStart { Yes, No }

pub(parent) struct Idle {
    /// One for each worker, in pages beside theirs.
    standings: *mut Standing,
    count: usize,
    started: usize,
    settled: usize,
    searching: usize,
    is_missed: bool,
    keeper: Option[usize],
    /// The others that wait, the last to come first.
    first: Option[usize],
}

impl Idle {
    pub(parent) unsafe fn new(standings: *mut Standing, count: usize) -> Idle
    pub(parent) fn enter(self: &mut Self, nth: usize) -> At
    pub(parent) fn look(self: &mut Self, nth: usize, is_all_quiet: bool) -> Look
    pub(parent) fn call_any(self: &mut Self, may_start: MayStart) -> Wake
    pub(parent) fn found(self: &mut Self, nth: usize, is_more: bool) -> Wake
    pub(parent) fn not_started(self: &mut Self, nth: usize) -> Wake
    pub(parent) fn give_poller(self: &mut Self, nth: usize) -> Wake
}
```
- A worker is in one standing. The five flags of `Worker` and the seven of the fields of `Woken` that never occur together go. Held by the enums.
- `started`, `settled` and `searching` are the counts of `standings`. Held by one private `set(nth, standing)`, and by a test over chance that counts anew.
- At most one worker waits at `At.Poller`, and it is `keeper`. Held by `enter`, the one maker of that standing.
- `standings` is reached in one private `at(nth)`, which asserts `nth < count`: the only `unsafe` of the file.

**`std/tasks/scheduler.hype`**, what changes:
```
pub struct Scheduler {
    …
    waits: Mutex[Waits],                 // was Mutex[()]
    poller: Poller,                      // now has the one room for events
    // `task_count`, `outside`, `Idle.is_full` go
}
/// What the lock of the scopes and groups guards beside the links that run through the tasks.
pub(parent) struct Waits { task_count: usize }
```
- `task_count` changes only by the `&mut Waits` that the closure of the lock is handed, so `Task.settle` and `Scheduler.end` take that instead of a comment.
- `Worker` gains `outside: Atomic[i64]` and `free_count: Atomic[usize]`, and loses `events`, `next_idle`, `is_idle`, `is_settled`, `is_searching` and `has_poller`.
  Only a worker's own thread writes its `outside`. `free_count` is written under the lock of its queue.
- `Worker` gains `next_task: Option[*mut Task]` under the lock of its queue.

**`std/given.hype`** (new, no `async`, so the bootstrap reads it). It is the place a result leaves an erased closure by, for `Threads` and `Tasks`.
```
pub struct Given[@must_close T] { at: *mut Option[T] }
impl[@must_close T] Given[T] {
    /// `at` is to outlive every `put`, and nobody reads it before the last.
    pub unsafe fn new(at: *mut Option[T]) -> Given[T]
    /// Panics where the place is taken: a closure ran more often than it was asked to.
    pub fn put(self: &Self, value: T)
}
```

**`std/net/family.hype`** (new): `pub enum Family { V4, V6, Path }` with its number on each system. It imports `core` alone. `tasks.source`, `net.address`, `net.raw_address`,
`net.socket` and `net.completion` name it from there.

**`std/net/names/exchange.hype`** (new): one question to one server, so the rules of the resolver run in a `World`.
```
pub(parent) trait Exchange {
    async fn ask(self: &Self, server: Server, question: &Question, into: &mut Vec[Ip]) -> Result[Reply, NetError]
}
pub(parent) struct SystemExchange { heap: Heap }
/// The question as it is sent, where its first part ends, and what it asks for.
pub(parent) struct Question { bytes: Vec[u8], asked_end: usize, record: Record, has_size: bool }
/// A server's address, with the number of its link where the address is of one.
pub(parent) struct Server { address: Address, scope: u32 }
/// What the servers together said of one kind.
enum Asked { Known(ips: Vec[Ip]), Failed, Silent }
```
- `Known` is empty for a name that is not there. `Asked` is private to `resolver.hype`, so a stop is no case of it but the error beside it.
- `ADDRESSES_MAX = 16` of each kind, in `net/names.hype`, kept by the reader of messages and by `Lookup`.
- Not checked: whether a trait's `async fn` may say `uses Tasks`. If not, `SystemExchange` keeps a `&dyn Tasks`.

**`std/time.hype`, `std/date.hype`, `std/clock.hype`, `std/random/handed.hype`**
```
impl Date {
    /// The one way to a `Date`: the calendar, then whether a `Time` can be of it.
    fn checked(year: i64, month: u8, day: u8, hour: u8, minute: u8, second: u8, ns: u32) -> Option[Date]
    export fn weekday(self: Self) -> Weekday
}
@derive(Copy, Eq, Show) export enum Weekday { Monday, Tuesday, Wednesday, Thursday, Friday, Saturday, Sunday }   // std/date/weekday.hype
impl Duration {
    export fn from_s(count: i64) -> Duration // each panics where the count does not fit
    export fn from_ms(count: i64) -> Duration
    export fn from_us(count: i64) -> Duration
}
/// The words it was given, in turn, and then zeros.
export struct HandedRandom { … }
```

**`core`**
```
struct Cursor { run: Option[*mut Run], next: *mut u8, left: usize, size_next: usize }   // arena.hype
comptime RUN_MAX = 0x20_0000_usize
struct Escaper { out: &mut Writer, has_dollar: bool }                                   // fmt.hype, private
pub enum Parts { Number(is_negative: bool, of: Binary), Infinite(is_negative: bool), NotANumber }   // float_text.hype
pub struct Binary { mantissa: u64, exponent: i64, is_near_below: bool }
impl char { export fn is_hidden(self: Self) -> bool }
impl[@must_close T] Option[T] { export fn map[@must_close R](self: Self, value: fn(T) -> R) -> Option[R] }
impl[T: Copy, A: Alloc] Vec[T, A] { export fn refill(self: &mut Self, len: usize, value: T) }               // `clear`, then `resize`
/// Has each value be `zero`, also where nothing reads them after. A copy made before stays, and so do bytes between the fields of a struct.
export fn wipe[T: Copy](values: &mut [T], zero: T)                                                         // mem.hype
impl[T] Mutex[T] { export fn lock[@must_close R](self: &Self, f: fn(&mut T) -> R) -> R }                    // sync.hype
```
- `size_next` is the size of the next common run: it doubles from `RUN_MIN` to `RUN_MAX`. A block that needs more gets a run of its own size, linked behind the current one,
  whose `next` and `left` stay. Before the first run that large one becomes the current one with `left: 0`. So at most `RUN_MAX` lies unused.
- `Escaper` keeps a `$` back until the next piece or `finish` says whether a `{` follows. It is the one user of `put_escaped`.

**Public types of `std`**:
```
export effect Out {
    export fn write(self: &Self, bytes: &[u8]) -> Result[(), IoError]
    export fn write_error(self: &Self, bytes: &[u8]) -> Result[(), IoError]
}
@non_exhaustive export enum OpenMode { …, WriteNew }        // WriteNew: `AlreadyExists` where there is anything, a link too
@non_exhaustive export enum ChannelError { Closed, Stopped, TimedOut }
@non_exhaustive export enum WaitError { Stopped, TimedOut } // tasks.hype; of `Monitor.wait` and `StopRequest.wait`
export struct ChildFiles {
    export process: i64,
    export end: Option[i32] = None,
    export output: Option[i32] = None,
    export error: Option[i32] = None,
    export rest: Option[Rest] = None,
}
impl[T, A: Alloc] Channel[T, A] { export fn try_send(self: &Self, value: T) -> Result[(), T] }
impl[T, A: Alloc] Channel[T, A] {
    /// The next value, if one is there now: of the list, or of who waits to put one in. `None` where there is none, closed or not.
    export fn try_receive(self: &Self) -> Option[T]
}
export effect Net {
    …
    /// Writes the first of the bytes, as many as the system takes now, and gives how many: 0 where it takes none, or another task writes.
    /// It waits for nothing, so a task that was stopped may call it.
    fn try_write(self: &Self, stream: usize, bytes: &[u8]) -> Result[usize, NetError]
}
impl TcpStream  { export fn try_write(self: &Self, bytes: &[u8]) -> Result[usize, NetError] uses Net }
impl UnixStream { export fn try_write(self: &Self, bytes: &[u8]) -> Result[usize, NetError] uses Net }
impl[@must_close T] Leases[T] {
    /// `suits` is told of a value how many leases of it there are. It is asked by one task at a time.
    export fn find(self: &Self, suits: &mut fn(&T, usize) -> bool) -> Option[Lease[T]]
    export fn take(self: &Self, suits: &mut fn(&T) -> bool) -> Option[T]
}
impl[T] Monitor[T] {
    export fn lock[@must_close R](self: &Self, job: fn(&mut T) -> R) -> R
    export async fn wait[@must_close R: Send](self: &Self, take: &mut fn(&mut T) -> Option[R] + Send) -> Result[R, WaitError]    // `Stopped` until batch 13
}
export struct Variable { export name: &Str, export value: Option[&Str] }     // written by driver-2, not here
```

### 2.2 Ownership

```
program's start words
├── owns Scheduler                                  never freed
│   ├── owns workers: pages of Worker               one thread each, never ended
│   │   ├── owns Mutex[Queue]                       shared: others steal
│   │   ├── owns Mutex[Timers]                      shared: a task unsets its timer from any worker
│   │   └── owns free_count, first_ns, outside      written by one side, read by all
│   ├── owns pages of Standing ── borrowed by Idle
│   ├── owns Mutex[Idle]                            thread boundary
│   ├── owns Mutex[Waits]                           thread boundary; taken inside a worker's timers, never round them
│   ├── owns Poller ── owns the room for events     used by the worker that is `keeper`
│   ├── owns Requests ── Mutex[State]               `made` is written by a signal's handler, with no lock
│   └── owns Pool ── Mutex[State]                   512 threads at most
└── owns the argument list of Env                   lives as long as the program

frame of a task
├── owns Waiter, Timer, Group, Operation            handle in a list, taken out under the list's lock before the frame ends
└── borrows &Channel | &Monitor | &Leases           each is a Mutex over its state

Fs.remove_all
└── owns Removal
    ├── owns names, levels                          of the caller's heap
    └── handle OpenFolder                           32 at most, closed by one `defer`
```

| Shared today | Verdict |
|---|---|
| `Task.state`, `Scope.is_stopped` (`Atomic`) | kept: a turn holds no lock |
| `Mutex[Queue]`, `Mutex[Timers]`, `first_ns` of a worker | kept; the count of a queue goes beside them |
| `Scheduler.idle` | kept as a lock, over the type `Idle` |
| `Scheduler.waits` | kept, over `Waits`. A lock for each task is refused until a measurement asks for it |
| `Scheduler.task_count`, a plain field written behind `&` | goes into `Waits` |
| `Scheduler.outside` | goes: a count for each worker, and one in the pool's state |
| `Scheduler.kept_until_ns`, `Poller.is_used` | kept |
| `Requests.made`, `told` | kept: a handler takes no lock. `made` is read again under the lock |
| `Pool`'s `Mutex[State]`, `Request.block`, `Lookup`'s block | kept: a thread in a call nobody can end, and a task that may leave |
| `Source` records | kept: the system may tell of a socket after it is closed |
| Raw pointers into frames (`Waiter`, `Timer`, `Group`, `Operation`) | kept: they make a wait free of memory |
| `Given`, `Half` | become the one `Given` |
| `Channel`, `Monitor`, `Leases`, `Leases.Place.holders` | kept |
| `connect_first`'s `Mutex[Tries]` and two channels, `World`'s `Mutex[Network]` | kept |
| `Atomic`s of `net/pretended.hype` | go with the file |
| `Env`'s `Mutex` in two start words, `shared_word`'s `Atomic` | become plain words behind `lock` and the atomic operations. Two threads can make the list at once, so the lock stays |
| Zeroed pages read as `pools` | kept: they hold a word for the lock and a `bool`, read as such, and no `Mutex` |
| `windows.fill_start`'s flag, `linux_child.Task` between two processes | kept |
| `SeededRandom`'s and `Numbers`' `Atomic`, the count of allocations of a bench | kept |
| `Arena.cursor`, the parents in the nodes of `OrderedMap`, the pointers of its iterators | kept |

No reference count is anywhere in the two packages, and none is added.

### 2.3 Calls

```
Fs.remove_all(heap, path)                                  [fails: IoError]
└── SystemFs.remove_all
    ├── system.remove                                      [I/O: one call]
    ├── system.remove_folder                               [I/O: one call]  only after IsAFolder
    └── remove_tree(heap, path)                            [I/O]            only after NotEmpty
        ├── system.open_top                                [I/O: open]
        └── loop, no recursion
            ├── system.read_names                          [I/O: one buffer] → remove_below(File), push_name(Folder)
            ├── Removal.enter → system.open_below          [I/O: open]   [alloc: Level, name]
            └── Removal.leave → system.remove_below(Folder) [I/O]        NotEmpty: lists again, 16 passes at most

In.read(into) on Windows                                   [fails: IoError]
└── windows.read_console
    └── console_text.read_console_text                     no I/O of its own
        └── closure → ReadConsoleW                         [I/O: 1 call, 2 for a pair that is cut]

Task.call(task)                                            the lock of what it waited at is held
└── Scheduler.put
    ├── Queue.push                                         under the lock of the queue
    └── Idle.call_any → Wake                               under the lock of `idle`
        └── Scheduler.wake(Wake)                           [I/O: a signal or a new thread]  no lock of the scheduler held

Net.resolve(heap, name)                                    [fails: NetError]
├── names.local_of(name)                                   localhost, any case: every system and the World
├── resolver.look_up[E: Exchange]                          Linux
│   └── ask_both → ask → Exchange.ask                      [I/O: UDP, then TCP where it is cut]
└── Lookup on a thread of the pool                         macOS and Windows  [I/O: getaddrinfo]
```

### 2.4 Modules

```
library/core/src/                          library/std/src/
├── float.hype            bits alone       ├── fs.hype, process.hype, env.hype      effect and types
├── float_functions.hype  methods          ├── fs/system.hype, process/system.hype, env/system.hype
├── float_text.hype       text             ├── given.hype
├── elementary/…          names `float`    ├── net/family.hype, net/names/exchange.hype
└── (the rest stays)                       ├── tasks/idle.hype, thread_start.hype
                                           ├── date/weekday.hype, random/handed.hype
                                           └── platform/
                                               ├── system.hype           the one `comptime match`
                                               ├── child.hype            Started, Pipe, Ready, whole_ms
                                               ├── variables.hype        value_of, is_same_variable, each_kept, name_of
                                               ├── console_text.hype, remove_tree.hype, windows_folder.hype
                                               ├── kqueue.hype, utf16.hype
                                               └── linux*, macos*, windows*, posix, …
```
```
fs, process, env, input, out (types, effects) → core
platform.{linux, macos, windows, …}           → fs, process (types)
platform.system                               → platform.*
platform.remove_tree                          → platform.system
fs.system, process.system, env.system         → platform.system, platform.remove_tree
net.family → core      tasks → net.family     net → tasks, net.family      tasks ↛ net
core: float ← elementary ← float_functions    float ← float_text ← fmt
```
`tasks` no longer names `net`: `Tasks.serve` becomes `Net.serve` and `Family` moves. The ring of 39 files falls apart into `tasks` with 20 and `net.calls` with 4.

### 2.5 Decisions

- **`remove_all` is an operation of `Fs`.** Only an implementation can hold a folder open, and `Fs` has no word for one. Refused: operations to open and list a folder by its number, three
  more for every fake and a public promise about handles; a function beside `Fs`, which would remove from the disk where a test has a `Fs` in memory.
- **The walk goes by open folders and follows no link**, as Rust does since [CVE-2022-21658](https://blog.rust-lang.org/2022/01/20/cve-2022-21658.html) in its
  [`remove_dir_all`](https://github.com/rust-lang/rust/blob/1.84.0/library/std/src/sys/pal/unix/fs.rs) and Go in
  [`removeall_at.go`](https://github.com/golang/go/blob/go1.25.0/src/os/removeall_at.go). Refused: a check before each step, which is the defect.
- **32 folders are open at most, and one that was closed is reached again from the top by the kept names.** Rust and Go hold one for each level, which ends at the limit of open files, 256 by
  default on macOS. Refused: `..` with a check of what it leads to, as [`fts`](https://github.com/coreutils/gnulib/blob/master/lib/fts.c), which has no form on Windows; starting over for each folder at the
  bottom, as [Zig's `deleteTree`](https://github.com/ziglang/zig/blob/0.14.1/lib/std/fs/Dir.zig) past 16, which is quadratic. The number is own reasoning.
- **A folder that is not empty after its names are gone is listed again, 16 times at most and only while something went**, as a system may pass over names where the folder changes under the
  reader ([Go issue 20841](https://github.com/golang/go/issues/20841)).
- **On Windows a name below a folder is opened by path and then asked where it is.** The entry is opened with `FILE_FLAG_OPEN_REPARSE_POINT`, `GetFinalPathNameByHandleW` with `VOLUME_NAME_NT` gives its place and that of the
  folder that is held, and it is removed through its own handle only where the one is the other plus the name. A link put in between makes the two differ, which is an error and removes nothing.
  Refused: `NtOpenFile` relative to a handle, as [Rust](https://github.com/rust-lang/rust/blob/1.84.0/library/std/src/sys/pal/windows/fs/remove_dir_all.rs) and
  [Go](https://github.com/golang/go/blob/go1.25.0/src/internal/syscall/windows/at_windows.go) have it: it is in `ntdll.dll`, the C bootstrap links `kernel32.dll` alone and passes over a file that names
  another library, and `fs` must be in the bootstrap. Cost: one more call for each entry, and a tree deeper than 32,767 units is an error. Own reasoning, so it lands only after its race test ran on Windows. If the
  bootstrap ever links a second library, `windows_folder.open_below` changes and nothing else.
- **A half of a surrogate pair with no other is U+FFFD from a console**, as [Go](https://github.com/golang/go/blob/go1.24.0/src/internal/poll/fd_windows.go) has it. Refused: the three bytes of today, which end `read_text`
  with `NotUtf8`; a unit kept until the next read, as [Rust](https://github.com/rust-lang/rust/blob/1.84.0/library/std/src/sys/pal/windows/stdio.rs), as `In` has nowhere to keep it; 6 bytes at the
  least for `In.read`, a promise changed for one system.
- **A file is replaced by moving first and asking after a refusal.** Refused: the check before, which follows a link and is old when the move comes.
- **`change`, which takes the mark "only to be read" off, stays as the way back**, after `ERROR_ACCESS_DENIED` alone, and puts the mark back on a file that has other names.
  [`FILE_DISPOSITION_IGNORE_READONLY_ATTRIBUTE`](https://learn.microsoft.com/en-us/windows-hardware/drivers/ddi/ntddk/ns-ntddk-_file_disposition_information_ex) is asked first. So the oldest Windows stays 1709. Refused: 1809 as the
  oldest, since a file system's driver may lack the flag on a later one too.
- **A child's input is a file in memory on Linux**, `memfd_create`, as [a user with many pipes gets small ones](https://man7.org/linux/man-pages/man7/pipe.7.html). macOS and Windows keep the pipe. Cost: a child sees
  a file and not a pipe, as with an empty input today.
- **The resolver's rules take the exchange as a parameter.** Refused: the resolver over `Net`, a layer above itself; the test over real sockets alone, as today.
- **`told` stays in `Requests`**, since it lets `Scheduler.tell` pass with no lock. The invariant is that whoever waits in line listens past `told`, so `wait` tells before it enters.
- **`World` stays at `std.tasks.world`.** It, `Network` and `WorldNet` name each other wherever it lives, so a move cuts no ring and changes a public path. Refused: `std.world`, a shorter path and nothing more; if the owner
  says so, batch 19 moves it with `Net.serve`.
- **`Net.try_write` gives 0 where another task has the turn to write.** The caller cannot go ahead of what that one began, and waiting is what it may not do. The name is that of
  [Tokio](https://docs.rs/tokio/latest/tokio/net/struct.TcpStream.html#method.try_write), which gives an error there. Refused: that error, a second way to say "nothing now" which each caller would turn into 0; a `write_some` with a mode, as it is `async` and this is not.
- **`Channel.try_receive` gives an `Option` and says nothing of `close`.** Who has to know asks `receive`. Refused: a `Result` with `Empty` and `Closed`, as
  [Rust's](https://doc.rust-lang.org/std/sync/mpsc/enum.TryRecvError.html), until a caller tells the two apart. Own reasoning.
- **`wipe` is handed the zero.** Bytes of zero are no value of every `Copy` type: a reference is one. Refused: an `unsafe trait` for the types that have one, with a list of impls to keep; an `unsafe fn` over any type, whose condition each of 22 callers would repeat.
- **`Leases.find` tells how many leases a value has**, so a pool needs no mark of its own beside the count. Refused: a method of `Lease`, which tells it after the choice.
- **A lack of memory for a socket is `NetError.OutOfMemory`**, a case of its own, as the owner chose in the part of the net libraries. Refused: told as `TooManyOpen`, as both are a room of the system that is full for now.
- **No export serves the test runner.** The driver's area keeps the words and numbers written on both sides, held by a test, as a compiler may meet another `std` than its own.
- **`Clock.now` stays a call of the system.** `DESIGN.md` has one way to Linux and no outside code in a program. A worker reads the clock once a round.
- **No type tells a program's scheduler from a world's.** It was proposed so that a world has no poller to wake. Once no timer is before now, nothing reaches that state, and the type would
  change five files for it. Own reasoning.
- **The words of the program that `std` reads stay words**, used by `lock` and the atomic operations. Refused: a promise in `docs/DESIGN.md` that a `Mutex` and an `Atomic` are valid where every byte is zero, for good and for one user that can do without. Cost: six callers name the intrinsics.
- **The check of `sin`, `pow` and the others against MPFR is in the repository**, `tests/elementary/`, shaped as `tests/crypto/`, with a job started by hand. Refused: a sentence that says how to write it again, as today, when the program is nowhere. Cost: it needs `libmpfr` on the machine that runs it.
- **A version before `1.0.0` promises nothing, and a build still takes the highest one asked for.** "A version only adds" counts from `1.0.0`. As [Go](https://go.dev/ref/mod#versions), where `v0.2.0` may be incompatible with `v0.1.0`. Refused: a break told by the minor number, as [Cargo](https://doc.rust-lang.org/cargo/reference/semver.html) reads it, one more rule for packages; the promise from `v0.1.0`, by which a mistake that the first users find stays for good. Cost: a dependency may be built with a version it was never tried with, and a changed behavior is told by nobody.
- **A task that another wakes is run next by the same worker**, once the waker waits, and is handed to another worker once the waker has done 8 more operations. As [Tokio's slot](https://docs.rs/tokio/latest/tokio/runtime/index.html#multi-threaded-runtime-behavior-at-the-time-of-writing). Refused: a worker called for each woken task, as today, 700 to 1,050 ns a round of two tasks that hand a number to and fro against 190, on a high-end laptop CPU. Cost: a waker that computes with no operation holds the woken one up while other workers are idle, which `docs/DESIGN.md:216` then says.
- **An event may wait up to 1 ms while the worker that had the poller computes, as today.** 9.6 against 11.8 µs a message is too little for a new wait with a time on each system. The sentence of `library/AGENTS.md` that an event "wakes one" is corrected: one runs the task, a second takes the poller. Own reasoning.
- **A wait on Windows is ended by one timer of high resolution tied to the port**, as [Go](https://github.com/golang/go/blob/go1.24.0/src/runtime/netpoll_windows.go) has it since 1.23. Refused: the cost written down, a `sleep` of 1 ms that takes up to 15.6.
- **The clock is not read through the kernel's vDSO**, 11 ns against 91: a second way to Linux and code from outside, both refused by `docs/DESIGN.md`, whose refusal then names this cost. [Zig](https://github.com/ziglang/zig/blob/0.14.1/lib/std/os/linux/vdso.zig) does it in some 80 lines. A worker that reads the clock once a round takes most of the gain for the scheduler.
- **`::ffff:192.0.2.1` is `192.0.2.1`, one value**: `Ip.parse`, `connect`, `bind` and `listen` make the plain one, as a socket's address is made already, and it is shown so. Go's [`net.IP`](https://pkg.go.dev/net#IP.Equal) holds the two equal and prints the plain one. Refused: two values that `==` treats alike, which are shown apart and hash apart; two that differ, as [Rust](https://doc.rust-lang.org/std/net/struct.Ipv6Addr.html#method.to_ipv4_mapped) has them, by which a list that blocks the one lets the other in. Cost: a program that wants the mixed form writes it itself.
- **The resolver of Linux asks a server at a link-local address**, `fe80::1%eth0`, and keeps the number of the link to itself, so `Ip` has none. Refused: the line passed over and `NetError.NoAnswer` where no other is left, by which a program finds no name on a network where every other does. Cost: code for this case alone, and one call of the system for the link's number.
- **A name whose server answers for one kind of address alone waits for the other to the end, as today**, 10 s by default, as Go and glibc do, and `library/AGENTS.md` names the cost. Refused: 50 ms more, as [RFC 8305](https://www.rfc-editor.org/rfc/rfc8305#section-3) advises, by which the addresses a name has depend on time.
- **The two operations of `Out` take bytes, and `Out.print` stays over texts.** Today no program writes a file it did not decode to its output on Windows. As Go's [`os.Stdout`](https://pkg.go.dev/os#File.Write), Rust's `Stdout` and Python's `sys.stdout.buffer`. Refused: a second pair for bytes, two routes and four operations in each fake. Cost: six implementations and some 25 calls change, and a character cut between two writes shows broken on a console of Windows.
- **An enum that a system, a protocol or a later feature may extend is `@non_exhaustive`**: `OpenMode`, `FileKind`, `Streams`, `ChannelError`, `StopError`, `WaitError`; and those that stay closed say so in their comment: `ChildRead`, `Ended`, `Ip`, `Ordering`. The rule goes into `library/AGENTS.md`, and `http` and `tls` follow it. As Rust's [`ErrorKind`](https://doc.rust-lang.org/std/io/enum.ErrorKind.html). `OpenMode.WriteNew` is added. Refused: open unless marked closed, against `docs/DESIGN.md:711`; by taste, as now. Cost: a `_` arm in each match outside.
- **`Tasks` is `std`'s own effect, and a test uses a `World`.** Nobody can implement it today, as a `Job` cannot be run, and the effect says so. Refused: a safe `Job.run`, which is unsound, as a `Job` has no lifetime and could run twice or after its frame. So `Tasks` may gain operations.
- **Each wait has an error for a time that is up**: `ChannelError.TimedOut`, and `WaitError { Stopped, TimedOut }` for `Monitor.wait` and `StopRequest.wait`, as Rust's [`RecvTimeoutError`](https://doc.rust-lang.org/std/sync/mpsc/enum.RecvTimeoutError.html) has a case for it. `Tasks.sleep` stays with `Stopped`, as a `timeout` round it has no use. Refused: as it is, by which each program writes an enum for `Tasks.timeout`.
- **`Ip`, `Address`, `Date` and `http.Method` are read by the trait `Parse`**, as numbers are, each with a small error with `Show`. As Rust's [`FromStr` for `IpAddr`](https://doc.rust-lang.org/std/net/enum.IpAddr.html). `Url` takes a heap, and `ServerName` and `DnsName` borrow their text, which the trait cannot give: they stay. Refused: an `Option` for these four, two shapes for one thing. Cost: some 40 callers go from `else` to `catch`.
- **The names of `std` that change**: `Duration.from_s(5)`, `from_ms` and `from_us` beside `Duration(ns:)`; `Net.serve` for `Tasks.serve`, as it hands over what `Net` opened, which takes `net` out of a ring of 39 files; `INPUT_BYTES_MAX` for `INPUT_MAX`. Refused: `Duration.s(5)`, which reads as a field.
- **Those that stay**: `Net.listen_at` and `connect_at`, as `library/AGENTS.md` decides; `StopRequest`, not `StopListener`; `std.tasks.world.World`, as a move cuts no ring.
- **`Option.map`**, with a plain `fn`, as `bool.then`: over a hundred matches write it by hand, and Rust, Swift and Haskell have it. The refusals of `is_some` and `unwrap_or` in `docs/DESIGN.md` do not reach it, and it is named beside them. Refused: `copied`, a second spelling of `.map(|x| *x)`.
- **`Ord` has a default `cmp`**, by the fields in order and an enum's variants by their place, so `@derive(Ord)` works, as in [Rust](https://doc.rust-lang.org/std/cmp/trait.Ord.html#derivable). Cost: moving a variant changes an order with no error.
- **`char.is_hidden`**: a control character, the byte order mark, or one of the nine that turn the direction of a text. `core` escapes them and the compiler has a copy. Refused: a private second copy.
- **`Vec.refill(len, value)`** for `clear` and then `resize`, which 85 places write as two lines and where a forgotten `clear` is a wrong answer with no error. As C++'s [`assign`](https://en.cppreference.com/w/cpp/container/vector/assign). Refused: a free function in `collections`.
- **`Date.weekday()` and `Weekday`**, as every library of dates has it: `http` computes the day itself and is wrong before 1970. Refused: a division in `http` that rounds down.
- **`HandedRandom`**, which gives the words it was handed and then zeros, of which there are six copies in the tests, two of them outside `std`.
- **The language gives `Hash` to every integer**, as it gives `Eq`, `Ord`, `Show` and `Parse`, by one function of `core` marked `@lang(hash_number)`. Today a `Map[u24, V]` is an error that no program can mend. Refused: impls for ten widths, as today. Cost: both compilers. The ten impls go.
- **A program does not write to a child while it runs, for now**: an input is whole at the start and 65,536 bytes at most, and no program here needs more. `Child.write` and `Child.finish_input`, as Rust's [`ChildStdin`](https://doc.rust-lang.org/std/process/struct.ChildStdin.html), stay possible; it breaks each fake of `Processes`, so it comes before `1.0.0` or by what item 9 of `docs/release-roadmap.md` comes to. Cost: a longer input goes by a file or a socket.

## 3. Questions for the owner

None is open: each answer is among the decisions of section 2.

## 4. Batches

The order is that of the numbers, but batch 26 comes right after batch 4, as other packages wait for it. A change of the shared language goes into both compilers in one batch, with the same texts, and with a case in the shared suites
whose expected files the bootstrap writes. The bootstrap reads `core` and the parts of `std` that `hype` uses, so `hype` is built by it after each batch.

What other parts of the plan take from here:

| Name | Signature | Batch | For |
|---|---|---|---|
| `Channel.try_receive` | `fn try_receive(self: &Self) -> Option[T]` | 26 | net-libs-5 |
| `TcpStream.try_write`, `UnixStream.try_write` | `fn try_write(self: &Self, bytes: &[u8]) -> Result[usize, NetError] uses Net` | 26 | net-libs-5 |
| `ENOMEM`, `ENOBUFS` | `NetError.OutOfMemory` | 26 | net-libs-11 |
| `Leases.find` | `fn find(self: &Self, suits: &mut fn(&T, usize) -> bool) -> Option[Lease[T]]` | 26 | net-libs-12 |
| `Leases.take` | `fn take(self: &Self, suits: &mut fn(&T) -> bool) -> Option[T]` | 26 | net-libs-12 |
| `Monitor.wait`, `Monitor.lock` | `[@must_close R]` | 26 | net-libs-12 |
| `core.mem.wipe` | `fn wipe[T: Copy](values: &mut [T], zero: T)` | 26 | net-libs-19 |
| `Random.below` | unchanged; 128 tries, then a panic | 7 | `crypto` |
| `Date.weekday` | `fn weekday(self: Self) -> Weekday` | 14 | net-libs, the batch of dates |
| `Option.map` | `fn map[@must_close R](self: Self, value: fn(T) -> R) -> Option[R]` | 17 | all |
| `Vec.refill` | `fn refill(self: &mut Self, len: usize, value: T)`, `T: Copy` | 17 | `backend`, all |
| `Variable.value` | `Option[&Str]` | driver-2 | `driver` |
| `Child.write`, exports for the test runner, `read_file` in `std.fs` | not given | | |

#### core-std-1. The console read of Windows stays in its room
Files: `std/platform/console_text.hype` (new), `std/platform/windows.hype`
Needs: nothing      Waits for the owner: nothing
- [ ] `std/platform/windows.hype:672`: `read_console` asks for `(into.len() - 1) / 3` units and one more after a high half, and writes them through a raw `Utf8Writer`. Where the second is no low half, 4 bytes of room get 6, and the 4096 of
      `read_text` get 4098. By reading, on Windows, with a console that gives a lone half. Target: `read_console_text` of 2.1, called with a closure over `read_units`; `Utf8Writer` is not used there.
      Test: a table in `console_text.hype` over units handed out by a script, `(room, units, text)`: `(4, D83D 20AC, "€")`; `(6, D83D 20AC, U+FFFD "€")`; `(4, D83D DE00, "😀")`; `(4, D83D D83D DE00, "😀")`; `(6, DE00, U+FFFD)`;
      `(4096, 1363 of 20AC then D83D then 20AC, 4095 bytes)`, of which 1364 units are asked for first (4096 / 3 - 1); Ctrl-Z after `a` gives `a`, and alone 0 bytes. Each row's room stands in the middle of a larger array whose other bytes stay as they were.

#### core-std-2. `Fs.remove_all` stays inside its tree
Files: `std/fs.hype`, `std/platform/{remove_tree,windows_folder}.hype` (new), `std/platform/{system,linux,macos,windows,kernel32,c,utf16}.hype`, `tests/run/{files,handles}.hype`, `library/AGENTS.md`
Needs: nothing      Waits for the owner: nothing
- [ ] `std/fs.hype:110`: each step resolves the whole path again, and a folder is listed through a link that was put in its place, so a file outside the tree is deleted: seen after 171 tries of a race on Linux.
      Target: the operation `Fs.remove_all` and the walk `remove_tree` of 2.1. `SystemFs` strips separators at the end of the path, as `link/` would be followed, then asks `remove`, `remove_folder` and the walk in turn. A path with nothing there is
      `NotFound`, as now; what is gone below the top counts as removed. Where `open_below` says `NotAFolder`, the name is removed as a file.
      Linux: `openat` with `O_DIRECTORY | O_NOFOLLOW | O_CLOEXEC`, `getdents64`, `unlinkat`, and `statx` with `AT_SYMLINK_NOFOLLOW` for a kind the disk does not tell. macOS: `openat`, `fdopendir`, `readdir`, `unlinkat`. Windows: `GetFileInformationByHandleEx`
      over the held handle, `open_below` as decided in 2.5, `SetFileInformationByHandle` with `FileDispositionInfoEx` (delete, POSIX, also what is only to be read) and `FileDispositionInfo` where a disk lacks it, 50 tries at most for a file that another holds.
      The two fakes, `Memory` and `Disk`, get the operation.
      Test: in `fs.hype`, one thread swaps `tree/a` between a folder and a link to `outside` while another calls `remove_all`, 2,000 rounds: `outside/kept` is there after each. It runs on every system in CI, on Windows with a junction.
- [ ] `std/fs.hype:110`: a tree deeper than a path may be long, and a folder that holds a name which is no UTF-8, cannot be removed at all. Target: the same walk, which takes names as bytes.
      Test: 100 folders of 200-byte names, one in another, made by going down name by name; a file named by the byte `0xff` on Linux. Both are gone after one call.
- [ ] `std/fs.hype:122`: on Windows a folder given with `\\?\` is listed and then fails at its first name, as `join` puts a `/` after it. By reading, on Windows. Target: the walk joins nothing. `core.path.join` follows in batch 3.
      Test: `remove_all` of a folder made as `\\?\…` with one file, in `platform/windows.hype`.
- [ ] Tests that are missing for the function: a link to a folder inside the tree goes and what it leads to stays (`symlinkat` under `@when(test)` in `linux.hype` and `macos.hype`); a folder of 300 names of 30 bytes, more than one buffer; a tree 40 folders deep with
      two files at each level, which passes the limit of 32 open folders.
- [ ] `library/AGENTS.md`: the decisions of 2.5 on the walk, and why Windows is not asked through `ntdll.dll` here.

#### core-std-3. Files: the right one, on every system
Files: `std/platform/{system,linux,macos,windows,kernel32}.hype`, `std/fs.hype`, `core/path.hype`, `std/platform/windows_path.hype`, `tests/target/paths.hype`, `library/AGENTS.md`
Needs: core-std-2      Waits for the owner: nothing
- [ ] `std/platform/system.hype:338`: `rename` follows links to say what `from` and `to` are. A link to nothing cannot be moved, a link to a folder is taken for the folder, a file cannot replace a link to a folder, and on macOS and Windows a folder cannot change the case of
      its own name. Target: `rename(from, to)` of each system moves first with "not where something is", and asks after `AlreadyExists` with no follow: `from` is a folder → `AlreadyExists`, unless both are one folder by their numbers, which is moved; else it moves again and
      replaces, and a folder at `to` is `AlreadyExists`. The check before the move stays for a disk that has no such move. `Moved` and `is_taken` go. Whether `RENAME_EXCL` lets a folder change its case is by reading, on macOS.
      Test: a table in `fs.hype` over `from` and `to` as nothing, file, folder, link to nothing, link to a folder, and what stands at each path after; on macOS and Windows `Foo` to `foo` lists `foo`.
- [ ] `std/platform/windows.hype:307`: `CREATE_ALWAYS` with `FILE_ATTRIBUTE_NORMAL` fails with `NoPermission` for a hidden or a system file. By reading, on Windows. Target: `OPEN_ALWAYS`, then the file is cut to nothing by `FileEndOfFileInfo` where `ERROR_ALREADY_EXISTS` says
      that it was there, as [Rust](https://github.com/rust-lang/rust/issues/115745).
      Test: `windows.hype`: a file made hidden is written over with `ab` after `abc` and reads `ab`, and is hidden still.
- [ ] `std/platform/windows.hype:452`: `change` takes the mark "only to be read" off after any error, and leaves it off the other names of the file. By reading, on Windows. Target: only after `ERROR_ACCESS_DENIED`. A removal asks `remove_opened` of `windows_folder.hype` first, which ignores the mark. The way
      back holds the file open and sets the mark again through the handle where the file has another name.
      Test: `windows.hype`: of two names of one file marked so, `Fs.remove` of the first leaves the second marked; a `remove` that fails as another holds the file leaves the mark.
- [ ] `std/platform/windows.hype:328`: `info` gives `File` for a device and a pipe, or an error for `NUL`. By reading, on Windows. Target: `GetFileType` first; what is no disk's is `FileKind.Other` with the size 0 and the time 0. `driver` rests on it.
      Test: `Fs.info("NUL")` is `Ok` with `Other`.
- [ ] `core/path.hype:68`: `join` puts a `/` after a folder that starts with `\\?\`, where Windows takes no `/`. `volume_len` (`:115`) does not know the mark, so `parent` goes above a share. Target: `join` puts `\` there; `volume_len` counts the mark and the drive or the `UNC\server\share` after it.
      Test: rows in `tests/target/paths.hype`: `join("\\\\?\\C:\\a", "b")` is `\\?\C:\a\b`; `parent("\\\\?\\UNC\\server\\share")` is `None`; `parent("\\\\?\\C:\\a")` is `\\?\C:\`.
- [ ] `core/path.hype:76`: `is_inside("", "C:\\x")` is true on Windows, and `is_inside("/w", "/w//")` is true. Target: an empty folder holds no absolute path, and what follows has to hold a byte that is no separator.
      Test: those two rows beside `("", "/a")`.
- [ ] `std/fs.hype:286`: two tests of files leave their folder where they fail and then fail for good. Target: `@when(test) pub fn emptied(heap: Heap, name: &Str) -> Result[String, IoError] uses Fs`, which every test of files in `std` starts with.
      Test: the tests themselves, run twice with the folder left as a failure leaves it.
- [ ] Test: two `File`s opened by `OpenMode.Append` write `a` and `b` in turn 100 times, and the file holds 200 bytes, none written over.

#### core-std-4. The standard streams
Files: `std/platform/{system,linux,macos,posix,windows,kernel32}.hype`, `library/AGENTS.md`
Needs: core-std-1      Waits for the owner: nothing
- [ ] `std/platform/system.hype:91`: on Windows a program with no standard streams, as a service or a child this library starts with none, panics at its first `print`. By reading, on Windows. Target: `windows.start()` opens `NUL` for each stream whose handle is 0 or -1 and sets it by
      `SetStdHandle`, as `posix` does with `/dev/null`. `inheritable` loses its case for 0.
      Test: the case of closed streams in `tests/packages/children` runs on Windows, by a starter that passes no handles.
- [ ] `std/platform/system.hype:417`: a stream that another program set not to wait gives `Other(11)`, and `Out.print` panics. Target: on `EAGAIN` `system.read` and `system.write` `poll` that file with no end and ask again. The write of a child's input keeps the error where it is a pipe.
      Test: a pipe set not to wait and read slowly takes 200,000 bytes by `system.write` whole.
- [ ] `std/platform/linux.hype:282`, `macos.hype:217`: `read`, `write` and `open` give `Other(4)` where a handler of a loaded library with no `SA_RESTART` cuts them short. Target: `linux.again` and `macos.again`, which repeat while the error is `EINTR`, round those three and the wait for a child. The
      sentence "No other call notices it" in `library/AGENTS.md` changes.
      Test: a case that loads the C library, sets a timer's handler with no `SA_RESTART`, and reads from a pipe that is written after 50 ms: the bytes and no error.
- [ ] `std/platform/windows.hype:508`: an empty message in a pipe is taken for the end of the input. By reading, on Windows. Target: where 0 bytes came, the room is not empty and `GetFileType` is a pipe, `windows.read` asks again; the end is `ERROR_BROKEN_PIPE`.
      Test: `windows.hype`: a pipe is written `a`, nothing, `b`, and `In.read_text` over it is `ab`.

#### core-std-5. Children and programs
Files: `std/process.hype`, `std/process/path_list.hype`, `std/platform/{system,linux_child,macos_child,windows_child,windows_command,windows,linux}.hype`, `tests/packages/children`, `library/AGENTS.md`
Needs: core-std-4      Waits for the owner: nothing
- [ ] `std/platform/windows_child.hype:55`: the refusal of `.bat` and `.cmd` reads the path as written, so `a.bat/.` and `a.bat/x/..` pass, and Windows starts the batch file with arguments that `cmd.exe` reads in its own way. By reading, on Windows. Target: `start_with` makes the path whole first, unless it is
      marked, and `is_batch(units: &[u16])` reads the end of that, as [Rust](https://github.com/rust-lang/rust/blob/1.84.0/library/std/src/sys/pal/windows/process.rs).
      Test: `not_started` of `tests/packages/children` with `a.bat/.`, `a.bat/x/..` and `A.BAT `: each is `InvalidPath`.
- [ ] `std/platform/linux_child.hype:116`: for a user with many pipes a new one holds 8192 bytes, so a child with 60,000 bytes of input is `Other(11)`: seen with 65 pipes held. Target: `memfd_create` with `MFD_CLOEXEC`, written whole and set back to its start. The bullet on the 65,536 bytes in `library/AGENTS.md` changes.
      Test: a child that gives its input back gets 65,536 bytes while the test holds 65 pipes of 1 MiB.
- [ ] `std/platform/system.hype:284`: `find_program` passes over a program that Windows cannot open to read, as an alias of its store. By reading, on Windows. Target: `windows.may_run(path)` by `GetFileAttributesW`: what is there and no folder.
      Test: a folder on `PATH` that holds a link made as such an alias is, by its reparse data.
- [ ] `std/process.hype:195`: `find_program` knows the systems itself, and splits `PATH` at a `;` inside quotes on Windows. Target: `system.PROGRAM_END` and `system.each_folder(list, give)`, which on Windows takes quotes off and does not split inside them, as Go's
      [`splitList`](https://github.com/golang/go/blob/go1.24.0/src/path/filepath/path_windows.go).
      Test: a table on every system over a function that takes the separator: `"C:\a;b";C:\c` gives `C:\a;b` and `C:\c`; an empty part is passed over.
- [ ] `std/platform/windows.hype:619`, `linux.hype:440`: a program that is bound to some processors on Windows counts all, and on Linux with more than 256 the call fails. Target: `GetProcessAffinityMask` where there is one group, counted by `count_ones`; a room of 1 KiB on Linux, enough for its 8192 processors.
      Test: `linux.count_of(mask: &[u64])` over a mask with bit 1000 set gives 1. The Windows half by reading.
- [ ] `std/platform/linux_child.hype:137`, `macos_child.hype:175`: branches for a file number below 3, which no file has after the start. Target: `past_streams` and its calls go; `assert(file > 2)` stays where `dup3` needs it.
      Test: the cases of children stay as they are.

#### core-std-6. The scheduler: turns, timers and what waits
Files: `std/tasks.hype`, `std/tasks/{scheduler,worker,requests,poller/linux,poller/windows,world}.hype`, `std/monitor.hype`, `library/AGENTS.md`
Needs: nothing      Waits for the owner: nothing
- [ ] `std/tasks.hype:361`: `sleep` in a stopped task never ends its turn, so a loop round it hangs a `World` and a program on one processor. Target: `begin(task).await()?` is its first line.
      Test: `tasks/world.hype`, `@cases(100)` and once with zeros: a race whose loser loops on `sleep` until a flag that a third task sets after 20 joins; `run` returns.
- [ ] `std/tasks.hype:429`: a time below zero is before the clock of a world, which wakes a poller that is not there: 8 bytes go to file 0. Near the least `i64` a program's own scheduler panics. Target: `after` gives `now + clamp(time.ns, 0, NEVER - 1 - now)`.
      Test: a `World` sleeps -1 ns with file 0 a pipe: nothing is in the pipe. `after` at the ends: -1 gives `now`, the longest gives `NEVER - 1`.
- [ ] `std/tasks/scheduler.hype:273`: one thread that the system refuses sets `is_full` for good, and a server runs on the workers it had. Target: the flag goes; `call_any` takes a `MayStart`, and only the round after a refusal passes `No`.
      Test: `tests/packages` with a limit of processes set by the shell and lifted after the first refusal: a second worker runs a task then.
- [ ] `std/tasks/poller/linux.hype:50`: whether the alarm was added to the queue is not looked at, and without it no task is ever woken. Target: a panic with the message of the two checks above it.
      Test: `add` of a closed file's number gives an error; the panic by reading.
- [ ] `std/tasks/requests.hype:90`: a request that `wait` finds at once is told a second time: who listens after it is woken with none made. Target: `State.tell(made)` does the work under the lock and reads `made` there; `Requests.tell` calls it where the numbers differ, and `wait` before it enters the line.
      Test: `tests/run/stop_requests.hype`: listen, ask, wait, close, listen, then a `timeout` of 50 ms round `wait` is up.
- [ ] `std/tasks/scheduler.hype:480`: `task_count` is written through a pointer while a `&Scheduler` is live, which `DESIGN.md` calls undefined. Target: `Mutex[Waits]`, and `Task.settle` and `end` take the `&mut Waits`.
      Test: the tests of `World`, whose message at a stop names the count.
- [ ] `std/tasks/worker.hype:199`: `has_poller` is read with no lock while another thread may write it. Target: `is_still_idle` gives `Idling { Called, BySignal, InPoller }` from under its lock, and `wait` matches on it.
      Test: none by itself; batch 20 drives it.
- [ ] `std/tasks.hype:195`: `Given.put` writes over what is there, so an implementation that runs a closure twice loses a value with no word. Target: it panics with "a closure ran more often than it was asked to".
      Test: none: the place is private to `std`, and no implementation of today reaches the panic. By reading.
- [ ] `std/monitor.hype:118`: three tests hold tasks to an order by sleeps of 1, 2 and 3 ns on real threads: 131,010 wrong orders of 804,063. Target: each body runs in a `World` under `@cases(100)`. New rows: the middle one of three that wait is stopped; one change serves two.
      Test: the tests are it.
- [ ] `std/tasks/poller/windows.hype:43`: a time is rounded up to 1 ms and then to the system's tick, up to 15.6 ms. By reading, on Windows. Target: `CreateWaitableTimerExW` with `CREATE_WAITABLE_TIMER_HIGH_RESOLUTION`, tied to the port by `NtAssociateWaitCompletionPacket`, and the wait has no time of its own; the tick where
      the system has no such timer.
      Test: 100 sleeps of 1 ms take under 400 ms.

#### core-std-7. Times, dates and random numbers
Files: `std/{time,date,random}.hype`, `std/random/made.hype`
Needs: nothing      Waits for the owner: nothing
- [ ] `std/time.hype:62`: `Time - Time` panics where the seconds alone are past a `Duration` and the two together are not. Target: a second arm for `s > 0 && ns < 0`.
      Test: `at(9_223_372_037, 0) - at(0, 500_000_000)` is 9_223_372_036_500_000_000 ns; `at(9_223_372_037, 0) - at(0, 145_224_193)` is 9_223_372_036_854_775_807 ns.
- [ ] `std/date.hype:30`: a `Time` near its ends has a date that `Date.new` refuses and whose text `parse` refuses. Target: `Date.checked` of 2.1, which `new`, `at` and `parse` call; `YEAR_MAX` goes. A bound on the year from the same constants stands before the multiplication.
      Test: for the least and the largest `Time`, `Date.parse("${time}") == Some(time.date())`; one second past each is `None`.
- [ ] Test: three laws under `@cases(1000)`: `Date.parse("${t}") == Some(t.date())`; `t.date().time() == t`; `(a + d) - a == d` where `a + d` is in range. And the first and the last second of the first and the last day of a `Time`.
- [ ] `std/random.hype:65`: `below` asks again as long as a number is refused, so a source that gives one number for ever hangs a program. Target: 128 tries, each refused by less than a half, and then a panic: "the source of random numbers gives none that fits".
      Test: `tests/run/panic_random_stuck.hype`: a `Random` that gives only the largest `u64` panics for `below(3_u64 << 62)`; `SeededRandom` gives the numbers it gave. [found with net-libs-13]
- [ ] `std/date.hype:152`, `std/random/made.hype:54`: two comments state what the code does not do: `parse` takes zeros at the end of a fraction, and a made list has 7 values on average. Target: the comments say so.
      Test: `.250Z` and `.25Z` in "a date and its text" are one date.

#### core-std-8. Numbers, texts and the arena
Files: `core/{arena,simd,fmt,character,str}.hype`, `core/elementary/inverse64.hype`, `compiler/hype/source/src/hidden_char.hype`, `tests/run/{containers,float_functions,show}.hype`, `tests/check/err_simd.hype`
Needs: soundness-1, for the case of the third item      Waits for the owner: nothing
- [ ] `core/elementary/inverse64.hype:112`: `atan2` returns the quotient that was rounded up to the smallest normal number, one place too high: 1,023 pairs. Target: `>` in the place of `>=`.
      Test: `f64_bits(f64_of(0x001f_ffff_ffff_ffff).atan2(2.0)) == 0x000f_ffff_ffff_ffff`.
- [ ] `core/simd.hype:170`: `from_bits` makes a value of 1, 128, 256 or 512 parts, and a later count ends in the panic of an overflow. Target: `comptime COUNT: () = held_count(N)` beside `HELD`.
      Test: `tests/check/err_simd.hype`: `Simd[u8, 128].from_bits(…)` and `Simd[u64, 1].from_bits(…)` are errors where they stand. The check is `core`'s, so both compilers follow.
- [ ] `core/fmt.hype:148`: a text inside another value is written with raw characters that turn the direction of what follows, and with the byte order mark. What is printed is no literal and may read as another text. Target: `char.is_hidden` in `character.hype`, asked by `put_escaped` and the arm of
      `.Char`; `hidden_char.hype` calls it and drops its copy.
      Before it: the prepared case, `assert(!shown.as_str().contains('\u{202e}'))` over the text of `["\u{202e}cba"]`, ended by signal 11 and not by its panic. The cause is in the compiler: an array of constants inside a constant is written as data where a table belongs, which soundness-1 mends.
      Test: `inside()` of `tests/run/show.hype`: `["\u{202e}cba", "\u{feff}"]` is written as `["\u{202e}cba", "\u{feff}"]` with the escapes, and the case above passes.
- [ ] `core/fmt.hype:125`: a `$` that ends one piece and a `{` that starts the next are not escaped together. Target: `Escaper` of 2.1 for `Fmt` and for `Str`.
      Test: `inside()`: a `Fmt` of `$` and `{x}` inside `Some` is `Some("\${x}")`, and one that ends in `$` is `Some("a$")`.
- [ ] `core/arena.hype:58`: one large block makes every later run as large, and the rest of the run before is lost: one byte then asks for 6,291,480. Target: `size_next` of 2.1.
      Test: `tests/run/containers.hype`: 4 MiB, then 1 byte: the byte asks for nothing where the run had room. After 64 MiB of small blocks a run is 2 MiB. The two lines of the case that hold the old numbers change.
- [ ] Test: a table in `core/str.hype`, `(bytes, is_text)`: `7f`, `c2 80`, `df bf`, `e0 a0 80`, `ed 9f bf`, `ee 80 80`, `ef bf bf`, `f0 90 80 80`, `f4 8f bf bf`, the one before and after each, each one byte short, and all again behind 7, 8 and 9 letters.
- [ ] `docs/DESIGN.md:813`: "a float's remainder is a function of the library", and there is none. With a no the sentence goes and a line in `docs/roadmap.md` holds the wish. Target, with a yes: the sentence links it, and `export fn remainder(self: Self, by: Self) -> Self` beside `round` in `core/float.hype`, exact, with the sign of `self` as `%` of an integer has; by `0.0`, or of an infinity, it is no number.
      Test: `7.5` by `2.0` is `1.5`, `-7.5` by `2.0` is `-1.5`, `1.0` by an infinity is `1.0`, the largest `f64` by the smallest is `0.0`.

#### core-std-9. The resolver of Linux by its rules
Files: `std/net/names.hype`, `std/net/names/{exchange (new),resolver,message,servers,system}.hype`, `std/net/network.hype`, `library/AGENTS.md`
Needs: nothing      Waits for the owner: nothing
- [ ] `std/net/names/resolver.hype:102`: which server is asked for which name, in which order, runs only against real sockets. Target: `Exchange`, `SystemExchange` and `look_up[E: Exchange]` of 2.1. First, with no rule changed.
      Test: in a `World`, a table `(server, name, kind) → reply or silence` and the exact list of questions, for one name with `ndots:1` and one with `ndots:5`. Over sockets stay one case each for UDP, a wrong number, and TCP after a cut.
- [ ] `std/net/names/resolver.hype:125`: a server that is silent is waited for again with each end of the search list. Target: `Asked`. After `Silent` the other ends are passed over, the name as it is is asked once if it was not, and then it is `NoAnswer`.
      Test: `ndots:5`, three ends, one silent server, two attempts of 5 s: `example.org.a.test` and `example.org` are asked, and the clock of the world stands at 20 s, not 40.
- [ ] `std/net/names/message.hype:69`: an answer with the code 0, nothing in it, no authority and no recursion is taken for "there is no such address". Target: with no additional record either it is `Reply.Failed`, and the next server is asked, as
      [glibc](https://github.com/bminor/glibc/blob/master/resolv/res_send.c).
      Test: flags `81 00` give `Failed`, `85 00` give `Given`, `81 80` give `Given`, `81 00` with one additional record gives `Given`.
- [ ] `std/net/names/message.hype:109`: no limit on the addresses of a name on Linux, and 16 of both kinds together elsewhere. Target: `ADDRESSES_MAX` of each kind in both readers, said at `Net.resolve`.
      Test: an answer of 40 gives the first 16; `Lookup` over 20 of IPv6 and 20 of IPv4 gives 16 and 16.
- [ ] `std/net/names/message.hype:45`: the question does not say how much room there is, so each answer over 512 bytes takes TCP and fails where that is shut. Target: `Question` with an OPT record of 1232 bytes; after the code 1 the server is asked again without it.
      Test: the 11 bytes `00 00 29 04 d0 00 00 00 00 00 00` stand at the end and the count of additional records is 1; a server that answers with the code 1 gets a second question with `has_size: false`.
- [ ] `std/net/names/resolver.hype:34`: `LOCALHOST` is asked of the servers, a `World` does not know `localhost`, and two systems decide by themselves. Target: `names.local_of(name)`, with no regard to case, asked by `names.resolve` before a system is, after the file of hosts on Linux, and by the `World`.
      Test: `localhost`, `LOCALHOST`, `a.LocalHost`, `localhost.` give `::1` and `127.0.0.1` on Linux and in a `World`; `notlocalhost` does not.
- [ ] `std/net/names.hype:33`: `1::2::3`, `[::1]` and `fe80::1%eth0` go to the servers as names. Target: `is_name` refuses `:`, `%`, `[`, `]` and `/`.
      Test: the three in the second table at `names.hype:65`.
- [ ] `std/net/names/servers.hype:53`: a server at a link-local address is passed over, and with no other this machine is asked. Target: `Server` with a scope that is read from the text after the `%`, a number or a link's name by `SIOCGIFINDEX`.
      Test: `nameserver fe80::1%7` gives the scope 7; `fe80::1%nolink` is passed over; `Ip.parse("fe80::1%7")` is `None` still.

#### core-std-10. The network's other bugs, and a world with silence
Files: `std/net.hype`, `std/net/{address,readiness,completion,socket,network,world_net}.hype`, `std/net/calls/{linux,macos,windows}.hype`, `std/net/pretended.hype` (goes), `tests/run/{tcp,udp}.hype`, `library/AGENTS.md`
Needs: nothing      Waits for the owner: nothing
- [ ] `std/net/readiness.hype:41`, `completion.hype:82`: a connect that finds no local address says "not an address of this machine", as with IPv6 turned off or no port left. Target: there it is `NetError.Unreachable`, whose comment names both.
      Test: the mapping as a table over the error of the system for `connect` and for `bind`; the case with `disable_ipv6=1` in a network of its own by the Linux job.
- [ ] `std/net/address.hype:35`: `::ffff:192.0.2.1` and `192.0.2.1` are two values. Target: `Ip.parse` ends in `plain()`, and `Address.reached`, `bind` and `listen` pass by it.
      Test: the row at `address.hype:280` shows `192.0.2.1`; in a `World` a listener at the one is reached by the other, and its `address()` is the plain one.
- [ ] `std/net/calls/windows.hype:212`: a write waits for room with `AFD_POLL_DISCONNECT`, which stays true once the other end has finished, so a processor spins. By reading, on Windows. Target: send and abort alone, as
      [mio](https://github.com/tokio-rs/mio/blob/master/src/sys/windows/event.rs).
      Test: the other end finishes and does not read; a counter that only tests have says that room was told of at most once before it reads.
- [ ] `std/net/calls/macos.hype:28`: a message over 9216 bytes is `TooLong` on macOS alone. By reading, on macOS. Target: `SO_SNDBUF` of 65535 for a socket of messages; the refusal of sizes in `library/AGENTS.md` gets this exception, as it is a limit there and no speed.
      Test: `tests/run/udp.hype` sends 65,507 bytes over the loopback.
- [ ] `std/net/calls/macos.hype:161`: `EPROTOTYPE` of a write is `Other(41)`, and `keep_alive` fails on a connection that is gone. By reading, on macOS. Target: 41 is `Reset`, as in [libuv](https://github.com/libuv/libuv/blob/v1.x/src/unix/stream.c); `socket.keep_alive` beside `socket.finish` forgives one that is gone.
      Test: the table of errors has 41; the other end resets, and `keep_alive(None)` is `Ok`.
- [ ] `std/net/calls/windows.hype:96`: `listen` with 4096 gets the provider's own number. By reading, on Windows. Target: `-waiting_max` for TCP, the [hint of the system](https://learn.microsoft.com/en-us/windows/win32/api/winsock2/nf-winsock2-listen), not for a path.
      Test: 300 connections with no `accept` are all `Ok`.
- [ ] `std/net/pretended.hype:19`: a second fake network for three tests, as a `World` has no address that never answers, and the closing of a second connection that won is never run. Target: `world.silence(ip)`; the three tests go to `world_net.hype`, the file goes.
      Test: a slow address and the next one both connect: one socket is open at the end, and none after `close`.
- [ ] Test: tables in `network.hype` for `takes` (any IPv6, any IPv4, one address, another port), for the two errors of `send`, and for a listener that closes with a connection nobody accepted, which is reset.
- [ ] `std/net/address.hype:208`: hexadecimal written by hand. Target: `"${group:x}"`; `show_group` and `DIGITS` go. The rows of `Ip` hold it.

#### core-std-11. Conditions on a caller are said by the types
Files: `std/{tasks,threads,env}.hype`, `std/tasks/{pool,task,scheduler}.hype`, `std/platform/{system,linux,macos,windows,windows_child,windows_start,text_list}.hype`, `core/deque.hype`
Needs: core-std-6      Waits for the owner: nothing
- [ ] `std/tasks/pool.hype:43`: `Call.new` drops the `+ Send` of the closure it is given, and `Request.new` and `run_job` the `+ Sync`, so the checker cannot see a wrong one. Target: `new(job: &mut fn() + Send)` over a `*mut fn() + Send`, and `&dyn ThreadWork + Sync`.
      Test: `tests/check` cannot reach it; a closure over an `Rc`-like type inside `std` was refused by `hype check` once by hand.
- [ ] `std/threads.hype:101`, `std/tasks/task.hype:95`, `std/tasks/scheduler.hype:124`, `std/platform/linux.hype:170`, `macos.hype:160`, `windows.hype:401`, `windows_child.hype:187`, `:296`, `text_list.hype:79`, `:86`, `windows_start.hype:29`, `std/threads.hype:187`, `core/deque.hype:133`: functions that are safe only under a condition are not
      `unsafe`. Target: `unsafe fn` on each, `unsafe trait PlacedWork` with "what other threads reach of it is behind its locks", and the condition in one line at each.
      Test: it checks; no behavior changes.
- [ ] `std/platform/system.hype:563`, `:576`: `start_thread` and `wait_thread` take raw pointers and any module may call them, as an item of the language may not be `unsafe`. Target: the two items stay private and call `pub unsafe fn`s, which `runtime`, `scheduler` and `pool` call. No word of the language changes.
      Test: it checks.
- [ ] `std/env.hype:88`, `std/platform/system.hype:207`: start words are read as a `Mutex` and as `Atomic`s, whose layout nothing promises. Target: `kept_list` locks its first word by `lock` and keeps the list's address in the second; `shared_word` gives a `*mut u64`, and its callers in `runtime`, `bench` and
      `scheduler` use `atomic_load` and the others.
      Test: `tests/run` has a case where eight threads ask for the arguments at once and get one list.
- [ ] `std/tasks/scheduler.hype:58`, `pool.hype:45`, `std/tasks.hype:186`, `std/threads.hype:74`, `:89`: five `unsafe impl` with no reason. Target: a line each: "each field is set before a second thread, or is behind a lock or an atomic"; "one thread takes each number"; "one `put`, and who reads waits for its end".

#### core-std-12. `Out` writes bytes
Files: `std/out.hype`, `std/platform/{system,windows}.hype`, `compiler/hype/driver/src/streams.hype`, `tests/run/{out,print,effects}.hype`, `tests/packages/children`, `library/AGENTS.md`
Needs: core-std-4      Waits for the owner: nothing
- [ ] `std/out.hype:10`: a program cannot write bytes that are no text to its output. Target: both operations over `&[u8]`; `Out.print` passes `text.as_bytes()`; a Windows console gets U+FFFD for what is no UTF-8. The bootstrap in C reads the driver's fakes, so all change at once.
      Test: a child writes `ff 00 41` to a pipe and the parent reads the three bytes, on every system; `print` hands on whole characters.

#### core-std-13. Errors, open enums and what an implementation is handed
Files: `std/{fs,process,channel,monitor,signals,tasks}.hype`, `std/tasks/world.hype`, callers in `library/http`, `library/tls` and `compiler/hype/driver`, `library/AGENTS.md`
Needs: core-std-6, core-std-12, c-11      Waits for the owner: nothing
- [ ] `std/fs.hype:14`, `std/process.hype:40`, `:180`, `std/channel.hype:20`: enums that will grow are closed. Target: the marks and the comments of the decision on open enums, the rule in `library/AGENTS.md`, and `OpenMode.WriteNew` (`O_EXCL`, `CREATE_NEW`), which `whole_file.make_scratch` then uses. The bootstrap in C refuses a derived impl of such an
      enum outside `core` until c-11 lands, so no enum of `std` is marked before.
      Test: `WriteNew` where a file, a folder and a link to nothing are is `AlreadyExists`, and the file's bytes stay.
- [ ] `std/channel.hype:20`, `std/monitor.hype:41`, `std/signals.hype`: a `timeout` round these waits does not check. Target: `TimedOut` and `WaitError` with `From[TimedOut]` and `From[Stopped]`. The enum `told` of `tests/run/channels.hype` and that of `tasks.hype` go.
      Test: in a `World`, `Tasks.timeout(1 s, async || channel.receive().await())` is `Err(TimedOut)`; stopped from outside it is `Stopped`.
- [ ] `std/channel.hype:96`: `try_send` gives `None` where it succeeds. Target: `Result[(), T]`. Some 25 callers in `std`, `http` and `tls`; the two that may meet a full channel, `library/http/src/pool.hype:192` and `:398`, keep `.drop()`.
      Test: `Ok` with room, `Err(3)` when full and after `close`.
- [ ] `std/tasks.hype:26`: `Job` cannot be run by anybody, and `library/AGENTS.md` says that an implementation is safe to write. Target: the comment of the effect says that it is `std`'s own; the sentence goes.
- [ ] `std/process.hype:103`: a fake of `Processes` writes -1 for what it has not. Target: `ChildFiles` of 2.1. The driver's three fakes write `ChildFiles(process:)`.
      Test: a child of a fake with no outputs reads `Ended` at once.

#### core-std-14. Names, texts and small impls of `std`
Files: `std/{clock,date,process,random}.hype`, `std/date/weekday.hype`, `std/random/handed.hype` (new), `std/net/address.hype`, `library/http/src/{date,method}.hype`, tests with a `Duration`
Needs: core-std-7      Waits for the owner: nothing
- [ ] `std/clock.hype:62`: a `Duration` is a count of nanoseconds at 103 places. Target: `from_s`, `from_ms`, `from_us`, which may be `comptime`; the helpers and constants made again go.
      Test: `from_s(5).ns == 5_000_000_000`; `from_s(9_223_372_037)` panics, in `tests/run/panic_duration.hype`; `from_us(-3).ns == -3_000`.
- [ ] `std/net/address.hype:35`, `std/date.hype:129`: three shapes of `parse`. Target: `Parse` for `Ip`, `Address`, `Date` and `Method` in one commit; the error of `Method` is `Malformed`.
      Test: `Ip.parse("1.2.3")` is an error whose text is `not an address`; "the first line of a request has a method, a target and a version" by `parse`; a function over `T: Parse` reads each of the four.
- [ ] `library/http/src/date.hype:37`: the day of the week is wrong before 1970. Target: `Date.weekday` by `floored`, and `http` matches on it.
      Test: second -1 is a Wednesday, 0 a Thursday, `http` writes `Wed, 31 Dec 1969 23:59:59 GMT`.
- [ ] `std/random/made.hype:323`, `std/tasks/world.hype:223`, `std/net/world_net.hype:211`, `std/random.hype:112`, `library/http/src/client_test.hype:402`, `compiler/hype/driver/src/case_search.hype:304`: one fake written six times. Target: `HandedRandom`.
      Test: of `[3, 4]` it gives 3, 4, 0, 0; the test that counts the numbers `below` asks for counts them itself.
- [ ] `Ip`, `Address`, `Duration` and `Instant` have no `Hash`, `StopError` and `Instant` no `Show`, `ArgsError` no `Eq`. Target: the derives. No derived `Hash` for a name of `tls`, whose `Eq` ignores case.
      Test: a `Map[Address, u32]` finds a key made anew.
- [ ] `std/process.hype:50`: `INPUT_MAX` does not say bytes. Target: `INPUT_BYTES_MAX`. `show_f16`, `parse_f16_bits` and `CaseNumbers` get a line in `library/AGENTS.md` that says why they are exported.

#### core-std-16. What the language gives: `Hash`, `Ord`, and two intrinsics
Files: `core/{hash,cmp,intrinsics,map,panic}.hype`, `compiler/hype/sema/src/program/intrinsic.hype`, `compiler/c/src/sema/intrinsic.c` and the solvers of both, `docs/DESIGN.md`, the files with an `Ord` by hand
Needs: nothing      Waits for the owner: nothing
- [ ] `core/hash.hype:183`: no integer but ten can be a key. Target: `@lang(hash)` on the trait and `@lang(hash_number) fn hash_number[T](value: &T, into: &mut Hasher)`, met by the solver for an integer, a `bool` and a `char`; the ten impls go.
      Test: `tests/run/maps.hype`: `Map[u24, u8]` and a derived `Hash` of a struct with a `u3` find their keys; the hash of a `u32` is what it was.
- [ ] `core/cmp.hype:99`: `Ord` alone has no body, so nothing derives it. Target: `cmp` by the fields in order, an enum by its variant's place first; `Option` and `Result` get the empty impl; `Date`, `Time`, `Instant`, `Duration`, `http`'s `Status`, the compiler's `Version` and `Power` derive it.
      Test: the order of `(1, 2) < (1, 3) < (2, 0)` as a struct, `None < Some(0) < Some(1)`, and the variants of an enum in the order they are written.
- [ ] `core/intrinsics.hype:25`, `:33`: `random_word` and `panic_text` ask the system and are not `unsafe`, against `DESIGN.md:118`. Target: `unsafe fn` in `core`, in the tables of both compilers (`compiler/hype/sema/src/program/intrinsic.hype:295`, `:305`; `RANDOM_WORD` and `PANIC_TEXT` in `compiler/c/src/sema/intrinsic.c`), and `unsafe` at their callers.
      Test: the shared case that declares them.

#### core-std-17. The containers of `core` have one interface
Files: `core/{option,vec,deque,map,set,ordered_map}.hype`, the 95 matches in `library` and `compiler/hype`, `tests/run/{maps,rows,ordered_containers}.hype`
Needs: nothing      Waits for the owner: nothing
- [ ] `core/option.hype:24`: `Option` has no `map`. Target: that of 2.1, and the matches rewritten, 17 in `sema` that copy what an `Option` lends (`check/traits.hype:424`, `check/effects.hype:306`, `check/overload.hype:314`, `check/marker.hype:135`, `program.hype:1304` and twelve more) by `.map(|x| *x)`. A commit of its own.
      Test: `Some(2).map(|x| x + 1) == Some(3)`, `None` stays `None` and runs nothing, a must-close value goes through.
- [ ] `core/vec.hype:221`: `clear` and then `resize` stand as two lines at 85 places. Target: `Vec.refill` of 2.1. The callers, 81 in the backend, 2 in `collections` and 2 in `sema`, change with their files.
      Test: `[1, 2, 3]` after `refill(2, 0)` is `[0, 0]` and asks for no memory; after `refill(5, 7)` it is five times 7; `refill(0, 1)` is empty.
- [ ] `core/map.hype:325`, `core/ordered_map.hype:20`: a map whose key is a `Vec` or a `Box` is searched by an allocated copy alone. Target: `KeyOf[Vec[T, A]] for [T]`, `KeyOf[Box[K, A]] for K`, and the same two of `OrderOf`. Seen to check beside the impls there are.
      Test: `tests/run/rows.hype:83` asks by a slice, with no allocation.
- [ ] `core/map.hype:53`, `core/deque.hype:35`, `core/set.hype:15`: an owned key never comes out of a map again, `Vec` has no `first`, and the three maps have no `Eq` and no `Show`. Target: `Vec.first`; `IntoIterator` by value for `Map`, `Set`, `OrderedMap` and `Deque`; `Eq` and `Show` for the three maps, where a `Map` and a `Set` ignore the order.
      Test: a `Map[String, u32]` becomes a list of its pairs in their order and frees each once; two `Map`s and two `Set`s filled in another order are equal, and with one value changed they are not.

#### core-std-18. `fs`, `process` and `env` stand apart from `platform`
Files: `std/{fs,process,env}.hype`, `std/{fs,process,env}/system.hype` (new), `std/platform/{child,variables}.hype` (new), `std/platform/*`
Needs: core-std-2 to core-std-5, core-std-12, core-std-13, driver-2, which writes `Variable.value`      Waits for the owner: nothing
- [ ] `std/fs.hype:12`, `std/process.hype:15`, `std/env.hype:11`: each is in a ring with `platform`. Target: the modules of 2.4, moved with no other change. The bootstrap in C compiles all of them.
      Test: the suites as they are.
- [ ] `std/platform/linux_child.hype:65`, `macos_child.hype:31`: the first lines of `start` are written twice. Target: `posix.Prepared.new(command)` alone, which holds the program, the arguments, the variables and the folder.
- [ ] `std/platform/windows.hype:131`: `Wide` and `WideText` are both UTF-16 on the heap, one freed by hand. Target: `WideText.of(bytes)`, and `Wide` goes.
- [ ] Small: `min` at `std/process.hype:340` and `std/platform/windows.hype:679` is `core.cmp.min`; the comparison at `system.hype:234` is `==`; `Ok(())` at `windows.hype:570` is never reached; the comment at `macos.hype:43` stands twice; constants repeated at `linux_child.hype:23`, `:41` and
      `macos_child.hype:21`; dead imports in three files.
- [ ] `std/platform/macos_child.hype:115`, `std/tasks/poller/macos.hype:14`: the constants of `kqueue` and how a `struct kevent` is packed stand twice. Target: `platform/kqueue.hype` with `kevent(of, filter, flags, note, data)`. `SPACE`, `QUOTE` and `BACKSLASH` of `windows_start.hype:10`,
      `windows_command.hype:15` and `windows_path.hype:10` go to `platform/utf16.hype`; `FCNTL` and `CLOSE` of `linux_child.hype:23` and `net/calls/linux.hype:16` are those of `platform/linux.hype`, made `pub`.
- [ ] `std/runtime.hype:15`: `runtime` and `threads` name each other for `ThreadStart`. Target: `ThreadStart`, `ThreadWork`, `Placed` and `PlacedWork` in `std/thread_start.hype`, which `runtime`, `threads`, `tasks.pool`, `tasks.worker`, `tasks.scheduler` and `net.names.system` name. [Z1, the ring of two files]

#### core-std-19. `tasks` no longer rests on `net`
Files: `std/tasks.hype`, `std/net.hype`, `std/net/{family (new),address,raw_address,socket,completion}.hype`, `std/net/names/system.hype`, `std/tasks/{source,place}.hype`, `library/http/src/server.hype`, `library/AGENTS.md`
Needs: core-std-10      Waits for the owner: nothing
- [ ] `std/tasks/source.hype:25`: `Family` is `net`'s and stands in the scheduler. Target: `net/family.hype` with its numbers.
- [ ] `std/tasks.hype:137`: `serve` ties 39 files together, and makes a copy of the handler's frame on the heap for each item where `each` makes one for each place. Target: `Net.serve`, whose closure is kept in a `Place` that takes how its job is called: `Place.new(heap, original, run)`. The decision in `library/AGENTS.md` moves with it.
      Whether such a closure checks under the four effects is not known; if not, only the move is made.
      Test: 100 items through 4 places ask for 4 blocks, by the count of a bench. The rest is as it was.

#### core-std-20. The idle workers as a type that is tested
Files: `std/tasks/idle.hype` (new), `std/tasks/{scheduler,worker,poller,pool,waiters,requests,source}.hype`, `std/{given (new),tasks,threads,channel,monitor}.hype`
Needs: core-std-6, core-std-11      Waits for the owner: nothing
- [ ] `std/tasks/scheduler.hype:60`, `worker.hype:35`: who waits is five flags of a worker, eight fields of `Idle` and three of `Woken`, most of whose combinations never are, and no test drives them. Target: `Idle`, `Standing`, `Look`, `Wake` of 2.1; `scheduler.wake(Wake)` does what they say.
      Test: `@cases(1000)` over 1 to 8 workers and chance: after each step the counts are those of `standings`, one worker at most is the keeper, and a task that was made ready is seen by a worker that does not wait or is being called. `Dead` only where every started worker is settled.
- [ ] `std/tasks/pool.hype:16`: the pool's bound is never met in a test. Target: `Pool.new(threads_max, start)`.
      Test: with 2 threads the third request waits and then runs; with a `start` that fails once the request runs at the next one.
- [ ] `std/tasks/worker.hype:28`: each worker has a room for events that only the keeper fills. Target: one room in `Poller`, as both users tell of the events before they give it away.
- [ ] `std/channel.hype:140`, `std/monitor.hype:68`, `std/tasks/source.hype:98`, `std/tasks/requests.hype:126`: one loop four times. Target: `Waiters.wait(poll: &mut fn() -> Waited) -> Result[(), Stopped]`.
- [ ] `std/threads.hype:26`: `Threads.join` takes no must-close value and keeps its result by a second type. Target: `Given` of 2.1 for both, and `@must_close` on its parameters. The bootstrap in C reads both files.
      Test: `Threads.join` gives two open files, closed after.

#### core-std-21. `float.hype` is three modules
Files: `core/{float,float_functions,float_text,big,number}.hype`, `core/elementary/*`
Needs: core-std-8      Waits for the owner: nothing
- [ ] `core/float.hype:1`: twelve files need four functions of bits and get printing with them, in a ring. Target: the split of 2.4. `ParseError` stays in `core.number`. Moves alone.
      Test: `hype` built before and after is the same but for places.
- [ ] `core/float.hype:12`: `Parts` holds a mantissa where a float is no number. Target: `Parts` and `Binary` of 2.1; `is_number` goes, `show_sign` takes a `bool`.
- [ ] `core/big.hype:42`, `core/float.hype:339`: bits counted by a loop. Target: `leading_zeros`; `estimate(1, 0)` stays 0.

#### core-std-22. The scheduler with less in common
Files: `std/tasks/{scheduler,worker,queue,timers,pool,source,requests,operation}.hype`, `std/tasks.hype`, `library/AGENTS.md`, `docs/DESIGN.md`
Needs: core-std-20      Waits for the owner: nothing
- [ ] `std/tasks.hype:264`: `both` calls a worker for its first half, though its own next line ends the turn. Target: that `put` calls nobody where the queue is empty.
      Test: a bench of `Tasks.join` of two that do nothing, before and after; the threads' waits of a round go from some 0.3 to near 0.
- [ ] `std/tasks/scheduler.hype:243`: each task that is woken wakes a thread. 190 ns a round on one processor, 700 to 1,050 on more. Target: `Worker.next_task`: `Task.call` from a running worker puts the task there and moves the one before it to the queue. It is run next, 3 times in a row at most. `spend` hands it to the queue and calls a worker at the
      8th operation of that turn.
      Test: two tasks over two channels, 1,000,000 rounds, under 300 ns; in a `World` a pair that wakes each other does not keep a third waiting for more than 4 turns.
- [ ] `docs/DESIGN.md:216`, `library/AGENTS.md:395`: "a task goes on after a wait on whichever is free". Target: "One that another task wakes goes on on that one's thread, once it waits or has done 8 more operations." Test: none, a document.
- [ ] `library/AGENTS.md`, "One idle worker waits in the `Poller`": the sentence that an event wakes one is wrong by one thread. Target: it names the second, which takes the poller, and its cost, 2.2 µs a message.
- [ ] `std/tasks/scheduler.hype:471`: `call_due` holds `waits` round every timer, also those that end no scope. 6.5 M timeouts a second for one task and 3.7 M for sixteen. Target: it takes `waits` only at a `Deadline`, inside the timers of a worker; the order of the locks turns to timers, then `waits`, and the two comments say so.
      Test: the bench of timeouts for 1, 4 and 16 tasks; `@cases(1000)` in a `World` with a `timeout` in a `timeout`.
- [ ] `std/tasks/scheduler.hype:42`: two loops on one word of the program at each wait of a socket. Target: `Worker.outside` and a count in the pool's state, summed where every worker is settled.
      Test: the panic "every task waits" comes where it did, and not while a request of the pool runs.
- [ ] `std/tasks/scheduler.hype:282`: a worker that finds nothing locks every queue twice, and `first_ns` is stored where it did not change. Target: `Worker.free_count`, read before a lock; its own queue is still looked at for the task of `main`.
- [ ] `std/tasks/queue.hype:77`: half of a queue is moved one by one under its owner's lock. Target: `append` in two writes with a kept count, and `half` takes 128 at most.
      Test: `queue.hype`: of 1,000 it takes 128, of 5 it takes 3, the order stays, and the task of `main` is passed over.
- [ ] `std/tasks/pool.hype:112`: a thread is started and signalled under the pool's lock. Target: counted under it, started after, and the count taken back where it fails. The wakes of channels and monitors are measured again after the second item.
- [ ] `std/platform/linux.hype:389`: the clock is a call of 91 ns, asked twice a round. Target: a worker reads it once for `call_due` and `start_wait`. `DESIGN.md` names the cost beside its refusal.

#### core-std-23. Texts, maps and integers
Files: `core/{str,cmp,pattern,map,set,number,fmt,character}.hype`, `std/bench.hype`
Needs: core-std-8 (its table comes first)      Waits for the owner: nothing
- [ ] `core/cmp.hype:149`, `core/str.hype:239`: texts are compared and checked byte by byte: 15.8 against 4.7 ns for 24 bytes, 258 against 82 µs for 1 MiB. Target: `word_at(bytes, at)`, used by `find_byte` too. `Eq for Str` compares words and reads the last again from `len - 8`; below 8 bytes it goes byte by byte. `is_utf8` passes over a word with no high bit. `Ord for Str`
      finds the first word that differs.
      Test: every pair of lengths 0 to 17 with one byte changed at each place, against the loop of bytes; the table of `str.hype`.
- [ ] `core/map.hype:254`: closing the gaps of a map holds 20 MB beside 24. Target: entries move down in place by `swap` and `truncate`, and `to` is a `Vec[u32]`. The list keeps its room, as `clear` does.
      Test: 1,000 keys, 600 taken away: the order of the rest and each value are as before, and the bytes asked for are 4 for each entry.
- [ ] `core/map.hype:82`: a comment says that a map fills seven places in eight, and it fills three in four. Target: the line goes.
- [ ] `core/map.hype:346`, `core/set.hype:75`, `core/str.hype`: iterators that know how much is left say 0. Target: a count in `Iter` and `IterMut`, passed on by `Set.Iter` and the first half of `Union`; `Chars` gives `(bytes + 3) / 4`.
      Test: `left_min` after 0, 1 and all steps from both ends.
- [ ] `core/number.hype:113`, `core/fmt.hype:278`: a digit costs one division to read and two to write: 50.3 against 15.6 ns, 126 against 53.7. Target: the limit is worked out once before the loop; the remainder is `rest - base * quotient`.
      Test: the largest of each width, one past it, and one digit more, in the bases 2, 10, 16 and 36.

#### core-std-24. Files and streams are read into their list
Files: `std/{reading,input}.hype`, `std/platform/windows.hype`
Needs: core-std-18      Waits for the owner: nothing
- [ ] `std/reading.hype:10`: a file is read 4 KiB at a time and copied twice. Target: into the room of the list itself, a piece that doubles from 4 KiB to 1 MiB while reads fill it.
      Test: 10 MiB through a `Fs` that counts take under 30 reads; a `Fs` that gives 1 byte a time gives the same bytes.
- [ ] `std/platform/windows.hype:405`: 12 KiB are zeroed for each name of a folder. Target: `give_bytes` takes the room; `list` has one for the call.
- [ ] `std/input.hype:21`: `In` cannot be read to its end as bytes. Target: `In.read_all(alloc)`, one line over `all_bytes`.
      Test: `ff 00` come back.

#### core-std-25. What no test reaches
Files: `core/{map,ordered_map}.hype`, `std/bench.hype`, `tests/run/{sorting,simd_instructions}.hype`, `tests/elementary` (new), `.github/workflows`
Needs: core-std-23      Waits for the owner: nothing
- [ ] Test: in `core/map.hype` a map that has taken a key of its own is halved by `remove`, read whole, cleared and filled again; values of no size in `Map` and `OrderedMap`; a sort of 5,000 with 4 keys stays in order among equals; benches for `Map` by a `u64` and by a text, and for a number put into a `String`.
- [ ] Test: `tests/run/simd_instructions.hype` runs 2, 8, 32 and 64 parts for each type. The 38 sizes left out gave no wrong result when run once.
- [ ] `library/AGENTS.md`, "One of these that changes is run against MPFR": the program that does it is nowhere. Target: `tests/elementary`: a harness in Hype that reads a function's name and bits, and `compare.py` over `libmpfr`, with random numbers, CORE-MATH's lists, subnormal results and the ties of `atan2`.
      Test: it finds core-std-8 on the code of before batch 8.

#### core-std-26. What the other packages wait for
Files: `core/{mem,sync}.hype`, `examples/echo/src/main.hype`, `std/{channel,monitor,leases,net}.hype`, `std/tasks/source.hype`, `std/net/{readiness,completion,world_net,net_error,pretended}.hype`, `std/net/calls/{linux,macos,windows}.hype`, `library/http/src/pool.hype`, the callers of `wipe` in `library/tls` and `library/crypto`,
       `tests/run/{channels,net_of_a_package,tcp}.hype`, `library/AGENTS.md`
Needs: nothing      Waits for the owner: nothing
- [ ] `std/channel.hype:98`: a task that may not wait can put a value into a `Channel` and take none out. Target: `Channel.try_receive` of 2.1, one line over `State.receive` for a waiter that is never put in line.
      Test: of a channel with 3 in it `Some(3)` and then `None`; at length 0 the value of a sender that waits, which then goes on; after `close` what is left and then `None`.
- [ ] `std/net.hype:48`: a stream has no write that does not wait. Target: `try_write` of 2.1. `Source.try_enter(source, side) -> bool` takes the turn if it is free; then one `calls.write_to`, and `Failure.NotYet` is 0. In a `World` `Answer.NotBefore` is 0.
      Test: `tests/run/tcp.hype`: the other end reads nothing, `try_write` gives more than 0 until it gives 0, at once; what it reads then is as many bytes as were told. In a `World`: 0 while another task waits in `write`, and the clock stands still.
- [ ] `std/net/calls/linux.hype:167`, `macos.hype:168`, `windows.hype:338`: a lack of memory for a socket is `Other`, which ends a server that waits out `TooManyOpen`. Target: a case `OutOfMemory` after `TooManyOpen`, "The system has no memory for it now.", whose text is "no memory for a socket": `12 | 105` on Linux, `12 | 55` on macOS and `8 | 14 | 1450 | 10055` on Windows. `examples/echo/src/main.hype:70` waits for both.
      Test: a table over the numbers in each of the three files; on Linux 12 and 105 are `OutOfMemory`, 23 and 24 stay `TooManyOpen`.
- [ ] `std/leases.hype:62`, `:80`: `find` and `take` take a closure that may change nothing, so a pool keeps marks behind locks for it, and cannot see how many use a value. Target: both of 2.1. `http/pool.hype:140`, `:186`, `:286` change with them.
      Test: a value with two leases is asked with 2, one with none with 0; `find(|_, count| count < 2)` passes over the first and gives the second; a closure that counts its calls counts two.
- [ ] `core/sync.hype:22`, `std/monitor.hype:32`, `:43`: what comes out of a lock or a wait may not be must-close, so a pool gives a number and finds the connection again. Target: `[@must_close R]` on the three. In `wait` the place is written by `write` through a pointer, as an assignment would end what was there; on the way out by a stop it is `None`,
      which a `match` states. Not known to check: if the closure cannot give such a value, `wait` keeps it by `Given` of 2.1, and that file comes with this batch.
      Test: `Monitor.wait` that gives a `Lease`, ended after; one that is stopped as it waits gives `Stopped` and takes nothing. [needed by net-libs-12]
- [ ] `core/mem.hype:25`: `wipe` takes bytes alone, and the keys of `crypto` are lists of numbers too. Target: that of 2.1; its 22 callers hand over a `0`.
      Test: `[u8]`, `[u64]` and `[Simd[u32, 4]]` of three values with the middle one wiped: it alone is zero.

