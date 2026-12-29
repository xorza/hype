# Review of the library

The scope is `library/`, all 14 packages, some 176,000 lines, at commit `a823689e`. A path is below the `src/` of the package that its heading names. What
[`simplify.md`](../proposals/simplify.md) decides is not repeated.

Each bug says how it is known:

- **run**: a test or a program gave the outcome told here. These ran on Linux on x86-64, but where an item names another system.
- **read**: followed in the code from an input to the outcome, and not run.
- **open**: something outside of the code decides it. The item says what would settle it.

# 1. Proposal

The library's core is sound: no memory error was found in the collections, no wrong result in the arithmetic, the codecs or the numbers, no way out of a
folder by an archive, and no request smuggled past `http`. What is wrong stands at the edges.

**The worst is that input from outside can end a program.** Two records of TLS end a server before its client has proved anything. A folder named `über` in an
archive does so too. Behind the rest are eight causes, each with a structure that removes it.

What changes, in short: a reader that failed stays failed, and a shared test feeds every reader broken input. Errors keep what the system said. `core` gets the
few functions that every format writes by hand. What stands twice gets one owner, above all the state of a window, the drivers of `compress` and the
swapchains of `gpu`.

## 1.1 Input from outside reaches a panic

A panic is right for a mistake of the program. Here the other end chooses it. Seven were reproduced:

| Input | What ends the program |
|---|---|
| a sealed handshake record of TLS that holds nothing, then the start of another | `unreachable()` in `tls`, as the buffer is full for good |
| a connection of HTTP/2 that ends while a request waits for its turn to write | `progress` of a place with no stream |
| an archive with a folder `über` | a text cut inside a character |
| any broken Deflate, where the program calls `step` once more | an index past an array |
| 13 bytes of zstd, under a window limit of the largest `usize` | a sum that overflows |
| the JSON `1e999`, asked for as an `f64` | a `catch` that says it cannot be |
| a watched file that a folder replaces | nothing: the watch never returns, and takes 55 MB more each second |

Each has a small cause of its own. They share one: **no test goes on after an error, and none gives what a reader took to a writer.** Tests turn bits, but each stops
at the first `Err`.

```
before                                        after
bytes ── step ──> Err ── the test ends        bytes ── step ──> Err(why) ── step ──> Err(why), for good
                                                    └─ Ok(value) ── each writer ──> Ok | Err, never a panic
```

- **A reader that gives pieces keeps its error.** Its state is `Reading`, `AtEnd` or `Failed(why)`, and a call after an error gives the same one. `Unpacker` of
  `compress` and `TarReader` have it from then on, and `http` loses the flag `has_failed` by which it did so itself.
- **Each package that reads a format has a test `whatever comes`.** It turns bytes and lengths, cuts the input into pieces, goes on for some calls after an error,
  and gives what was read to each writer. Such a test finds both rows of `compress`, and the zip on which both writers panic (batch 4).

## 1.2 A limit counts something other than the cost

A limit exists at each place, and an input gets past it by costing what is not counted.

| What is counted | What it costs | Then |
|---|---|---|
| the time of each piece of a body | one byte each 59 s holds a connection for as long as the client likes, and 10,000 of them close the server | a rate as well, `body_rate_min` |
| the bytes of a block of HTTP/2 headers | 64 KiB of them copy 266 MB under the session's lock | the bytes that come out |
| the length of a line, by HTTP/1.1 alone | a handler gets a path over HTTP/2 that is refused over 1.1 | the same check in both |
| the pixels of a picture | 268 M of them are said to be 1 GiB, and take 3.2 to 8.6 GB | `bytes_max` of all that `read` holds |
| the files that `extract` makes | `Zip.open` has unpacked every link by then, 39 times the size of the file | the limit goes to `open` |

**A limit is stated in what it protects**: bytes held, bytes copied, or time in all.

## 1.3 An error is dropped where it was understood

The layer that knows why something failed gives one word for several causes, or none. The next layer takes the harmless meaning.

- The resolver on Linux reads `/etc/hosts` as empty where the system has no file left to give. It then asks DNS, and may get **another address**.
- `Fs.real_path` says `NotFound` of a file that is being written, or where there is no `/proc`. `Fs.replace` takes that for "no file yet", and puts a plain file where a
  link was.
- One folder that may not be read ends a whole watch, for good, and the error does not say which.
- `remove_all` stops at the first file that another program holds, and leaves all the rest.
- A rename to another disk is `Other(18)` on Linux and macOS and `Other(17)` on Windows, so no program can answer it by a copy.

And an error that does arrive is hard to show. The example in the log's own documentation, `Log.error("not saved", (path:, why: error))`, does not compile, as no
error implements `Logged`. Eight others print their code: `NotANumber(at: 0)`.

```
before                                            after
hosts file ── any error ──> ""                    hosts file ── NotFound | NoPermission ──> ""
                                                              └─ any other ──> the error of the lookup
watch ── one path fails ──> Err, again and again  watch ── that path is told as Unreadable(why), and the rest goes on
rename ── Other(18) | Other(17)                   rename ── IoError.OtherDisk
```

**One rule for `library/AGENTS.md`**: a caller turns an error into "nothing there" by naming the case, never by `_`. And each exported error is `@non_exhaustive`, has
`Show` in words, and has `Logged`.

## 1.4 `core` leaves out what every format needs

The same few functions stand in many packages, because `core` has them for itself or not at all.

| What | Where it is written by hand |
|---|---|
| a number in a stated order of bytes | some 25 readers, in 9 packages |
| where a text stops being UTF-8 | `core`, `std/lossy`, `std/percent`, `std/terminal`, by two rules that answer differently |
| the ASCII classes of a byte | 7 files, as `core` has them for `char` alone |
| `keep` and `remove_range` of a list | 5 loops that move the whole tail at each step, and 8 pairs of calls |
| a list with commas between | some 55 loops |

```
before: http/h2/frame.hype
u32.from(bytes[at]) << 24 | u32.from(bytes[at + 1]) << 16 | u32.from(bytes[at + 2]) << 8 | u32.from(bytes[at + 3])

after
u32.from_be(&bytes[at..])
```

The rule already has a home in each case: `word_at` of `core` reads a number by one load, and `is_utf8` knows the place and gives a `bool`.

## 1.5 The same thing is written twice, and the copies have parted

This is the cause of the most bugs. In each row the copies were alike once.

| Written twice | What has parted | One owner |
|---|---|---|
| what a program is still to be told of its windows, once for each system | Linux tells no release of a button as the pointer leaves, and tells one of a key that was never pressed; macOS forgets the keys of the wrong window; in all three the first window can starve the others | [`Inbox`](#window-inbox) |
| the driver of an unpacker, in `compress` and in its `deflate` | one believes a stated size up to 32 times the input, the other up to 1,032 | `Unpacking<S>` |
| a swapchain's frames, by Vulkan and by Metal | with two windows, the commands of one pass the check of the other | `Swapchain` |
| the shape of a type in `serial`, by `Encode` and by `Decode` | nothing yet; a type of a program's own that parts cannot read its files back | `Shaped` |
| `LineLog` and `FileLog` | the lines of a file may stand out of the order of their times | `Lines` |
| `Args` and `Commands` | nothing yet | `Args`, by `Self.is_enum` |
| 58 functions of `std` for Linux and for macOS | one tries again after a signal, and the other does not; one compares size and time where it means the file | `platform/posix.hype` |
| the rules for the head of a message, by each version of HTTP | an answer of HTTP/2 that refuses has no `date`; the limit of 1.2 | `ReplyHead.shape` |

## 1.6 Who runs a task is decided in several places

`Tasks.each` puts each new item where only its own worker may take it, and that worker goes on with the loop. So items that come one at a time and compute run **one
after another**: six jobs of 100 ms, up to 8 at once, took 605 ms in `main`, and 310 ms beside another task. This is how a server takes its connections.

The threads for `Tasks.blocking` have the same fault in another form. `run` looks for an idle thread, and `not_started`, for when the system refuses one, does not. A
request may then lie in the line for ever.

```
before                                              after
repeat ──> the slot of this worker, nobody is told  repeat ──> the shared queue ──> an idle worker is called
woken task ──> the slot                             woken task ──> the slot, as the one that wakes it is about to wait
run ──> idle | new | line                           run, not_started ──> place(request, may_start): idle | new | line,
not_started ──> line                                                     under one lock
```

What waits for the outside, a socket, a lookup or a watch, is written four times, each with its own count of who waits. One forgotten count is a false "every task
waits". It becomes one type, [`Bell`](#std-tasks), and one function that counts.

## 1.7 Names and paths come out through closures

A folder's names pass through up to five closures between the system and who asked, and `real_path` is a closure that takes a closure, to give one value. The results
leave by captured variables. `list` gives names alone, so each caller asks the system about every name again, though the folder had said what it is. Nothing exported tells
of a link, or reads one, so a walk goes into them.

```
before                                              after
remove_tree ─> read_names(|name| …)                 Fs.list, remove_tree, watch
                 └─> give_name(|bytes| …)             └─ loop over Names.next() -> Entry { name, kind }
                       └─> read_entries(|entry| …)          one for each system, from an open folder
Fs.list ─> FindFirstFileW, another way on Windows
```

## 1.8 A secret is a plain array that each function must remember to wipe

`crypto` promises that keys are wiped. `Sha256` and its like keep the last block they were given, so an ended `Hmac` still holds the secret that a TLS key is made of. Some
twenty other places hold parts of a key in an `Array`, and leave it.

```
before                                              after
Sha256.reset: state, count                          Sha256.reset: state, count and the block
let scalar: Array<u8, 32> = …   // left             let scalar = Secret.new(…)     // wiped as it ends
```

A type that wipes itself cannot be forgotten, as [`Zeroizing`](https://docs.rs/zeroize/latest/zeroize/struct.Zeroizing.html) is for Rust's libraries.

## 1.9 The target

Only what crosses from one part to another. The inside of a part is designed as its batch starts. A new function of batches 13 to 15 takes `A: Alloc`, by item 2 of
`simplify.md`. `Fs.list` and `Fs.read_link` are operations of an effect, which have no type parameters, so they keep `Heap`.

### `core`

```
// number.hype, for each integer of whole bytes. They panic where there are too few, as an index does.
export fn from_le(bytes: &[u8]) -> T
export fn from_be(bytes: &[u8]) -> T
export fn put_le(self: Self, into: &mut [u8])
export fn put_be(self: Self, into: &mut [u8])

// str.hype
/// Why bytes are no text: how many of them are, and how many after those are no character, or `None` where the bytes end inside one.
export struct NotUtf8 { export valid_len: usize, export wrong_len: Option<usize> }
export fn utf8_error(bytes: &[u8]) -> Option<NotUtf8>

// vec.hype
export fn keep(self: &mut Self, holds: &mut fn(&mut T) -> bool)     // one pass, in order
export fn remove_range(self: &mut Self, range: Range<usize>)

// io_error.hype
export enum IoError { …, OtherDisk, InUse, Other(code: i32) }
```

### `std` files

```
// fs.hype. `Seen` holds the number of the file and its `FileInfo`; `Itself` goes.
@non_exhaustive
export enum EntryKind { File, Folder, Link, Other }
export struct Entry { export name: String, export kind: EntryKind }

Fs.list(heap, path)       -> Result<Vec<Result<Entry, NotUtf8Name>>, IoError>
Fs.info_itself(path)      -> Result<FileInfo, IoError>       // of a link, and not of what it leads to
Fs.read_link(heap, path)  -> Result<String, IoError>
File.flush()              -> Result<(), IoError>

// platform: a loop, one for each system
pub struct Names { … }
pub unsafe fn next(self: &mut Self) -> Result<Option<(name: &[u8], kind: EntryKind)>, IoError>

// watch.hype
export enum ChangeKind { Created, Changed, Removed, Unreadable(why: IoError) }
```

### `std` tasks

```
/// What one task waits for that no task brings about. Each call is under the lock of its owner.
pub struct Bell { is_rung: bool, task: Option<*mut Task> }
pub unsafe fn ring(self: &mut Self, by: Caller)
pub unsafe fn look(self: &mut Self, task: *mut Task) -> Waited    // what was rung goes before a stop
```

A `Source`, a lasting `Operation` and the watch of macOS each hold one. The one function that waits by it also counts, and `Requests` calls it too.

### `window` `Inbox`

```
/// What the program is still to be told, and what it knows. It knows no system.
pub struct Inbox {
    events: Deque<Event>,
    news: Vec<News>,
    focus: Option<Focus>,         // the window with the keys, those held, and what is being composed
    mouse: Mouse,
    fingers: Fingers,
    pads: Pads,
    last_drawn: Option<WindowId>, // the next look starts behind it
}
pub fn next(self: &mut Self) -> Option<Event>
pub fn has_event(self: &Self) -> bool
pub fn open(self: &mut Self, news: News)
pub fn close(self: &mut Self, window: WindowId)              // forgets it in each field
pub fn focus(self: &mut Self, window: WindowId, pads: …)     // reads the pads first, so none held is told as pressed
```

```
// event.hype
Pressed(window: WindowId, button: Button, is_down: bool, modifiers: Modifiers)
Scrolled(window: WindowId, by: Scroll, modifiers: Modifiers)
```

### `gpu`

```
/// The device numbers the frames of all its windows, so a number is of one frame of one of them.
export struct Swapchain { device: &Device, presenter: Box<dyn Presenter>, frame: Option<u64>, unseen: Option<Texture> }
trait Presenter { acquire, present, end }                    // what a backend has of its own

/// What is submitted beside the commands of a frame. It takes the place of four closures.
pub struct FrameSync { before: CommandsHandle, after: CommandsHandle, available: u64, drawn: u64 }
```

### `http`

```
/// A handshake that failed, or a request that was answered or cut off before its handler ran. `Peer` is of item 26 of `simplify.md`.
export struct Refused { export peer: Peer, export error: HttpError }

serve(alloc, listener, over, limits, until, refused: &fn(Refused) + Sync, handler) -> Result<(), NetError>
```

### `serial`, `args`, `crypto`

```
export trait Shaped { shape, is_key }                        // derived, by one body; `saved` asks for it beside `Encode` or `Decode`
export trait Args { … }                                      // of a struct and of an enum; `Commands` goes
pub struct Secret<T: Copy> { value: T }                      // `Destroy` wipes it
```

### Ownership

```
Session                                 Watch
└─ owns a system's State                └─ owns Tree
   ├─ owns Inbox                           └─ owns known: path → Known { seen, state }
   │  └─ owns News, one a window                 state: Plain | Listed(place) | Unread(why)
   └─ owns Frames: the system's objects
      └─ handle WindowId → Inbox.news   Unpacker of any format
                                        └─ owns Unpacking<S>
Device                                     ├─ owns room, Place, State
├─ owns the count of frames                └─ owns S: the stages of Deflate, zstd or xz
└─ lent to Swapchain
   └─ owns Box<dyn Presenter>
```

### Calls

```
Fs.list, Fs.remove_all, Watch.next
└─ platform.open_folder(path) -> OpenFolder                       [I/O]
   └─ Names.next() -> Result<Option<(name, kind)>, IoError>       [I/O, a buffer at a time]

Session.run
└─ a system's loop: translates what comes into Inbox              [I/O]
   └─ Inbox.next() -> Option<Event> ──> the program

Unpacker.step(input) -> Result<Step, UnpackError>
└─ Unpacking.step: Failed(why) gives why, else S.run(input, read, room, place)

Commands ── finish() ──> CommandsHandle ──> Device.submit(commands, Option<FrameSync>) -> Result<u64, GpuError>
                                            └─ Driver.submit                              [I/O: the GPU]
```

### Modules

```
std/net.hype              the effect, Bound, Accepted, Received
std/net/system.hype       SystemNet, which alone picks a system's way
std/net/{stream,udp_socket,connector}.hype
std/tasks.hype            the effect, its errors, join, race, each, timeout, blocking
std/tasks/system.hype     SystemTasks; the same for threads and signals
std/tasks/blocking.hype   the threads for `blocking`; `pool` and `pools` of the heap go to `heap/`
std/log/{lines,line_log}.hype
std/platform/system.hype  one for each subject: files, folders, memory, threads, terminal, clock
std/platform/contract.hype   the types that the systems and `system` share, so neither names the other
std/platform/posix.hype   the logic of Linux and macOS; `linux` and `macos` keep calls, numbers and layouts
window/inbox.hype         and `win32/` in the files that `macos/` has: view, session_state, win32_windows
gpu/vulkan/               `VkResult`, which the common error type names today
```

No shared ownership is added. What stays was looked at: the counts of `SharedDisplay` and `SharedSurface` in `window`, as the display ends after the last window or the last
surface of the GPU, whichever the program lets go of last.

## Decisions

- **The bugs are mended first, and the new interfaces come with batch 9 of `simplify.md`**, whose [order](../proposals/simplify.md#order) holds each batch here. That batch rewrites
  some 1,000 signatures of the library, so a function that is added before it is written twice.
- **A name in an open folder is opened by `NtOpenFile` on Windows**, by item 32 of `simplify.md`, and it lands here, in batch 7. That batch writes the walk over a folder anew, and the
  search for the whole path of each name would be written with it and then deleted.
- **`Fs.replace` gives the new file the owner and the group of the old one, and is `NoPermission` where it may not**, which is the user's choice. The old file stays as it is, and the new one is
  taken away. So nobody else comes to read a file, and nothing is lost with no word.
  - Refused: to keep what may be kept, by which the old group loses its access and no error says so; to write into the old file, as [Vim](https://vimhelp.org/options.txt.html#%27backupcopy%27) may, which is not at once.
  - Cost: a file that another user owns is not replaced, though it and its folder may be written.
- **What `connection` names is taken out of a message as `connection` itself is**, which is the user's choice. [RFC 9110, 7.6.1](https://www.rfc-editor.org/rfc/rfc9110#section-7.6.1) has a
  proxy remove both, and it could not know the names. The note of `http/AGENTS.md` that they stay goes.
  - Refused: a call that gives the names, which a proxy has to know of.
  - Cost: a handler that is no proxy does not see a header that was meant for its hop alone.
- **`serve` gives what failed before a handler ran to a function of the program**, which is the user's choice, as Node has [`clientError`](https://nodejs.org/api/http.html#event-clienterror).
  - Refused: a record of `Log`, as Go's `ErrorLog`, by which the library picks a level and a program cannot count.
  - Cost: each call of `serve` has one more argument, and the program bounds what it writes of a flood.
- **`Pressed` and `Scrolled` have a field `modifiers`**, which is the user's choice, as `KeyPress` has it and Qt's [events](https://doc.qt.io/qt-6/qinputevent.html) do. It is what was held at that moment.
  - Refused: `Session.modifiers()`, which would answer for the last event told and not for now, as events wait in a queue.
- **`Clock.now` counts no time in which the machine sleeps, on any system**, which is the user's choice. Linux and macOS do so already, and a timeout then measures time in which the
  program could run. [Go](https://pkg.go.dev/time) and [Rust](https://doc.rust-lang.org/std/time/struct.Instant.html) leave it to the system.
  - Refused: to count it everywhere, by which every timer fires at waking.
  - Cost: a connection that ended while the machine slept is found out only once its time is up awake.
- **A float is read and written by Russ Cox's [unrounded scaling](https://research.swtch.com/fp), with its whole table**, which is the user's choice, as Go has it in
  [`uscale.go`](https://github.com/golang/go/blob/master/src/internal/strconv/uscale.go). One table of 10,960 bytes serves both, and up to 19 digits need no other way. A prototype in Hype, on the small table refused below, gave what `core` gives
  today for 400,000 texts and 399,756 floats. It read `0.1` in 17 ns for 226, `0.30000000000000004` in 42 for 434, and found the digits of a float in 13 ns, where a float is printed in 1.5 us.
  - Refused: 840 bytes from which each power is made, exact for all 685, at 5.7 ns each; [zmij](https://github.com/vitaut/zmij), as large a table and more code; Clinger's exact case alone, which helps
    short numbers and no printing.
  - Cost: ten kilobytes in each program that reads or prints a float. This turns round the refusal in `core/AGENTS.md`.
- **Each part of a key is wiped, by `Secret<T>`.** [`crypto/AGENTS.md`](../../library/crypto/AGENTS.md) decides it: what a function works with goes with its frame, "but for the bytes of a key,
  a code or a seed, which are wiped there too". The twenty places of 1.8 do not hold to that.
- **A person's logging out of Windows is told as `CloseAsked`, and is refused until the program has closed its windows**, as on macOS. Unsaved work is lost today, and one act of a person
  means one thing on every system.
  - Cost: Windows shows its screen of the programs that hold it up.
- **`from_le` and `from_be` are functions of the integer**, as Rust's [`from_le_bytes`](https://doc.rust-lang.org/std/primitive.u32.html#method.from_le_bytes), and take a slice, as Go's
  [`binary.BigEndian`](https://pkg.go.dev/encoding/binary#ByteOrder) does, since a format holds its bytes as one.
- **`utf8_error` says what Rust's [`Utf8Error`](https://doc.rust-lang.org/std/str/struct.Utf8Error.html) does.** `Str.from_bytes` stays an `Option`, as most callers need no place.
- **`remove_all` goes on past what it cannot take away, and gives the first error**, as Go's [`RemoveAll`](https://github.com/golang/go/blob/master/src/os/removeall_at.go).
- **A connection from a socket to itself is `Refused`**, by the check that Go has in [`selfConnect`](https://github.com/golang/go/blob/master/src/net/tcpsock_posix.go).
- **`body_rate_min` is 240 bytes a second after 5 seconds**, the numbers of [Kestrel](https://github.com/dotnet/aspnetcore/blob/main/src/Servers/Kestrel/Core/src/KestrelServerLimits.cs), whose limits `http` has
  already. The time that a handler takes does not count.
- **A record of TLS with no content is refused, unlike in rustls**, as [RFC 8446, 5.4](https://www.rfc-editor.org/rfc/rfc8446#section-5.4) demands `unexpected_message` for one of a handshake or an alert. It
  joins the README's list of differences.
- **A certificate of a folder of the system is an authority only where it says so.** `add_der` goes on to take any, as there a person chose it.
- **`tls` keeps two things that look like mistakes**, as rustls does both: a server prefers P-384 to X25519, and a client that remembers a group sends a key for that one alone.
- **`Tasks.each` calls a worker for each item.** The cost is one wake an item at the most, beside the system calls of an `accept`.

# 2. Plan

The first twelve batches mend what is wrong and build the insides. They are part of batch 2 of [`simplify.md`](../proposals/simplify.md#order), before the language changes and after
batch 1 of the [C compiler's review](bootstrap-c.md), whose rule on what outlives what holds for the library too. Each stands alone but for what it names. Those from 13 on change
what a program names, and come with batch 9 of `simplify.md`. A test comes with each bug: the input is in the item.

## Batch 1: `tls`

`conn`, `stream`, `ticketer`, `native_certs`, `trust`, `msgs/deframer`

- [ ] **run** `conn.hype:241`: a sealed handshake record with no content is taken, and its bytes are never let go. After `22` and 16,383 zeros as an inner text, and 2,031 bytes of another record, `room()` is `None` for good,
  and `stream.hype:180` ends the program, as `:363` does while the two ends still agree on keys, when nobody has shown a certificate. Refuse such a record of a handshake or an alert by `unexpected_message`, and make both `unreachable()` an error.
- [ ] **read** `stream.hype:239`: `finish` seals its goodbye before it has the turn to write, so a `write` in progress is cut and the other end reads a clean end. Take the turn first. A write after `finish` gets its own error.
- [ ] **read** `native_certs.hype`, `trust.hype`: each certificate in the system's folder becomes an authority, one with `CA:FALSE` too, as Debian's `ssl-cert` writes. Pass over those of version 3 that do not say they are one.
- [ ] **read** `ticketer.hype:86`: a ticket opens for 18 hours where 12 are promised, if nobody comes at the time of the switch. Count from the time it was due.
- [ ] **read** `stream.hype:161`: a refused renegotiation is not told while this end only reads. Send what is left before the wait.
- [ ] **read** `stream.hype:59`: `connect` may take 10 s more than its `time` where Windows judges the certificate. Hand on what is left of it.
- [ ] **open** `trust.hype`, `add_extra`: a root whose key the system cannot read is blamed on every server, on macOS and Windows. Test it with a broken key there.
- [ ] `certificate_error.hype`: an error of Windows is shown as a negative number. In base 16.
- [ ] `common_state.hype:184`: 64 KiB of writing takes three allocations and moves most of it again. Reserve once for all the records.
- [ ] `authorities`, `trust`: `add_pem` adds and takes back, in two stores. `certificates_of(heap, text) -> Result<Vec<Vec<u8>>, AddError>` reads first; `Mark`, `cut_to` and `each_certificate` go.
- [ ] Tests: two writers at once, `finish` beside a write, a stopped write, `InvalidPurpose` by each system's judge, a folder with what is no authority.

## Batch 2: `http`

`client`, `pool`, `headers`, `limits`, `message`, `h1/`, `h2/`

- [ ] Design the inside of a session of HTTP/2: a stream is there from `reserve` on, so `Place` goes, and what this end gave up is a state of what it sends, `Rest.GivenUp(error)`, not of both directions.
- [ ] **run** `h2/session.hype:350`: a client panics where the connection ends, or the request is stopped, before its headers went out.
- [ ] **run** `h2/session.hype:425`: a body longer than its `content-length` takes its bytes from the connection's window for good, so 64 such requests stall it. One line settles the window: what the stream did not keep is given back.
- [ ] **read** `h2/session.hype:1119`: the body of an answer that refuses a long upload is lost, and the program is told that its task was stopped.
- [ ] **read** `h2/stream.hype:87`: a server holds back up to half of the window, so one body that nobody reads can stall the others. Give back also where as much is owed as is left, as Go's [`inflow.add`](https://github.com/golang/net/blob/master/http2/flow.go).
- [ ] **read** `h1/connection.hype:259`, `transport.hype:113`, `h2/mux.hype:266,475`: a body has no time in all (1.2). `body_rate_min`, in both versions.
- [ ] **read** `h2/hpack.hype:79`: a small block of headers is copied 4,000 times its size. Bound what is decoded by twice `headers_bytes_max`, and end the connection past it.
- [ ] **read** `h2/fields.hype:106`: `line_bytes_max` holds for HTTP/1.1 alone. Check each field and `:path`, and answer 414.
- [ ] **read** `h2/session.hype:668`: a stream that the server resets counts as a connection that was gone, so a request that failed is sent up to four times. A case of `HttpError` of its own.
- [ ] **read** `h2/session.hype:534`: a second GOAWAY names a higher stream than the first, which [RFC 9113, 6.8](https://www.rfc-editor.org/rfc/rfc9113#section-6.8) forbids, and a test demands it.
- [ ] **read** `headers.hype:217`: what `connection` names stays in the headers, and nobody can tell which it was. Take it out as the head is read, in requests, answers and trailers of HTTP/1.1.
- [ ] **read** `h2/session.hype:785`: frames that carry nothing are counted over hours and not in a row. **read** `h2/session.hype:892`: 431, 501 and 417 have no `date`.
- [ ] **open** `pool.hype:128`: a hundred requests at once to a server that takes ten may fail, as the pool counts on 100 until the server's settings came. Try it in `mux_test`, and end the trial of a new connection by the settings.
- [ ] `pool.hype:189`: the connection that makes room is the oldest made, not the one longest unused. Take the lowest `heard_at`.
- [ ] `pool.hype:332`: each answer asks every waiting request, and each goes through 100 connections. Measure 1,000 that wait over 100 connections in a `World`; if the time of a request grows with them, count the free ones.
- [ ] `message.hype`: `ReplyHead.shape(method)` says what an answer has, and one function whom a request is for, for both versions. The connection holds `Stop` and `ServerLimits`, which now go through four types that ignore them.
- [ ] Four loops pass over the rest of a body, and become `Reader.skip`. `syntax.hype:115` writes `parse_digits` of `core` again.
- [ ] `h2/stream.hype:208`: `Stream.count` has no caller. A quiet connection keeps 165 KB of buffers: let go of them once all is written.
- [ ] Tests: a `content-length` in the property of the window; `session_test` "in whatever pieces" gives the bytes whole; `server_test.hype:485` counts the answers; secrets dropped for another port and scheme; the listener's errors.

## Batch 3: `compress`

- [ ] Design the one driver: Deflate becomes stages of `Unpacking<S>`, with its state (1.1), one rule for how far a stated size is believed, and a room that grows by need.
- [ ] Add a bench of `Unpacker` in pieces of 64 KiB first. The benches of Deflate hold their time, or the driver stays two and only the state is shared.
- [ ] **run** `deflate/inflate.hype:214`, `zstd/frames.hype:151`: a call after an error panics, or takes back the refusal of a wrong checksum. By `Failed(why)`. `http` loses `has_failed`.
- [ ] **run** `unpacking.hype:131`: `28b52ffde0` and eight `ff` panic under the largest window limit. Let the sum stop at the largest number.
- [ ] **read** `deflate/stream.hype:119`: a zlib stream with a dictionary is `Malformed`. `Unsupported`.
- [ ] `deflate/matches.hype:50`: each call of `pack` clears 384 KiB, so a zip of 10,000 small files writes 3.9 GB of zeros. Size the tables by the input, as zstd's; the same for `zstd/steps.hype:25`. `Matches` and `DeepFinder` share their chains.
- [ ] `LENS_ORDER` and `HISTORY` stand twice; `bit_writer.hype:76` `bits_of_byte` has no caller.
- [ ] `tests/compare.py`: what this package packs is read by `zlib` and `libzstd`, in CI. Only its own reader does so today.

## Batch 4: `archive`

After batch 3.

- [ ] **run** `extract/tree.hype:165`: a folder whose name starts outside ASCII ends the program. Walk the names between the `/`.
- [ ] **run** `zip/listed.hype:144`: a stored file whose sizes stand behind it can hide another, which `bsdtar` lists from a pipe and `unzip -l` does not. Refuse one that holds such a mark that fits, as front and back must show the same files.
- [ ] **read** `zip/listed.hype:89`, `zip.hype:75`: a zip may give a file `x/`, or a link to nothing or with a zero byte, on which both writers panic. `text_of` of `tar/extended` goes to `entry.hype` as the only way to a name.
- [ ] **read** `tar_reader.hype:191`: after an error it reads the content of a file as heads, the fault of [CVE-2025-62518](https://nvd.nist.gov/vuln/detail/CVE-2025-62518). By `Failed(why)`.
- [ ] **read** `zip.hype:33`: links are unpacked before any limit is asked (1.2). `Zip.open` takes `files_max`.
- [ ] **read** `tar_reader.hype:280`: a folder of an old tar is said to be a program.
- [ ] A test `whatever comes` for tar and zip, with each writer behind it. `tests/` with a tree of made names, packed by `tar`, `bsdtar` and Python and compared after `extract`.

## Batch 5: `image`

- [ ] **read** `jpeg/bits.hype:68`: a file of 271 KB with no data makes up more than 2^32 bits, and panics. Stop as soon as `is_past()` holds, asked once a row at the least, which also ends the work for a file cut short.
- [ ] **read** `jpeg/file.hype:85`: a restart marker behind the last data is refused, where [Go](https://github.com/golang/go/blob/master/src/image/jpeg/reader.go) passes over it for encoders that write one.
- [ ] **read** `png/header.hype:88`: a picture of 2^31 - 1 squared overflows under a limit near the largest number. **read** `png/writer.hype:20`: it writes sides that no PNG may have.
- [ ] **open** `jpeg/code_maker.hype:23`: a code of 33 bits would pass the end of `counts`. Room for all lengths, or halve the counts.
- [ ] `read_limits.hype`: `bytes_max` of all that `read` holds, from the head of the file (1.2). `jpeg.hype:18` lets go of its planes before the picture is turned.
- [ ] `turn.hype:93`: a photo that lies on its side is turned a pixel at a time, down its columns. Time one with orientation 1 and 6; past a tenth more, go by blocks.

## Batch 6: `std` tasks, threads and signals

- [ ] Moves alone: the layout of 1.9 for `tasks`, `threads`, `signals` and the two pools of the heap.
- [ ] **run** `tasks.hype:309`: `Tasks.each` runs what comes one at a time one after another (1.6). A test holds it to its number at once.
- [ ] **read** `tasks/pool.hype:135`: a request may wait for ever where the system refuses a thread as another goes idle. One function places a request.
- [ ] **read** `tasks/operation.hype:140`: on Windows, `leave` asks for the cancel after it let go of the lock, when another worker may have given the memory back. Ask within it.
- [ ] **open** `tasks/poller/macos.hype:62`: a far timer panics, as the system refuses a wait of over some 10^8 s. Hold it to 10^6 s, as [Go](https://github.com/golang/go/blob/master/src/runtime/netpoll_kqueue.go) does. `Tasks.sleep` of the longest `Duration` on a Mac shows it.
- [ ] **read** `tasks/worker.hype:211`: a worker that takes several tasks of another tells nobody of the rest.
- [ ] `Bell` (1.9). `Pool.finish` takes a closure that one caller of three needs: `is_done` for all, and each has its loop. The comment on the order of locks names all of them.
- [ ] `Monitor.look(&T)` reads without asking everyone who waits. `http` reads so at seven places.
- [ ] The threads for `blocking` end after they were idle for a while, and lookups that were given up do not take all 512.
- [ ] Tests: a stop against a completion on several threads, by a `receive` under a `timeout` of 20 us; `examples/echo` under `perf`, for the share of the one lock `waits`.

## Batch 7: `std` files

- [ ] Design `Names` and `Entry` (1.7), and what `posix.hype` takes over. `platform/system.hype` parts by subject, and its circle with the systems goes. The new operations of `Fs` come in batch 14.
- [ ] On Windows a name in an open folder is opened by `NtOpenFile` from its handle on, so `Place`, which clears 128 KB of stack for each name that is removed, and the question where it is go. Why a file is
  refused is asked of `RtlGetLastNtStatus`, if that ends the wait of up to 50 ms. Both entries of `std/src/fs/AGENTS.md` refuse it for an older bootstrap.
- [ ] **read** `platform/linux.hype:542,536`: `real_path` says `NotFound` of a file that is written meanwhile, or where there is no `/proc`, and `Fs.replace` then destroys a link. Compare the file and not its size, and give what failed.
- [ ] **read** `platform/linux.hype:209`, `platform/macos.hype:117`: `Fs.replace` loses the owner and the group. `open_for` sets both, and is `NoPermission` where it may not. It also leaves its new file where the mode cannot be set. A file whose group the program is not in shows it.
- [ ] **read** `platform/windows.hype:440`: a new file in a folder that may not be written is tried 50 times, for some 0.8 s. Stop where nothing is at the path.
- [ ] **read** `platform/remove_tree.hype:58`: it stops at the first thing that stays. Go on, and give the first error.
- [ ] **open** `platform/windows.hype:695`: a rename does not wait for a virus scanner that holds the file, as a removal does. Hold one for 10 ms and rename over it; then one rule for both.
- [ ] **open** `platform/windows_child.hype:368`: a child's write of no bytes may end its output. Write `""` and `"a"` to a pipe and read twice.
- [ ] **open** `platform/linux_child.hype:97`: under `vm.memfd_noexec=2` no child with an input starts. Ask with `MFD_NOEXEC_SEAL`, and without it on `EINVAL`.
- [ ] **read** `platform/macos.hype:149`: any error of the barrier is taken for "not there", so one of the disk may be hidden. `fs.hype`: a rename of two hard links to one file does nothing on Linux and macOS, and says `Ok`: its documentation says so.
- [ ] **read** `platform/windows.hype:891`: `Clock.now` counts sleep on Windows alone. [`QueryUnbiasedInterruptTimePrecise`](https://learn.microsoft.com/en-us/windows/win32/api/realtimeapiset/nf-realtimeapiset-queryunbiasedinterrupttimeprecise), in units of 100 ns, and
  whatever Windows waits by for `sleep` and a `timeout` leaves sleep out too. The page names `kernel32.dll` and links by `mincore.lib`: look which has it.
- [ ] `reading.hype:18`: 100 MB are read in 110 pieces, with up to 128 MB of copies. Start with the size of the file, 64 MiB at the most, and go on to its end.
- [ ] `terminal/screen/device/posix.hype` branches on the system six times for a number that is wider on one.
- [ ] Declarations with no caller: `RemoveDirectoryW` in `kernel32.hype:210`, and in `platform` `core_foundation.hype:80` and `carbon.hype:18`.
- [ ] `library/AGENTS.md`: "`platform/system.hype` alone tells them apart" is one file for each subsystem in the code, and should say so.

## Batch 8: `std` watch

After batch 7.

- [ ] Design `Known.state` (1.9), by which a path that cannot be read is told and looked at again, and the rest goes on.
- [ ] **run** `watch/tree.hype:213`: a watched file that a folder replaces never lets `next` return. Of a watched file only its own folder is listed.
- [ ] **read** `watch.hype:192`: one folder that may not be read, or one name that is no text, ends the watch for good.
- [ ] **read** `watch/macos.hype:105`: a watch of one file is woken by all that changes below its folder.
- [ ] `watch/tree.hype:192`: three copies of each path as it starts, and a map that is thrown away.

## Batch 9: `std` net

- [ ] **read** `net/names/resolver.hype:60,203`, `servers.hype:99`: a file that cannot be opened counts as empty, and "too many open" as no answer (1.3).
- [ ] **run** `net/readiness.hype:43`: a client that asks again and again for a port of its own machine, where nobody listens, got itself after 4,205 tries. `Refused`.
- [ ] **read** `net/names/message.hype:200`: an address `::ffff:127.0.0.1` from DNS stays one of IPv6 on Linux alone, by which a check for local addresses is passed. Make it plain in the one type that keeps answers, which also holds the 16 of each kind and is in `World` too.
- [ ] **read** `net/network.hype:159`: a name given to a `World` with a dot at its end is never found.
- [ ] **open** `net/socket.hype:73`: whether one may listen at `any(p)` and another at `local(p)`. Linux refuses. A shared case tells for the others; if one allows it, the user decides.
- [ ] `net.hype:182`: the race of addresses keeps a lock and two channels in step. One `Monitor`.
- [ ] `accept` goes on past an error of a single connection, and its documentation names the two that a server waits out. `http` and `examples/echo` differ in it now.
- [ ] Tests: the system's lookup on macOS and Windows, which no test reaches.
- [ ] `net/socket.hype:181`: five calls set what an accepted socket has from its listener on Linux. Read them back on each system, then set them once.

## Batch 10: `serial`, `args`, `crypto`

- [ ] **run** `args` `args.hype:145`: `level: Option<u32> = Some(3)` is `None` where it is not given, and the help says 3. The default first.
- [ ] **run** `serial` `json/value.hype:64`: `to_f64` of `1e999` panics. Infinite with its sign, as its documentation says. The checks at `json_source.hype:445,454` can never fail, and go.
- [ ] **run** `serial` `hon/hon_sink.hype:69`: `1E5` of JSON is written to `.hon` as it stands, and cannot be read back. Write `1e5`.
- [ ] **read** `serial` `decode.hype:574`: a `Box<Option<T>>` that is left out does not come back. `where_missing` takes the heap.
- [ ] **read** `serial` `saved/checked_sink.hype:145`: a hand-written `encode` with too few items, or two values for one, writes a file that nobody can read. Count at each end; `json_form.hype:63` says a wrong count today.
- [ ] **read** `serial` `saved/plan.hype:16`: some 43 types in a chain make an older file unreadable. A list of what is to do, for a recursion.
- [ ] **read** `args` `line.hype:321`: a `@Rest` beside a `@Sub` can never be filled. A `Flaw`. **read** `line.hype:205`: `-qh` gives no help. **read** `help.hype:161`: a default runs past the width.
- [ ] **read** `crypto` `hash.hype:31`: `reset` leaves the last block, so an ended `Hmac` holds its secret. Wipe it, and the clones that a sum makes.
- [ ] `crypto`: `Secret<T>` for each cipher, MAC and part of a key.
- [ ] `crypto` `rsa.hype:136`: PKCS #1 takes the name of a hash, and PSS its type. The name for both. `ed25519.PublicKey` has no `Eq`, and `Shake` no `clone`. The README leaves two differences out.
- [ ] `crypto` `chacha20.hype`: 16 KiB take 47 us, and 4.6 by AES. Try four blocks at a time.
- [ ] `serial` `cursor.hype:61`: JSON is asked for comments up to six times a number. Return at once, and keep it if the benches of JSON move.
- [ ] A test holds what `wipe` promises.

## Batch 11: `window`, `gpu` and `linear`

- [ ] Moves alone: `win32_windows.hype` parts as `macos/` does, and `NSRange` and the types of blocks go from `metal.hype` to `objective_c.hype`.
- [ ] Design `Inbox` (1.9) and fit the three systems to it. `tests/events` opens two windows.
- [ ] **read**, mended by `Inbox`:
  - `linux/mouse.hype:79`: no release is told where the pointer leaves with a button held.
  - `linux/keyboard.hype:51`: a release is told of a key that never went down in the window, as Alt after Alt+Tab.
  - `linux/touch.hype:44`: a finger that is down as its window closes spoils the next touches.
  - `macos/mac_windows.hype:432`: closing any window forgets the keys and the text being composed of the one in use.
  - `win32_windows.hype:514`, `macos/view.hype:575`: a pad's button that is held as a window gets the keys is told as pressed.
  - `linux/desktop.hype:347` and both others: a window that draws at each turn starves those behind it.
- [ ] **read** `linux/text_input.hype:150`, `win32_windows.hype:1050`: from a text to a password field, the input method is not told, and may learn the password. Tell it anew where the purpose changes.
- [ ] **read** `platform` `windows/game_input.hype:192`: with no installer's entry, `\GameInputRedist.dll` of the current drive is loaded, which others may have put there. No entry, no candidate.
- [ ] **read** `linux/repeat.hype:27`: a rate of 0 while a key is held types without end. **read** `linux/portal.hype:115`: a dialog service that says nothing stops the program for 2 s at each question.
- [ ] **read** `pace.hype:50`: a window may stop drawing after a picture outside of a `Redraw`. **read** `win32_windows.hype:824`: `has(Gamepads)` loads a library at each call. `macos/mac_windows.hype:554`: the text around the caret is copied at each frame.
- [ ] **read** Linux, small: no `FilesLeft` where the seat goes; a `Resized` to a size already read; a second global of one name leaks; `NameOwnerChanged` is taken from any program.
- [ ] **open** Linux: a picture before the first `Redraw` breaks the protocol (`examples/triangle` with one draw before `run`); a title of 5,000 bytes ends the connection. winit cuts one at 1,024.
- [ ] **open** macOS: a layer is used after its window closed in its own first `Redraw` (`NSZombieEnabled`); the block of `gpu` `metal/commit_watch.hype:62` may be freed while the system holds it, which a block of the stack mends, as `file_panel.hype:25` has.
- [ ] **open** Windows: fullscreen on a monitor of another scale gets the wrong size. Two monitors, at 100% and 200%.
- [ ] **run**, on a Mac of CI: the picker of folders in the [log](../ISSUES.md). The panel selects each parent of the folder in turn, some 40 to 70 ms after it opened, and the test accepts it before the last. The hand of the test waits until `URLs`
  holds the folder. This is a fault of the test and not of the library.
- [ ] **read** `macos/keyboard.hype:58`: a key that is held as a window gets the keys is told as `Repeated`, and on Windows, `win32/keyboard.hype:171`, as `Pressed`. One answer, in `Inbox`.
- [ ] Windows' logging out is told as `CloseAsked` and refused, as on macOS.
- [ ] `Pressed` and `Scrolled` tell the modifiers (1.9), from what the system says with the event and not from the keys that the window was told of. A test holds Ctrl from before the window has the keys.
- [ ] `linux/bus/connection.hype:70`: `read` and `next` for a closure that changes six fields. `linux/desktop.hype:140`: each report of a pad clears 64 KiB, as what `poll` said is not kept.
- [ ] **read** `gpu`, `vulkan_swapchain.hype:168`, `metal_presenter.hype:202`: with two windows, commands of one are presented by the other with no panic. `Swapchain` and `FrameSync` (1.9). A test has two.
- [ ] **read** `gpu`: nothing refuses what a format cannot do: four samples that are copied or resolved from `R32Uint`, a blend of it, a volume of depths. One table, asked by the four constructors.
- [ ] **read** `gpu` `vulkan/recording.hype:123`: `Clear` writes the bits of a float to a picture of integers.
- [ ] **read** `gpu` `device.hype:179`, `texture.hype:190`, `memory.hype:199`: memory or the table is said to be full while some could be had. One path: collect; submit and wait; end the empty blocks; take a smaller one. `Pools` takes a trait of two functions, so a test needs no GPU.
- [ ] **open** `gpu` `metal/metal_commands.hype:257`: of what overlaps, only the first pass waits for what came before. A dispatch, then two passes that read what it wrote, under `MTL_DEBUG_LAYER`, which `numbers.py` sets by itself.
- [ ] **open** `gpu`: with a loader and no driver, `Refused(-9)` for `NoDevice`; over 16,384 draws of one list on Metal; `examples/cube` while its window is resized on Windows, which takes its size from the picture.
- [ ] `gpu`: what is of another `Device` is refused. `Recording` holds the device, the commands and the recorder, which go together everywhere. `Perspective` asserts its `aspect`.
- [ ] `gpu` `buffer.hype:113`: a picture is written a byte at a time, by a call each. Time 33 MB against one copy.

## Batch 12: `std` log and terminal, and what is left

- [ ] **read** `log/file_log.hype:28`: on a full disk a record is torn, and the next one stands on its line. `Lines` (1.5) knows that a line was torn. `log.hype` parts by its types.
- [ ] **read** `terminal/screen/device/windows.hype:108`: a broken half of a character writes 2 bytes past the buffer of the console, and can block for good. `Utf8Writer` takes a slice, and what turns records into bytes is a file with no system in it, and tests.
- [ ] **read** `terminal/screen/shown.hype:177`: two threads that open the first `Screen` at once leave the terminal raw. **read** `terminal/screen/sequences.hype:97`: a sequence of 65 bytes eats the next key. **read** `terminal/screen/device.hype`: a size of 0 by 0 reaches the program.
- [ ] **read** `uuid.hype:43`: past the last time it holds, `by_time` starts again at the first. `base64.hype:119` allocates twice. `Date.parse` gives no place of the mistake: `TextError`, with the time zones.
- [ ] **read** `core` `path.hype:54`: after `\\?\` a `/` parts no names, and `join` writes one. `Root` says what does. **read** `path.hype:90`: `is_inside("/w/", "/w//a")` is false.
- [ ] **run** `http` `README.md:20`: its example does not compile, as `client` and `answer` are open at a `?`. Close them by `defer`, and have the gate check the blocks of each README.

## Batch 13: `core`

From here on with batch 9 of `simplify.md`, after its item 2.

- [ ] `from_le`, `from_be`, `put_le`, `put_be`; `utf8_error`; the ASCII classes of a `u8`, and `eq_ignoring_ascii_case` of bytes; `keep`, `remove_range` and `sort_by_key` of a list; `rsplit_once`; `reserve` of a map; `min` and `max` of a float by the rule
  of [`Simd`](../DESIGN.md); a list shown with a separator. Each takes the place of the code that the library writes for it now, but for the translated files.
- [ ] `lossy`, `percent` and `terminal/screen/sequences` go by `utf8_error`, so `E2 82 62` gives one U+FFFD everywhere.
- [ ] Floats by unrounded scaling. `Digits.shortest` of `float_text.hype` goes. `decimal.hype` stays for a text of more than 19 digits whose first 19, and those plus one, give two floats; `show_fixed` stays too. `Format`
  gives an `f16` and an `f32` constants of their own, so each is rounded once. The table is a `comptime` value made by `Big`, or is written out if that slows the check of `core`, and a test holds each entry to
  `Big`. Tests: both ways side by side over random digits and powers, the smallest floats, powers of two, and ties.
- [ ] `runs.hype:84`: a walk of a `SideTable` finds its run anew for each value, and `clear` too, from the last. A step that gives whole runs. Time the end of 100,000 values of each container first.
- [ ] `ordered_map.hype:640`: its iterators cannot go to another thread, as all others can. `map.hype:58`: `len` and `clear` ask for `Hash`. `sync.hype:72`: `Once` holds a `Mutex` and not its own copy of one. The word at a time by which texts are compared is for all bytes.

## Batch 14: `std` for programs

- [ ] Moves alone: `net.hype`, by 1.9. Items 24 and 26 of `simplify.md` come behind it.
- [ ] `Entry`, `Fs.info_itself`, `Fs.read_link`, `File.flush`, `IoError.OtherDisk` and `InUse` (1.9).
- [ ] The rule for errors (1.3), and each error held to it: `Logged` in `log/logged.hype` for those of `core` and `std`; `Show` in words for `ParseError`, `UnpackError`, `ArchiveError`, `ExtractError`, `ImageError`, `UnwritableError` and both `Unsupported`, and
  for `StopError`, which has none; `@non_exhaustive` for those of `image`, `FolderError`, `OpenError` and `ReadErrorKind`, and for `Color`, `EntryKind` and `ZipMethod`. The example of `log.hype:88` becomes a case.
- [ ] An `Env` of given variables and a `Clock` that is set are exported, which 14 tests write for themselves.

## Batch 15: the other packages, for programs

- [ ] `serial`: `Shaped`; `write_to` for JSON and `.hon`, as the other two have it; the line and the column of an error; a map's key in the path of one.
- [ ] `args`: `Args` for a struct and an enum. `Command.args` and its like can be given a list of `String`.
- [ ] `http`: `HttpError.status()` and `Request.refuse(error)`, as each handler maps errors by itself now, and the 413 that the documentation tells is sent by none; `Answer.moved_to`; statuses 406, 410, 412 and 416; `Refused`, and the function of `serve` that is given one (1.9), with a test for a failed handshake, a 400 and a 408.
- [ ] `tls`: `server_name()` and `version()` of a connection; `ServerName.parse` says why; `peer()` with no `Option`; one call that connects by a name under one `time`.
- [ ] `archive`: `Zip.file(nth)` gives a file in pieces and `TarWriter` takes one so, as a tar is read today; `ZipWriter.add` gives an error for what data can bring, a name twice or one too long.
- [ ] One word for one thing: an error in another is `error`, never `why`; `Modifiers` of `window` has the names of the terminal's; options go by value; `finish` for the archive writers too.
