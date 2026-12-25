# The whole: root causes, ownership, dependencies, order

This is the plan for the whole project. This file holds what no single area shows: the root causes, who owns what, how the packages depend on one another, the order of all batches, and the decisions of the whole.
Each area has a file `review-<area>.md` beside it, with its proposal (types, ownership, calls, files, decisions, questions) and its batches. Whoever addresses an item deletes it, and whoever empties a batch deletes its row in section 4. The files go with their last item.
There are 257 batches with 815 items in ten areas. No question for the owner is open.

| Area | What it is about | Batches | Items |
|---|---|---|---|
| `soundness` | rules of the language that are broken, in both compilers | 18 | 57 |
| `sema-tables` | `Program`, declarations, the solver, layouts and instances of `hype` | 29 | 82 |
| `sema-bodies` | the check of a body, its lowering, the borrow check and the comptime machine | 22 | 53 |
| `c` | the bootstrap, `compiler/c` | 24 | 80 |
| `backend` | `ir`, `codegen` and `link` | 37 | 91 |
| `front` | text, syntax, formatter, errors and the editor | 26 | 88 |
| `driver` | the driver, manifests, collections and targets | 26 | 55 |
| `core-std` | `library/core` and `library/std` | 25 | 130 |
| `net-libs` | `library/crypto`, `library/tls` and `library/http` | 22 | 79 |
| `harness` | tests, CI, editors and documents | 28 | 100 |

"Hype" is `compiler/hype`, "C" is `compiler/c`. A place is `path:line` in the tree at commit `b7d0f43e`. "By reading" marks what no run has shown.

## 1. Root causes

Each stands in several areas, and most batches repair one of them. The most important is first. Section 1 of each file has them in more detail.

1. **One rule is worked out in several places, and the places drift.** A signature is read once for the caller and once for the body. Whether two types could be one is asked by two walks. C guesses the type of an operand and then infers it.
   What to save for a C caller is gathered by three routes. The members of a workspace, the end of `"""` and the kind of a marker each have two or more readers. One copy forgets a case, and a wrong program is taken or a right one refused.
   Areas: `soundness`, `sema-bodies`, `sema-tables`, `c`, `backend`, `front`, `driver`.
2. **What was checked is looked up again before it is used.** The lowering checks an index and keeps the path to it, and a guard changes what the path leads to. `std` asks what stands at a path and then acts on its text.
   The cache keeps an answer under a name that can move. The editor writes a rename over places of an older text. Memory is read past its end, and files outside a tree are deleted.
   Areas: `soundness`, `core-std`, `driver`, `front`.
3. **What comes from outside is trusted as if the code had made it.** `http`, `tls` and `crypto` panic on what a peer sent, and a panic ends the process. Received headers and headers to send are one type. `git` inherits the variables and hooks of whoever starts `hype`.
   The rules of each system (an empty message in a pipe, a stream that does not wait) reach the program.
   Areas: `net-libs`, `core-std`, `driver`, `front`.
4. **"Not known" is answered as "no", "none" or a number.** A header that is not read yet has no bounds, a passed depth lacks the trait, a size that does not exist is the largest number, a type that was given up is `()`, and an address in a comptime value is 0. Each is a wrong answer with no error, or an error that depends on the order of the source.
   Areas: `sema-tables`, `sema-bodies`, `soundness`, `c`.
5. **A walk or a wait has no bound of its own, or a bound on one measure alone.** Types grow in breadth, supertraits go in a circle, a comptime step costs 1 whatever it moves, a try of a test never ends, HTTP bounds a body and not the lines between its chunks, and the harness starts programs with no limit.
   A few lines hang both compilers, and a slow peer holds a server.
   Areas: `sema-tables`, `sema-bodies`, `c`, `front`, `driver`, `net-libs`, `core-std`, `harness`.
6. **One fact is kept in several words that are written one after another.** The free places of the client's pool are a counter, a channel and a count of who waits. A connection of HTTP/1 has five atomics, and an idle worker five flags.
   In C a struct is copied, and the copy goes on living. A reader between two writes sees a state that never was, and one path forgets a word.
   Areas: `net-libs`, `core-std`, `c`, `sema-tables`, `front`.
7. **A check that cannot fail looks like one that passes.** Two tests look for files that nothing writes, h2spec is green when it prints nothing, and four filters hide where the two compilers differ. The tests of `ir` hold text and not what a function does. This is why the faults above got through.
   Areas: `harness`, `backend`, `c`, `front`, `driver`, `net-libs`.
8. **An error loses its kind or its place on the way.** The driver turns an error of the backend or of a manifest into text, a hash that differs is told as a wrong encoding, C marks a function invalid and tells nobody, and a wait has no error for a time that is up.
   Areas: `front`, `driver`, `c`, `core-std`, `harness`.
9. **What is exported is not built to grow.** An effect cannot gain an operation, enums that a system or a protocol extends are closed, and names differ between siblings. It is cheap now and a break after the first release.
   Areas: `core-std`, `net-libs`.
10. **The order of the parts is written nowhere, so files and types grew by addition.** `Program` has 114 public fields, `Lowerer` 32 and the reader of declarations 26. A type and what acts on it share a file, which is what closes every large ring of modules: 149 files of `sema`, 39 of `std`, 25 of `link`.
    Areas: `sema-tables`, `sema-bodies`, `backend`, `core-std`, `front`, `c`.

What is slow has no common cause beyond two: what is finished stays in the buffer it grew in, and a question that is asked often is answered by a scan. Both are in wave 5.

Shared ownership is not a problem of the compilers. `compiler/hype` has no raw pointer, no `unsafe` and no global, and its locks and counters live for one call. C has one arena and no static that changes.
The sharing is in `library/std` (the scheduler), `library/http` and `library/tls`, and most of it has a reason.

## 2. Target

### 2.1 Ownership graphs

`═══ thread` marks a thread boundary. What stands below it is used by several threads at once. The graphs show the target. Where an owner of today differs, the line names the batch that changes it.
Each area draws its own part finer, in section 2 of its file.

#### `hype` as a compiler: `check`, `build`, `run`

```
main                                            one thread; [I/O: args, files, git, output]
├─ owns PackageLoader                           for the load
│  ├─ borrows &mut Program
│  ├─ owns PackageGraph
│  │  ├─ owns Vec[PackageNode], Vec[WorkspaceNode]   dependencies are indices into the nodes
│  │  └─ owns Map[ContentHash, Kept]            [I/O: cache]
│  └─ owns Vec[LoadedFile]                      until `declare` moves each file into Program (driver-25)
│     ═══ threads (scoped): one `&mut LoadedFile` a call, for the parse (front-23)
├─ owns Session
│  └─ owns Program                              the only owner of every table of the checked program
│     ├─ owns Sources, Types, Defs, Members, Adts, Traits, Solver, Layouts, Closures, Data,
│     │  Instances, Tables, Frames, Told, Progress     each a struct with private fields (sema-tables-13, -14, -17, -20)
│     ├─ owns Option[Editor]                    each checked body, for an editor alone
│     └─ Instances owns the Mir of each         handle InstanceId → its row
├─ Resolver, Checker, Lowerer, Borrowck, Machine   each borrows &mut Program or &Program for one step
│  ├─ Checker owns BodyTables → moves its HirTables into Hir (sema-bodies-17) → Lowerer reads Hir, gives Mir → `Program`
│  ├─ Checker owns BodyRoom                     buffers, lent for one body and given back empty (sema-bodies-21)
│  └─ Machine owns the memory of one `comptime` run
├─ owns Functions                               Map[InstanceId, ir.Function], each by itself
│  └─ made by `Functions.build`, borrows &Program
│     ═══ threads (scoped, joined before the call returns)
│     ├─ shared   Atomic next                   which function is next
│     ├─ borrows  &Program, &Functions of the rounds before
│     └─ owns     Worker (one a thread): Builder, Rewriter, Threader, Searcher, Inliner, made
├─ owns Object                                  handle SymbolRef → its functions, data, imports
│  └─ made by `Compiler[M]`, borrows &Program, &Functions
│     ═══ threads (scoped, one pass over all functions: backend-24)
│     ├─ shared   Atomic next
│     └─ owns     Writer[M] (one a thread): assembler, allocator, code, links; joined in order by one thread
└─ owns Linked                                  bytes of the file; made by `link.executable`, borrows &Object (backend-6)
   ═══ threads (scoped): each piece of the file is written by one thread, split by `&mut` parts
```

- `hype run` starts the program as a child process. Nothing is shared with it.
- The check runs on one thread. No table of `Program` is written while a thread runs: `ir`, `codegen` and `link` take it by `&`.

#### `hype lsp`

```
serve                                           one thread; [I/O: stdin, stdout]
├─ owns Frames                                  bound 256 MiB
├─ owns out: String
├─ owns Server
│  ├─ owns Documents: Map[name, Document]       Document owns SourceFile; Home is a folder's name
│  ├─ owns Vec[Workspace]
│  │  └─ State.Read owns Program
│  ├─ owns Told                                 what the editor was sent
│  └─ owns questions                            bound 256; one that is given up leaves the queue (front-6)
└─ Work.Read owns Program → driver.editor → Program back into its Workspace
                                                moved both ways, so no two hold it
```

- `Checked` and `Listener` borrow a `Program` for one answer.
- An answer that takes long asks between two steps whether input waits; no second thread reads it.

#### `hype test`

```
test_run.run
├─ borrows &[PackageTests], owns Vec[Listed]
├─ owns Mutex[TestReport], Mutex[Vec[(at, first)]], Mutex[Option[LoadError]], Atomic next
├─ ═══ Threads.run (at most `--jobs`, or one a test; joined here)
│     ├─ borrows the four above
│     └─ owns one child process at a time       channel: two pipes, a tail of 64 KiB kept of each
└─ CaseTest.find for each test that failed      one after another
   ├─ owns CaseSearch, first, failed: Mutex, wanted, is_late, is_cut: Atomic      (`is_cut`: driver-10)
   └─ ═══ Threads.run (at most 16)              each owns one child process at a time
```

- The locks end by `into_value` after the join, so their lifetime is this one call.

#### A program with `std`'s tasks and threads

```
process
├─ start words (9, zero at start)               the only globals; see 2.2
│  ├─ argc, argv, envp, LIST, PANICKING, ALLOCATIONS     plain words; LIST has a lock in its own word (core-std-11)
│  ├─ FREE     → stacks and places of the heap's pools
│  ├─ runtime word → owns Pools[64]             never given back; each {lock, Pool}; handle: thread's number
│  └─ SCHEDULER → owns Scheduler                never given back: threads use it until the program ends
├─ Scheduler ═══ shared by every worker and every pool thread
│  ├─ owns workers[one a processor]
│  │  ├─ owns queue: Mutex[Queue]               intrusive list of Task
│  │  └─ owns timers: Mutex[Timers]             intrusive heap of Timer
│  ├─ owns idle: Mutex[Idle]                    which worker waits, and how: one state each (core-std-20)
│  ├─ owns waits: Mutex[Waits]                  every link of Scope, Group and Task, and how many tasks there are (core-std-6)
│  ├─ owns Pool: Mutex[State]                   ═══ at most 512 threads; past it a request waits
│  ├─ owns Poller                               [I/O: epoll, kqueue, IOCP]
│  ├─ owns Requests                             who waits for a signal to stop
│  └─ list of Source                            each Source lives in its socket's record
├─ main's frame
│  ├─ owns its values, and Task, Scope, Timer, Waiter, Request while it waits
│  │     the scheduler's lists point into the frame; the frame cannot end before the node has left its list
│  └─ owns the frames of `both`, `repeat`, `race`: joined before it goes on
├─ Channel[T], Monitor[T], Leases[T]            owned by a frame, borrowed by its tasks
│                                               channel(bound given by the caller); Leases bound `count_max`
└─ Threads.run, both, each                      ═══ scoped: joined before the call returns
```

The same for HTTP over TLS:

```
Client
└─ owns Pool ═══ shared by the tasks that ask
   └─ owns Monitor[PoolState]                   three owners today, see 2.2 (net-libs-12)
      ├─ owns kept: connections                 bound `connection_count_max`
      │  └─ h1.Connection | h2.Mux owns TlsStream owns TcpStream
      │     ├─ reading half, writing half       channel(1): the value is the turn
      │     ├─ Mux owns Monitor[Session]        handle StreamId → Stream
      │     └─ TlsStream owns Mutex[ConnectionCore]
      └─ owns trials                            handle TrialId → which protocol a server speaks
Server
├─ owns Stop                                    told once to every connection
└─ a task for each connection                   bound: the server's limit; owns its Connection and its requests
```

#### `bootstrap-c`

```
main                                            one thread; [I/O: files, git, output]
├─ owns Arena                                   the only owner of every node; lives until main returns
│  └─ borrows jmp_buf of main                   out of memory ends in main, never in a caller
├─ owns Command
└─ dispatch
   ├─ Program ─ Workspace ─ Package ─ Module    all in the arena, pointers down and up
   ├─ Checked                                   borrows Program; Function, Type, Trait, Constant in the arena
   │  └─ owns a table of records, functions, dyn tables    handle: hash → node of the arena (c-21)
   ├─ Mir of each Function                      in the arena; Instruction.at → Expr, read only
   ├─ Machine                                   owns stack pages, Storage, and System by value
   │  └─ System owns FileSlot[1024]             `driver` hands `sema` a table of calls (c-19)
   └─ image writer                              borrows the arena, writes one buffer
```

### 2.2 Every case of shared ownership and hidden mutation

How the table was made. Comments and texts were blanked first, and `use` lines left out.

| Search | Over | Found |
|---|---|---|
| `\b(Mutex\|Atomic\|Channel\|Monitor\|Leases\|Lease)\b\s*(\[\|\.new)\|\bShared\s*(\[\|\()` | every `.hype` of `compiler/hype`, `library`, `tests`, `examples` | 325 lines: compiler 26, core 17, std 121, http 60, tls 10, crypto 0, tests 91, examples 0 |
| a raw pointer in a field of a struct or an enum | `compiler/hype`, `library`, `examples` | 104 fields: core 11, std 84, tls 9, all others none |
| `start_words(`, `shared_word(`, `start_data(`, `.leak(`, `cast_mut(` | the same | 48 lines |
| objects at file scope and `static` locals | C, sources and tests | 51 and 28, all `const`; one `extern char **environ`; no `_Atomic`, no `_Thread_local`, no thread |
| pointer fields of structs | C | 665, all into the one arena or into a caller's buffer |

Five of the 26 lines in the compiler are names of enum cases and of a struct called `Shared`, which own nothing together (`compiler/hype/sema/src/program/options.hype:74`, `compiler/hype/sema/src/program/solve.hype:66`).
A line that uses a value, and does not declare or make one, is under the row of its declaration. "Kept" says why no single owner can exist.

**`library/core`**

| Place | Shares | Verdict |
|---|---|---|
| `library/core/src/shared.hype:9`, `Shared[T]` | a value written through `&` | Kept. It is the one primitive: `Mutex` and `Atomic` are built on it, and nothing else in the repository may use it. |
| `library/core/src/sync.hype:10`, `Mutex`; `:45`, `Atomic` | a value between threads | Kept, the primitives. |
| `library/core/src/arena.hype:19`, `:24`, `:28` | the cursor, moved through `&Arena` | Kept. An arena gives `&mut` out of `&self` by design. It is never `Sync`. |
| `library/core/src/box.hype:16`, `vec.hype:29`, `deque.hype:22` | nothing | One owner of a block. |
| `library/core/src/ordered_map.hype:47`, `:58`, `:65`, `:420` | a node between its parent and its child | Kept. One owner, the map; the way up never leaves the module. |

**`library/std`: words of the process** (core-std-11)

| Place | Shares | Verdict |
|---|---|---|
| `library/std/src/platform/system.hype:181-215`, nine words | arguments, variables, allocations, panics, free places, scheduler | Kept, forced. A panic on any thread, the allocator and a signal handler have no parameter to take an owner by. |
| `library/std/src/env.hype:88`, `LIST` cast to `Mutex[Option[*mut u8]]`; `platform/system.hype:205`, words cast to `Atomic` | the changed list of variables | Replaced: the cast rests on a layout that nobody promises. The words stay words, and `lock` and the atomic operations are called on them (core-std-11). |
| `library/std/src/runtime.hype:19`, `:89` | the pools, the free places | Kept: the global allocator. |
| `library/std/src/pools.hype`, `pool.hype:59-61`, `:77-79` | pages between threads, under a lock for each of 64 slots | Kept. A block may be given back by another thread than it was given to. |

**`library/std`: threads**

| Place | Shares | Verdict |
|---|---|---|
| `library/std/src/threads.hype:36`, `:58`, `:138` | the number of the next piece | Kept: work is handed out by a counter, and all are joined before the frame ends. |
| `library/std/src/threads.hype:72`, `:87`, `:107`, `:141` | the frame of the caller | Kept: scoped threads. The two raw constructors become `unsafe` (core-std-11). |
| `library/std/src/tasks.hype:184`, `Given.at` | the place of a result | Replaced: one type with `Half`, whose `put` panics where the place is taken (core-std-6, core-std-20). |

**`library/std`: tasks**

Every raw pointer here has one reason: a task waits without an allocation, so the node of the list lies in its frame, and the list belongs to the scheduler.
Nodes with one owner would need a block of the heap for each wait. The frame cannot end before its node has left the list.

| Place | Shares | Verdict |
|---|---|---|
| `library/std/src/tasks/scheduler.hype:32`, `:52` | workers, the clock of a `World` | Kept, both live as long as the scheduler. |
| `library/std/src/tasks/scheduler.hype:36`, `waits`, and `:50`, `task_count` | every scope, group and task link; a plain count beside the lock | Replaced: `Mutex[Waits]` that holds the count (core-std-6). `call_due` takes it only for a deadline. A lock for each task waits for a measurement. |
| `library/std/src/tasks/scheduler.hype:34`, `:76`, `:78`, `:101`, `:105`; `worker.hype:36-45` | who waits: a lock, two lists and five booleans of each worker | Replaced: one file `tasks/idle.hype` with a named state for each worker, read only under the lock (core-std-6 for the lock, core-std-20 for the states). |
| `library/std/src/tasks/scheduler.hype:44`, `outside` | how many wait outside, on one line of the cache | Replaced: a count for each worker, and one under the pool's lock (core-std-22). |
| `library/std/src/tasks/scheduler.hype:41`, `:48` | the sources, the time until which waiting is put off | Kept: written by any worker, read by the one that waits. |
| `library/std/src/tasks/worker.hype:18`, `:30`, `:32`, `:34` | queue and timers, which others steal from | Kept. The count of the queue goes beside its lock (core-std-22). |
| `library/std/src/tasks/worker.hype:29`, `events` | nothing: a room for the poller for each worker, of which one is used | Replaced by one room in `Poller` (core-std-20). |
| `library/std/src/tasks/task.hype:53-75`, `group.hype:9-21`, `scope.hype:13-18` | nodes in frames | Kept, as above. |
| `library/std/src/tasks/queue.hype:10`, `timers.hype:20-56`, `waiters.hype:8-21` | nodes in frames | Kept, as above. |
| `library/std/src/tasks/source.hype:16-49`, `operation.hype:20`, `place.hype:16` | the record of a socket, the place of a result | Kept: the system holds the address between the call and its answer. |
| `library/std/src/tasks/pool.hype:21-29`, `:43`, `:75-96` | a request between a task and a thread | Kept: a thread in a system call cannot be ended, so the last of the two frees the block. The types keep the `Send` and `Sync` that they erase today (core-std-11). |
| `library/std/src/tasks/poller.hype:16`, `is_used` | whether the poller has work | Kept: set by whoever gives the poller its first socket, read by busy workers without a lock. |
| `library/std/src/tasks/requests.hype:18-21`, `made`, `told`, `state` | the number of signals, the number told | Kept, both counts, as `told` lets the common case return without the lock. One body reads `made`, stores `told` and ends the line, all under the lock. `wait` calls it before it joins the line (core-std-6). |
| `library/std/src/tasks/world.hype:32-39` | the clock and the net of a test | Kept: the effects of one `World` are given to many tasks. |
| `library/std/src/erased.hype:9` | a closure with its type erased | Kept. |

**`library/std`: the rest**

| Place | Shares | Verdict |
|---|---|---|
| `library/std/src/channel.hype:16`, `monitor.hype:14` | a queue, a value | Kept, the two ways for tasks to wait for each other. |
| `library/std/src/leases.hype:13-37` | a value and its count of holders | Kept: who gives a connection back last is known only as it runs. `find` and `take` take a `&mut fn` (core-std-26, net-libs-12). |
| `library/std/src/net/network.hype:56`, `net/world_net.hype` | the net of a `World` | Kept, tests. |
| `library/std/src/net.hype:175-178` | what several tries to connect found | Kept, local: ended by the race's join. |
| `library/std/src/net/names/system.hype:42-75` | a block that a system thread writes | Kept: the lookup cannot be ended, so the last frees it. |
| `library/std/src/random.hype:83`, `random/cases.hype:20` | how many numbers were asked | Kept: an effect takes `&Self`. |
| `library/std/src/net/pretended.hype:20` | counters of a test | Goes with the file (core-std-10). |
| `library/std/src/platform/linux_child.hype`, `Task` | the parent's stack with a child made by `CLONE_VFORK` | Kept: the parent stands still until the child has ended or become another program. |
| `library/std/src/platform/text_list.hype:13`, `:18`; `windows_command.hype:20`; `windows_start.hype:17` | nothing | One owner each. |
| `library/std/src/platform/windows.hype:132`, `Wide` | nothing | Replaced: one type with `WideText` (core-std-18). |
| `library/std/src/platform/utf16.hype:72`, `Utf8Writer.next`, used by `platform/windows.hype:672-700` | the caller's buffer, with no bound | **Wrong**: a lone half of a character writes 2 bytes past the buffer. Replaced by a function that writes through a slice (core-std-1). |
| `library/std/src/platform/windows.hype:89-108`, `MAKING` | which thread makes the start words | Kept: runs before `main`. |

**`library/http`, `library/tls`, `library/crypto`**

| Place | Shares | Verdict |
|---|---|---|
| `library/http/src/pool.hype:35`, `:36`, `:46`, `:69-76`, `:93-99` | which connections are kept, how many places are free, who waits, what is tried | Replaced by one `Monitor[PoolState]`. A freed place is told today by a word in a channel, and a waiter for another server may take it and leave (net-libs-12, core-std-26). |
| `library/http/src/pool.hype:79-86`, `Held` | one lease and the way back to the pool | Kept, with the new way back. |
| `library/http/src/h1/connection.hype:42-51`, six atomics | how far the message is read and written | Replaced by one `Mutex[Standing]` with an enum for each side (net-libs-16). |
| `library/http/src/h1/connection.hype:37`, `:39`; `h2/mux.hype:40`, `:42`; `library/tls/src/stream.hype:40`, `:42` | the half of a connection | Kept: a channel of one, whose value is the turn. A lock cannot be held over a wait. `Mux.part` puts its input back (net-libs-16). |
| `library/http/src/h2/mux.hype:38`, `:44` | the state of all streams, when the peer was last heard | Kept: the reader, the writer and every request change it. |
| `library/http/src/stop.hype:8`, `client.hype:279` | that all is to stop | Kept. |
| `library/tls/src/stream.hype:36`, `client/handy.hype:37`, `ticketer.hype:33` | keys and sequence numbers; sessions; tickets | Kept: both halves of a connection, or many connections, use them. |
| `library/tls/src/verification/apple.hype:196`; `library/tls/src/verification/windows.hype:219`, `:270`, `:292`, `:328` | nothing | One owner of a handle of the system, given back once. |
| `library/tls/src/verification/windows.hype:84`, `:99`, `:110`, `:114`, `:128` | buffers lent for a call | Kept: the system's own structs. |

`library/crypto` shares nothing.

**`compiler/hype`**

| Place | Shares | Verdict |
|---|---|---|
| `compiler/hype/codegen/src/compiler.hype:105`, `compiler/hype/ir/src/program.hype:320` | the number of the next function | Kept, local. The order of the result does not depend on it. |
| `compiler/hype/driver/src/test_run.hype:80-84` | the report, failures, the first error, the next test | Kept, local, taken back by `into_value`. |
| `compiler/hype/driver/src/failed_case.hype:104-109` | the first case that fails | Kept, local. |
| `compiler/hype/driver/src/case_search.hype:309`, `whole_file.hype:124`, fakes in `streams.hype` and `bench_run.hype` | what a test's fake was asked | Kept, tests. The random one goes to a shared home (core-std-14). |

**`compiler/c`**

| Place | Shares | Verdict |
|---|---|---|
| `compiler/c/src/base/arena.h:9`, `driver/main.c:172-174` | the arena, and the way out of it | Kept: one owner, `main`; the way out ends the program. |
| `compiler/c/src/driver/unix.c:155`, `environ`; `:158`, `SIGPIPE`; `errno` | the process | Kept, forced. |
| all `static` tables | nothing | `const`. |
| `compiler/c/src/sema/closure.c:589`, `Checker inner = *c` | a count that the copy takes with it | **Wrong**: the limit of `comptime for` starts again after each closure. `turn_count` moves to the root function (c-9). |
| `compiler/c/src/sema/check.c:944`, `inference.c:479`, `layout_order.c:227`, `comptime.c:377` | the same struct, copied to change what holds at a place | Sound today. With `turn_count` gone nothing in the copy has to come back but `history`. |
| `compiler/c/src/sema/traits.c:195-206`, `:235` | `Trait.supers` and the bounds of its parameter are one list under two names, which grows while it is read | **Wrong**: does not end. One pass over all traits, before any header is read (c-7). |
| `compiler/c/src/sema/dynamic.c:26-53` | a copy of that list as it was at the first use | **Wrong**: the same pass repairs it (c-7). |
| `compiler/c/src/sema/options.c:36`, `.syntax = *s` | the errors of one manifest in two lists | Replaced by a pointer (c-15). |
| `compiler/c/src/sema/arms.c:149`, `Binding.slot`, read in `lower.c:421-436` | a slot that means something in one function only | **Wrong**: a value is destroyed twice. Every reader goes through one `binding_place` (c-1). |
| `compiler/c/src/sema/hir.h:199`, `Constant.condition` | a cache that is filled in one mode and read in another | **Wrong**: the mode becomes a parameter, and only one mode is kept (c-3). |
| `compiler/c/src/sema/instance.c:529`, `*f = *master` | nothing after the fields are cleared | Kept: a copy that is a new function. |
| `Instruction.at`, `Trait.checked`, `Scope.checked`, all pointers up | nodes of one arena, read only after they are made | Kept: one lifetime. |

**`tests`, `examples`**

| Place | Verdict |
|---|---|
| `tests/run/channels.hype`, `clock.hype`, `handles.hype`, `input.hype`, `maps.hype`, `ordered_containers.hype` and the others of `tests/run`, `tests/check/err_async_tasks.hype`, `tests/interpret/relocked.hype:11` | Kept: they test the primitives. |
| `tests/http/client/src/main.hype:47`, `:82`, `:86`; `tests/packages/children/src/main.hype:307`; `tests/tls/timing/main.hype:27`; `tests/http/peer/main.go:54` | Kept, local to one run. |
| `examples` | None. |

`unsafe impl` with no reason written beside it: `library/std/src/tasks/scheduler.hype:58`, `tasks/pool.hype:45`, `tasks.hype:186`, `threads.hype:74`, `:89`. Each gets the claim it makes (core-std-11).

### 2.3 Dependencies

#### Packages: no cycle, and none is added

```
core ◄─ std ◄─ crypto ◄─ tls ◄─ http              http also uses std, tls also uses std
        std ◄─ collections ◄─ target, source
               source ◄─ syntax ◄─ manifest, fmt
               target ◄─ link
               collections, source, target, syntax, manifest ◄─ sema
               sema ◄─ ir ◄─ codegen ─► link      codegen also uses sema, source, target, syntax
               sema, fmt ◄─ ide ◄─ lsp
               all twelve ◄─ driver
```

The arrow points at what is used. The target adds one edge, `ir` to `source`, for the `Diagnostic` that `ir` reaches through `sema` today (front-10), and one package that only tests use, `tests/support` (harness-20).

#### Modules: the rings of today

A ring is a set of files each of which reaches every other by `use`. Files that only tests use are not counted. Every cut was tried on the graph with the edge taken away.

| Package | Ring | What closes it | Cut | Left after it |
|---|---|---|---|---|
| `sema` | 149 files, 60,455 lines | `program` uses `resolve`, `check`, `mir`, `machine` | the layers below (sema-tables-10, sema-tables-11) | with every edge up cut, one ring in each folder: `program` 71 files, `check` 26, `resolve` 16, `borrowck` 4 and 3, `machine` 2 |
| `link` | 25, 7,910 | `compiler/hype/link/src/object.hype:10`, `:15`, `:16` name `elf`, `macho`, `pe` | a free `link` in `link/src/executable.hype`; one caller, `compiler/hype/driver/src/executable.hype:53` (backend-6) | six small rings |
| `link` | the six | constants of `dwarf`, `pdb`, `elf`, `macho` in the file that uses the parts; ids in `object.hype` that `relocation.hype:5` and `variable.hype:7` need | constants to a leaf in each folder; `Function`, `Datum`, `DatumKind`, `Import` and their ids to `src/parts.hype`; `List` and `Written` of `dwarf` to a leaf (backend-6, backend-7) | none |
| `std` | 39, 7,484 | `library/std/src/tasks.hype:14` names `net.Net`, for `serve` alone | `serve` moves to `Net` (core-std-19); `Family` to `net/family.hype`, for `net/address.hype:10` and `net/raw_address.hype:9` | `tasks` 20, `net.calls` 4, `net.names` 2 |
| `std` | 16, 5,503 | `fs`, `process`, `env`, `clock` call `platform.system`, which gives back their types | the effect and its types stay, the default moves to `fs/system.hype`, `process/system.hype`, `env/system.hype`, as `random/system.hype` is today (core-std-18); `Duration` to `clock/duration.hype` | with what `platform`'s files take from `platform/system.hype` in leaves: `time` and `date`, which stay |
| `std` | 3, 1,637 | `net/network.hype:23`, `net/world_net.hype:21`, `tasks/world.hype:13` | none: a move of `World` cuts nothing | kept: the world of tests |
| `std` | 2, 448 | `library/std/src/runtime.hype:15` uses `ThreadStart` of `threads.hype` | `ThreadStart`, `ThreadWork`, `Placed` to a file of their own (core-std-18) | none |
| `std` | 20, 3,428, inside `tasks` | scheduler, worker, task, group, scope, source, timers, pool, poller | kept: one machine whose parts wake each other | the same |
| `core` | 35, 6,312; and 2, 484 | operator traits, `Show` and the containers name each other | kept: the language's own types | the same |
| `ir` | 7, 2,873, `build` | the recursion over a body | kept | the same |
| `ir` | 4, 1,229 | `compiler/hype/ir/src/lanes.hype:7` uses `inst.Class` | `Class.of_lanes` in `inst.hype` (backend-26) | function, inst, variable: 3 files that name each other's ids, kept |
| `ir` | 2, 623 | `compiler/hype/ir/src/leaves.hype:3` uses `c_rules` | `Leaf` beside `Access` in `inst.hype` (backend-26) | none |
| `codegen` | 6, 2,365; 5, 2,206 | assembler, runtime and vector of each architecture | kept: one assembler in several files | the same |
| `codegen` | 4, 934 | `arguments.hype:7`, `registers.hype:1` | `multiple_from` to a leaf; `AnyReg` and `RegSet` out of `registers.hype` (backend-8) | none |
| `codegen` | 2, 912 | `x86_64/encoding.hype:6` | `Address` and `Index` to `x86_64/address.hype` (backend-8) | none |
| `ide` | 2, 394; 2, 535 | `standing.hype:9`; `trial.hype:8` | `Edit` to `edit.hype`; `Rename` and its two helpers to a file that both read (front-24) | none |
| `lsp` | 4, 1,043 | `offers.hype:18`, `question.hype:31`, `workspaces.hype:15`, `picked.hype:16` | `name_of` to `documents.hype`, `Checked` and `Reach` to `checked.hype`, `write_actions` to `offers.hype`, `span_of` to `position.hype` (front-17) | none |
| `manifest` | 3, 657 | `dependency.hype:9` uses `package.Standing` | `standing.hype` (driver-13) | none |
| `source` | 2, 218; 2, 605 | `span.hype:8`; `width` with its table | `Location` to `location.hype` (front-25); the second kept | the table |
| `syntax` | 4, 3,242; 2, 803 | `ast.hype:13`; `tokens.hype:11` | kept: a constructor on its type with some 55 callers | the same |
| `fmt` | 7, 2,039 | the recursion of the printer | kept | the same |
| `crypto`, `tls` | 5 pairs; 8, 7, 3, 3 and 2 files | as in the code they are taken from | kept: a translation stays beside its source | the same |

`collections`, `target`, `driver`, `http` and the examples have no ring.

#### The layers of `sema`

A layer uses those to its left. sema-tables-10 writes the order down and cuts the edges, sema-tables-11 moves the files.

```
value ◄─ program ◄─ types ◄─ hir ◄─ mir ◄─ borrowck, machine ◄─ resolve ◄─ check ◄─ drive ◄─ code
         tables    queries                                                        what is read next,
                                                                                  entry, instances
```

- `program/` keeps the tables, `types/` takes the queries (substitution, solver, layouts, ownership), `drive/` takes what runs a stage: `progress`, `entry`, `instances`, `specialize`, `impl_constant`, `cases`, `frame`. Only free functions move, as a type's methods stand in its module.
- Edges up that vanish by the move of a name: `compiler/hype/sema/src/value.hype:16` (`Symbol`), `compiler/hype/sema/src/program/error/comptime_error.hype:5` (`STACK_BYTES_MAX`), `compiler/hype/sema/src/program/layouts.hype:8` (`Mir`, `Place`, `Slot`).
  `compiler/hype/sema/src/resolve/types.hype:3` is dead.
- Edges up that are real, as a value is computed when it is asked for, and stay as a written list:

| From | To | Why |
|---|---|---|
| `compiler/hype/sema/src/program/named_values.hype:72` | `comptime_value` | a type names a value |
| `compiler/hype/sema/src/resolve/reflection.hype:271` | `comptime_value` | a header reads a value |
| `compiler/hype/sema/src/program/shape.hype:97` | `resolve.derived` | a shape is made as it is met |
| `compiler/hype/sema/src/program/named_type.hype:47` | `resolve.types` | a named type is checked where it is written |
| `compiler/hype/sema/src/check/comptime_value.hype:86` | `drive.instances` | a value runs functions, which are checked first |

- `drive` calls `check`, and nothing calls `drive` but the one place in the list. For that the files that move leave their data and their questions behind:
  the types that `Program` holds or an error tells (`Tests`, `Entry`, `StartError`, `Frame`, `Progress`, `InstanceErrors`) stay in `program/`,
  and what only asks (`specialized`, `reflects`, `sees_as_impl`, `virtual_callee`, `instance`, `is_lent`, `wait_of`, `room`, `constant_ty`, `signature_of_constant`) goes to `types/`.
- `settle_values` of `program/named_values.hype` takes a `Resolver`, so it goes to `resolve/`. The reading of declarations in `program.hype`, which names ten files of `resolve`, goes to `drive/`.
- The ring of `sema` does not go away: five named edges hold it, where 45 pairs of files hold it today.
- The order and this list go into `compiler/hype/sema/AGENTS.md`, and a new test of the imports in `tests/harness/tests/hype/layers.rs` holds them.

#### C

- No header includes itself. The folders do: `base` with `source` (`compiler/c/src/base/sha256.h:2`, `compiler/c/src/source/text.h:2`), and `sema` with `driver` (`compiler/c/src/sema/hir.h:2`, `sema/mir.h:2`, `sema/interpret.c:3`; back by `driver/prepare.h:2`, `driver/system.h:3`).
- Cut: `sha256` takes bytes and a length; the model of the program (`Program`, `Package`, `Module`, `Workspace`) moves to `sema/program.h`; `interpret` gets a table of system calls from `driver` (c-19).
- Target: `base ◄─ source ◄─ syntax ◄─ manifest ◄─ sema ◄─ codegen ◄─ driver`, with `target` beside `base`.
- 25 pairs of `.c` and `.h` in `sema` use each other. They stay: C has no demand to split a checker that is one recursion.

### 2.4 Logic that is written more than once, and its one home

Between packages:

| What | Where today | Home |
|---|---|---|
| Numbers handed to a case, and the words of a test's process | `compiler/hype/driver/src/failed_case.hype`, `case_search.hype`, `bench_report.hype` against `library/std/src/random/cases.hype`, `test.hype`, `bench.hype` | Both stay: `std` exports nothing for the test runner. A test of the driver starts a real child and holds both ends (driver-23) |
| A `Random` that gives set words | `library/std/src/random/made.hype`, `tasks/world.hype`, `net/world_net.hype`, `library/http/src/client_test.hype`, `compiler/hype/driver/src/case_search.hype` | `std.random.handed` (core-std-14) |
| The day of the week | `library/http/src/date.hype:40-41` | `Date.weekday` in `std` (core-std-14) |
| A `Duration` from seconds or milliseconds | constants and helpers in `std.net`, `http`, `tests/run` | constructors of `Duration` (core-std-14) |
| Which token names a declaration | `compiler/hype/sema/src/program/def.hype:85-105`, `compiler/hype/ide/src/names.hype:88-106` | `Ast.declared_name` in `syntax`, with the longer list (front-24) |
| Reading a marker and its arguments, nine times | `syntax/src/ast.hype`, five files of `sema/src/program`, two of `sema/src/resolve` | `Marker` in `syntax`, a closed enum of the known ones in `sema` (sema-tables-9) |
| "Its layout, or a panic" | four files of `ir`, `compiler/hype/sema/src/program/layouts.hype:33` | `known_layout`, exported by `sema` (backend-26) |
| A second enum of systems | `compiler/hype/codegen/src/system.hype`, `compile.hype:31` | `target.platform.Os` (backend-8) |
| Clear, then resize, 85 times | `codegen` 40, `ir` 38, five others | `Vec.refill` in `core` (core-std-17) |
| `match` that maps an `Option`, 95 places | all | `Option.map` in `core` (core-std-17) |
| `all_below` | `collections`, 11 calls | `(0..n).all` of `core`; the function goes (driver-24) |
| `file_of` and the like for tests | `source`, `sema`, `ide` twice | `source`, for tests (front-25) |
| `read_text` of a path, three times | `compiler/hype/driver/src/package_files.hype:185`, `driver/src/whole_file.hype:75`, `library/std/src/fs.hype:420` | in `driver` the first; in `std` its own |
| Bytes from hex, reading a file, in test programs | `tests/crypto`, `tests/tls`, `library/crypto/src/test_data.hype` | `tests/support` (harness-20) |

Inside a package, where the area carries it:

| What | Home | Area |
|---|---|---|
| The operands of an `Rvalue`, walked four times | `Mir.each_operand`, `each_place` (sema-bodies-16) | `sema-bodies` |
| Twelve side tables in `Hir` and `BodyTables` | one `HirTables`, moved whole (sema-bodies-17, sema-bodies-13) | `sema-bodies` |
| Text of the runtime of both architectures | `codegen/src/runtime.hype` (backend-28) | `backend` |
| CRC-32, twice | `link/src/crc32.hype` (backend-35) | `backend` |
| Members of a workspace, found by three | `PackageGraph` (driver-18) | `driver` |
| `rules` and lists by label in `manifest` | one reader each (driver-14) | `driver` |
| `kqueue`, `fcntl` and UTF-16 constants | `platform/kqueue.hype`, `platform/linux.hype`, `platform/utf16.hype` (core-std-18) | `core-std` |
| The way a task joins a line and waits, four times | `Waiters.wait` (core-std-20) | `core-std` |
| `COUNTED_MORE` (`headers.hype:44`, `h2/table.hype:12`); `misbehaved` | one each | `net-libs` |

Kept twice on purpose:

- **SHA-256 of `collections` and of `crypto`.** The compiler would depend on `crypto` for one hash of a cache. Both give the digest without an allocation, and the reason is written down (driver-21).
- **C and Hype.** Two compilers from two texts are the check on each other. Neither is the reference, `docs/DESIGN.md` is.
- **The helpers inside `crypto` and `tls`** that their sources repeat: a translation is compared with its source.
- **`escape` in `compiler/hype/sema/src/value.hype:149` and in `library/core/src/fmt.hype:171`**: one writes what a person reads in a message, the other a literal of the language, with `$`.
- **`next_multiple` of `link` and `multiple_from` of `codegen`**: the second stops at the largest number, the first may not reach it (backend-35).
- **`Place` and `Address` in `codegen` and in `link`**: one word, two meanings.

### 2.5 Decisions

- **One lock for one fact.** What is read together lies in one struct under one lock or one `Monitor`. Refused: several atomics with an order between them, which each reader has to prove again. Own reasoning, from the lost word in the pool of `http` and the late listener for a stop.
- **Lists in frames stay.** Refused: nodes in blocks of the heap with an id, which cost an allocation for each wait; Tokio's [`linked_list`](https://github.com/tokio-rs/tokio/blob/master/tokio/src/util/linked_list.rs) keeps its waiters in the futures for the same reason.
- **One lock for all scopes stays until it is measured.** Refused for now: a lock for each task, as nobody has shown that a stop that walks up and down a tree cannot deadlock.
- **`sema` stays one package.** Refused: a package for each layer. It would export 94 of the 114 fields of `Program`, and the five real edges up would still need a way round.
- **Real edges up are listed, not hidden behind a trait.** Refused: `Program` holding functions that a later layer sets, which hides who calls whom. Own reasoning.
- **A ring that is a recursion is kept** (parser, printer, builder, scheduler). A ring that is a type in the wrong file is cut.
- **No package for shared helpers.** Each duplicate has a home in the lowest package that owns the thing it is about. Refused: a package `util`, which every other would depend on.
- **A panic states what this code did, never what was received.** What a peer, a file or a system gives is an error with a name. Refused: an `assert` that rests on a check in another module, as that is what failed.
- **Act first, or act on an open handle, and ask only after a refusal.** Refused: a look at a path and then an act on the same text, as the thing at the path can change between the two.
- **"Not known" is an answer of its own.** A depth that is passed, a header that is not read yet and a size that does not exist are told or asked again. Refused: "no", "none" or a largest number in their place.
- **Every walk over what a person or a peer wrote has a bound, and reaching it is an error with a place.** Refused: a bound on one measure alone, as depth without breadth.
- **A change of the shared language is one batch over both compilers**, with a shared case. Where two batches of two areas touch one rule, the table of twins in `review-c.md` says which goes first. Refused: one compiler ahead of the other, as the shared suites would be red between.
- **`std` exports nothing for the test runner.** Refused: public names that serve one program, for good.
- **A move is a batch without a change of behaviour, and goes before the changes to the same files.** Where a repair of a wrong program is in the way of a move, the repair goes first.
- **An unread `use` is a warning, in both compilers.** rustc has [`unused_imports`](https://doc.rust-lang.org/rustc/lints/listing/warn-by-default.html#unused-imports), and Go [refuses the program](https://go.dev/doc/faq#unused_variables_and_imports). Refused: silence, as today, by which the leftovers of an edit stay; an error, as of Go, which stops a program that is being written. sema-tables-28 builds it once the packages have none.

## 3. Questions for the owner

1. **Is an unread `use` a warning?** 219 stand in the repository today, and some close edges of the rings above that nobody needs.
   - A warning in both compilers, and the 219 removed. Each program that has one is told.
   - Remove them by hand once; they come back.
   - **Pick: the warning.** Go and Rust tell it too: [Go](https://go.dev/doc/faq#unused_variables_and_imports) as an error, Rust as a [lint that warns](https://doc.rust-lang.org/rustc/lints/listing/warn-by-default.html#unused-imports).

The decisions of the other areas are in their files.

## 4. Order of the batches

Six waves. In a wave the rows go from the most urgent to the least, and each batch stands after what it needs. Two batches with no need between them and no common file can go at once.
"Waits for" names the batches that go first and the question of the owner, by the file that asks it. "(part)" means that one item waits and the rest of the batch does not.
After each batch both compilers pass the shared suites, and `compiler/c` still builds `compiler/hype`.

### Wave 1. What makes a program wrong or its memory unsafe, loses data, or lets a peer stop a program

The batches of `soundness` and those of `c` that touch `sema/` go one after another; those of `net-libs`, `core-std` and `driver` beside them.

| Batch | Title | Why here | Waits for |
|---|---|---|---|
| soundness-1 | An array given as a `dyn` is no data | A program jumps to a wrong address; every text of one constant array does it | - |
| soundness-3 | An index is checked against what stands there | Reads and writes past the end of a slice, in both compilers | - |
| soundness-8 | A table is made with every signature read | A call through a `dyn` runs another function | - |
| sema-bodies-2 | The lowering panics on right programs | Right programs end the compiler; soundness-4 rests on it | - |
| soundness-4 | What is matched stays where it is | A guard changes what is matched, and freed or wrong memory is read | sema-bodies-2 |
| soundness-5 | Two paths are compared step by step | An assignment through another path is not seen | soundness-4 |
| soundness-7 | Data known at compile time is not changed | A program writes to memory that is only read | - |
| soundness-12 | What a body was given and what it moved | A moved text is read again | - |
| soundness-2 | A result gives no way to store in what a parameter holds | A caller stores a reference that ends too early | - |
| soundness-9 | One contract for the caller and the body | The two sides of a signature become one list, before soundness-10 changes both | soundness-2 |
| soundness-10 | An impl tells what its trait tells | An impl hides a value that its trait does not tell of | soundness-9 |
| soundness-6 | A destructor says what its type says | A destructor stores a reference that ends too early | - |
| soundness-11 | Which trait has a `dyn` | Two kinds of `dyn` end either compiler, or pass the check and fail to build | soundness-8 |
| soundness-13 | Reflection and bounds by what is meant | A generic body gives the wrong text, and an effect the wrong call | - |
| soundness-14 | A closure holds the effect it needs, passed or not | A function with an effect leaves with no `uses` to show it | - |
| backend-1 | Lead one way past a test, and not both | A right program takes the wrong branch | - |
| backend-2 | Double the bits of an `f32` in 32 bits | A number that does not fit an `f16` passes | - |
| backend-3 | Compare a hidden tag in the bytes it has | A comparison of a hidden tag is wrong | - |
| backend-4 | Save every register that a function called by C writes | A C caller's registers are changed | - |
| sema-bodies-4 | The machine panics on what `unsafe` code did, and keeps an address as 0 | An address becomes 0 in a comptime value, and `unsafe` code ends the compiler | - |
| c-3 | A condition knows the names of the body | C builds with a condition of another meaning; two batches of C rest on it | - |
| c-1 | The table of an upcast, and the slot of a captured name | C calls through the wrong table and destroys a value twice | - |
| c-2 | One state of a layout | C gives one type two layouts | - |
| c-4 | What a closure changes through a pattern | C loses what a closure changes | - |
| c-5 | A frame touches each of its pages | C writes past the guard page of a stack | - |
| core-std-1 | The console read of Windows stays in its room | Two bytes are written past the caller's buffer on Windows | - |
| core-std-2 | `Fs.remove_all` stays inside its tree | A file outside the tree is deleted | - |
| core-std-3 | Files: the right one, on every system | A move and a replace take the wrong file | core-std-2 |
| core-std-4 | The standard streams | A stream that does not wait, or is not there, ends a program | core-std-1 |
| core-std-5 | Children and programs | A batch file starts with arguments that nobody checked | core-std-4 |
| driver-1 | Nothing of a person or of another `git` is run or asked | A script or a hook of somebody else runs | - |
| driver-2 | A child without a variable, and `git` without those of another repository | `git` writes into the repository of the caller | driver-1 |
| driver-3 | The cache holds what it was given | The cache holds what nobody gave it | - |
| driver-4 | A history is of commits | A moved tag leaves a wrong answer for good | driver-1, driver-3 |
| driver-5 | A pin replaces a member too | The build takes another package than the one that is pinned | - |
| front-4 | Refactorings and renames do what the program did | A refactoring changes what a program does, in silence | - |
| front-5 | A rename is written over the files as they are | A rename writes over a file as it was | - |
| sema-bodies-7 | What the refactorings of an editor think of a value | "Put the value where it is read" changes a result | - |
| sema-tables-7 | What ends with a value of a generic struct | A refactoring is offered that ends a value at another place | - |
| net-libs-1 | What HTTP reads never ends the process | One request ends the server | - |
| net-libs-2 | A handshake has a bound for each of its parts | One handshake ends the server | - |
| net-libs-13 | `crypto` ends with an error where the other end chose the input | A text or a source of random bytes ends or hangs a program | - |
| net-libs-14 | Certificates are judged as the source judges them | A certificate is taken or refused against its source | - |
| net-libs-3 | A client of TLS keeps what a server has proved | What nobody signed is kept for the next connection | net-libs-2 |
| net-libs-4 | What TLS writes does not depend on what it reads | A peer that asks for new keys breaks the connection | net-libs-2 |
| net-libs-6 | The headers of a message say nothing of its framing | One message sent on states two lengths | net-libs-1 |
| net-libs-7 | HTTP/1.1 reads by one clock and one bound | A slow or chatty peer is not bounded, and a right upload fails | net-libs-1 |
| net-libs-8 | What HTTP/1.1 writes leaves this end | The end of a message stays in this end | - |
| net-libs-9 | HTTP/2 counts and gives back in one place | A client closes the window of a connection for all its requests | net-libs-1 |
| net-libs-10 | A write of HTTP/2 that fails ends its message | A request waits for ever | net-libs-9 |
| core-std-26 | What the other packages wait for | Five batches of `http` and `tls` need its names; a lack of memory ends a server | - |
| net-libs-5 | A read of TLS that fails does not wait for the writer | A peer that reads nothing holds a reader | core-std-26, net-libs-4 |
| net-libs-11 | What a server of HTTP/2 grants is what it takes | A client that keeps to the limit is refused | core-std-26, net-libs-9 |
| net-libs-12 | A request takes its turn at the pool under one lock | A request waits though there is room, and one that was stopped closes the pool | core-std-26, net-libs-10 |
| core-std-6 | The scheduler: turns, timers and what waits | A program hangs or writes to file 0; a count is written behind a live `&` | - |
| core-std-10 | The network's other bugs, and a world with silence | A name of an address reaches another place, or a processor spins | - |
| core-std-9 | The resolver of Linux by its rules | An answer of a server is misread, or its silence waited for again and again | - |
| core-std-7 | Times, dates and random numbers | A date and a time are wrong at their ends, and `below` may never end | - |
| core-std-8 | Numbers, texts and the arena | A result of `atan2` is wrong, and a text shows as another | soundness-1 |

### Wave 2. Where the compilers and tools hang, end, or refuse what is right

harness-1 to harness-3 come first, as the other batches are held by those tests.

| Batch | Title | Why here | Waits for |
|---|---|---|---|
| harness-1 | A run has an end, and one fault hides no other | Without an end for each run the cases of this wave stop the suites | - |
| harness-2 | Checks of the harness that nothing can fail | Checks that nothing can fail hide what the next batches do | - |
| harness-3 | Network checks that could not fail | The same, for the network | - |
| harness-10 | The two compilers say one thing where the harness looked away | Four filters hide where the two compilers differ | - |
| sema-tables-1 | Every walk of a type ends | Both compilers never end on eleven lines | - |
| front-1 | No text hangs the parser or ends it | A text hangs the parser, the formatter and the editor | - |
| front-3 | No text ends the language server | A text ends the language server | - |
| front-2 | The formatter takes what parses | A right program ends the formatter | - |
| c-7 | Supertraits are settled once | C never ends on a trait bounded by itself; sema-tables-5 and -6 rest on it | c-1 |
| c-8 | Every walk has a bound | C takes exponential time, overflows its stack, or fills the memory | c-7 |
| sema-bodies-1 | `Never` and `extern fn` leave a type variable behind | A right program ends the compiler | - |
| sema-bodies-3 | A `for` over a range nobody typed yet panics | The same | - |
| sema-bodies-8 | A comptime run pays for what it moves | A comptime value of a few lines takes hours | - |
| sema-bodies-12 | No type at the end of a body holds a variable | No variable may pass the end of a body, so the class of the two above is closed | sema-bodies-1, sema-bodies-3 |
| backend-5 | Leave out a dead part with a loop that has two entries | A function that waits in a dead loop ends the compiler | - |
| backend-17 | Pass many words in time that grows with their number | A large struct passed to C takes seconds | - |
| backend-19 | Let a function for aarch64 be as long as elsewhere | A right program is refused for one processor | - |
| backend-20 | Bound what inlining adds to the stack of a recursive function | A recursion ends sooner than its code says | - |
| c-6 | The arena is seen by the address sanitizer | The sanitizer sees the arena, so later faults of C are found | - |
| c-9 | No function is invalid in silence, and equalities settle first | A check says yes and the build no | - |
| c-10 | An operand is inferred, not guessed | C refuses right operators and methods | c-9 |
| c-11 | Which values a `match` covers | C refuses a derived impl; core-std-13 rests on it | - |
| sema-bodies-6 | A side of `\|` beside another is told of | Both take a side of a pattern that nothing reaches | - |
| c-12 | What an arm of `comptime match` tells | C refuses an arm that is right | c-3 |
| sema-tables-2 | The scope of a reader is one value | One value for the scope, under the next three | - |
| sema-tables-3 | A header is read one way | A header is read in two ways, with two answers | sema-tables-2 |
| sema-tables-4 | A condition on the target reads alike however it is written | `hype` refuses what C builds | - |
| sema-tables-5 | "Not read yet" is not "none" | The errors depend on the order in the file | sema-tables-2, c-7 |
| sema-tables-6 | A depth that is passed is told | A type that has a trait is told to lack it | sema-tables-5, c-7 |
| sema-tables-8 | The bootstrap takes a `dyn` with an operation by value | C refuses a right `dyn` | - |
| sema-bodies-5 | One walk says whether two types could be one | Right programs are refused, as three arms are missing | - |
| c-13 | The lexer | C takes a wrong number | - |
| c-14 | The driver | What a program prints lands in its file, and warnings are lost | - |
| c-15 | Places and forms | C refuses a right write, and tells one value twice | c-1, c-3 |
| c-16 | One text for one error | One text for one error, after the checks above are right | c-7, c-8, c-12 |
| front-7 | What is printed cannot drive a terminal | A name of a file drives the terminal, in both compilers | - |
| front-9 | An error of a manifest has its place in the editor | An error of a manifest has no place; driver-12 rests on it | front-7 |
| front-6 | The state of the server after each notice | The editor shows errors of a text that is gone | - |
| front-8 | What `git` says | The words of `git` are given to the wrong thing | - |
| front-12 | The order of errors, and the look ahead | An error is told late or twice, and a file of brackets is slow | front-1 |
| front-15 | Actions that are offered and then refused, or write the wrong thing | An action is offered and then refused | front-4 |
| front-16 | What the editor shows | The editor leaves out the best name | front-3 |
| driver-6 | A test has one name, wherever it is run | One test has two names, so other cases run | - |
| driver-7 | What a try is given ends | A smaller case is given numbers without end | - |
| driver-8 | Files for what two modules share | Two files, for the next one | driver-6 |
| driver-9 | A failure that was found is told | A failure that was found is lost | driver-8 |
| driver-10 | A try has an end of its own | One loop takes the ten seconds of the whole search | driver-7, driver-9 |
| driver-11 | Rules with one implementation, in small | A rule has two answers, and one ends the program | - |
| driver-12 | What is written, and what an editor loses | A device is replaced by a file, and an editor loses every error | front-9 |
| backend-15 | Show no variable in a scratch register | A debugger shows a wrong number | - |
| backend-16 | Tell Windows' debuggers of a variable behind an address in memory | A debugger on Windows shows no value | - |

### Wave 3. What must be settled before `1.0.0`, and costs least now

A version before `1.0.0` promises nothing, so none of this holds back a tag. What only adds a name may follow a release, and stands here where another batch uses it.

| Batch | Title | Why here | Waits for |
|---|---|---|---|
| soundness-15 | What the compiler calls is plain, and what `@exact` is for | A program may not rest on what the compiler calls in secret | - |
| soundness-16 | A zero before a width is written | `${n:05}` gives spaces where every reader expects zeros | - |
| soundness-18 | A `dyn` states its associated types | `dyn Iterator[Item = i32]`, which is an error until then | soundness-8, soundness-11, sema-tables-8 |
| soundness-19 | A bound states an associated type | `I: Iterator[Item = i32]`, which no generic function can ask for today | soundness-18 |
| sema-bodies-10 | One NaN for every host | One source gives one program on every host | - |
| sema-bodies-11 | A returned value is held to what the `Option` holds | A rule of the language that is not written | sema-bodies-5 |
| sema-tables-9 | One reader of markers | What a marker written twice means | - |
| front-11 | One spelling: parentheses and `-> ()` in both parsers | Two spellings of one thing are taken | front-3 |
| front-10 | One model for all errors | Errors of the backend get a place, and tests hold the form | front-9 |
| front-13 | The formatter's lines and comments | The one style must not change after the release | front-2 |
| front-21 | One file, one module | Whether a module may be a link | front-10 |
| core-std-11 | Conditions on a caller are said by the types | What `std` may count on, and what its types say | core-std-6 |
| core-std-12 | `Out` writes bytes | The signature of `Out` | core-std-4 |
| core-std-13 | Errors, open enums and what an implementation is handed | Open enums and errors of waits; no word helps later | c-11, core-std-6, core-std-12 |
| core-std-14 | Names, texts and small impls of `std` | Names of `std` | core-std-7 |
| core-std-16 | What the language gives: `Hash`, `Ord`, and two intrinsics | What the language derives | - |
| core-std-17 | The containers of `core` have one interface | What the containers offer; later batches use it | - |
| core-std-19 | `tasks` no longer rests on `net` | `Tasks.serve` becomes `Net.serve`, a public name | core-std-10 |
| net-libs-18 | What a check of constant time allows is as small as it says | A check that allows too much; the keys below rest on it | - |
| net-libs-19 | Keys are erased by a rule | Whether a key is erased is a promise | core-std-26, net-libs-13, net-libs-18 |
| net-libs-15 | Two types for whom a server and a client believe | One exported type becomes two | net-libs-2, net-libs-14 |
| net-libs-21 | The public names, before the first release | The names of `http`, `tls` and `crypto` | net-libs-6, net-libs-12, net-libs-15 |
| harness-9 | What the documents state wrongly of the language | The design says what is not so | - |
| harness-11 | Rules and limits that no case shows | Rules that no case shows, before others build on them | harness-9 |
| harness-13 | The examples of the design are read by both parsers | The examples of the design are parsed | - |
| harness-8 | The editors do what their documents say | The extensions do what they say | - |
| harness-23 | The tour | The program that a reader tries first is right | - |

### Wave 4. Structure

First what holds behaviour still, then moves, then new shapes. Until sema-tables-14 is done, no other batch adds a field to `Program`. The moves of one package do not mix with another batch of the same package.

| Batch | Title | Why here | Waits for |
|---|---|---|---|
| backend-9 | Hold each step of `ir` to what a function does | A net under the moves of `ir` | backend-1, backend-5 |
| backend-10 | Compare each operation at compile time with a run | The same, for values at compile time | backend-2, backend-3 |
| c-17 | Lanes that compare every byte | A lane that skips a case is seen, before the moves of C | - |
| harness-4 | What CI fetches is fetched once | Fetched once, before the scripts change | - |
| harness-5 | The scripts start and end a program in one way | The scripts report alike; needed by two batches | harness-3, harness-4 |
| harness-16 | The two large files stand by what they ask | Two files of tests are parted, before others add to them | harness-1, harness-2, harness-10 |
| harness-15 | Deep texts, and what an accepted program does | Programs that are accepted by mistake are found | harness-1 |
| harness-12 | What a manifest and a workspace mean has shared cases | Shared cases for manifests, before `manifest` is rewritten | harness-10 |
| driver-13 | `Standing` in a file of its own | A type out of its file, no change | - |
| driver-14 | The manifest's types say what they hold | The manifest's types hold their rules | driver-13 |
| driver-15 | The choice is settled once | The choice is worked out once and not twice | driver-5, driver-14 |
| driver-16 | A manifest is read, wrong or not there | A manifest is read in one way | driver-15 |
| driver-17 | The member that is `core` is found in one pass | One pass in place of one for each member | - |
| driver-18 | A command has one list of its packages | One list, for the loader | driver-16, driver-17 |
| driver-25 | Files are read first and declared after | Reads first and declares after; front-23 needs it | driver-18 |
| driver-21 | A digest is a value | A digest is a value; backend-34 needs it | driver-4 |
| driver-19 | The interners' table keeps the hash | The interners' table, before `sema-tables` writes into the file | - |
| sema-tables-10 | The modules stand in an order | The order of the modules is written and checked | - |
| sema-tables-11 | Three folders for `program/` | Three folders, moves alone | sema-tables-10 |
| sema-tables-12 | One way to tell an error | One way to tell an error | sema-tables-11 |
| sema-tables-13 | The small parts of `Program` | `Program` is parted, the small parts first | sema-tables-12 |
| sema-tables-14 | Sources, types, and what declarations state | The large parts; the loader gives a tree | sema-tables-13 |
| sema-tables-15 | The items of a trait and of an impl | Thirteen loops become two lists | soundness-8, sema-tables-14 |
| sema-tables-16 | A definition has all its rows | A definition is made in one place | sema-tables-5, sema-tables-15 |
| sema-tables-17 | An instance has one state | Six maps become one state | sema-tables-16, driver-19 |
| sema-tables-18 | The solver and the traits in files by what they do | Two large files by what they do, moves alone | sema-tables-14 |
| sema-tables-20 | The state of a type is one row | Five maps become one row | sema-tables-1, sema-tables-14 |
| sema-tables-21 | The shape of an intrinsic and the list of lang items stand once | The intrinsics stand in one table | sema-tables-9 |
| sema-bodies-13 | What is put off has one file | What is put off has one file, a move | sema-bodies-12 |
| sema-bodies-14 | How a closure is given its captures is asked at the end | A closure's captures are asked when all is known | sema-bodies-13 |
| sema-bodies-17 | `check.hype` holds the checker alone | The checker alone in its file | sema-bodies-14 |
| sema-tables-22 | `Hir` without its printer, `Init` and `Arm` as rows | `Hir` without its printer | sema-bodies-17 |
| sema-bodies-15 | `mir/lower.hype` is split around `BodyBuilder` | The lowering in files, after its fixes | soundness-3, soundness-4, soundness-7, soundness-12, sema-bodies-2 |
| sema-bodies-16 | Starts, dumps and the walk over operands | One walk over operands in place of four | sema-bodies-15 |
| sema-bodies-18 | The borrow check is split into files | The borrow check in files, after its fixes | soundness-2, soundness-4, soundness-5, soundness-9, soundness-10, sema-bodies-16 |
| sema-bodies-19 | What is solved cannot be added to | Solved is a type, so nothing is added to it; the quadratic search goes | sema-bodies-18 |
| sema-bodies-9 | The stack of the machine is two buffers | The machine's stack is two buffers | sema-bodies-4, sema-bodies-8 |
| sema-bodies-20 | The machine holds the program it runs | The machine holds what it runs | sema-bodies-9 |
| backend-6 | Part the object from what writes it | The object apart from its writers; cuts the largest ring of `link` | - |
| backend-7 | Part each format's numbers from its writer | Numbers of each format in a leaf | backend-6 |
| backend-18 | Say that debug info is too large, and leave room for its length | Debug info that is too large is told and not cut | backend-7 |
| backend-8 | Part the names of registers from what is made of them | The names of registers in a leaf | - |
| backend-11 | Let the checker of a plan hold all that `Needs` says | The checker of a plan holds what it says, before allocation changes | backend-4, backend-8 |
| backend-12 | Hold the other targets to their own code | The other targets are held too | backend-4, backend-11 |
| backend-13 | Hold a function of the form to its signature | A function is held to its signature | backend-9, backend-12 |
| backend-21 | Hold the bytes that the three writers make | The bytes of the writers are held, before their layout changes | backend-7 |
| backend-22 | Say where each part of a file is before it is written | A file is laid out before it is written | backend-21 |
| backend-23 | Name each library once | A library has one name | backend-22 |
| backend-25 | Move conversions and calls out of `build.hype` | The conversions out of the largest file of `ir` | backend-2, backend-3 |
| backend-26 | Say each thing about the form once | Each rule of the form once | backend-9, backend-25 |
| backend-27 | Give a call its convention, and a register its kind | A call has its convention by its type | backend-11 |
| backend-28 | Write the common part of the runtime once | The runtime's common half once | backend-8 |
| core-std-18 | `fs`, `process` and `env` stand apart from `platform` | The system apart from the effects; cuts a ring of 16 files | driver-2, core-std-2 to core-std-5, core-std-12, core-std-13 |
| core-std-20 | The idle workers as a type that is tested | Who waits is one state, which a test can drive | core-std-6, core-std-11 |
| core-std-21 | `float.hype` is three modules | Floats in three modules | core-std-8 |
| net-libs-16 | The state of a connection is one value | Five atomics become one value | net-libs-7, net-libs-10, net-libs-12 |
| net-libs-17 | Tests of HTTP and of TLS 1.2 on what is there | The helpers of the tests, on the final names | net-libs-4, net-libs-12 |
| front-14 | The formatter's check of itself | The formatter's check compares trees | front-13 |
| front-17 | The files of `lsp`, moved | The files of `lsp`, moves alone | front-6 |
| front-18 | Two kinds of question | Two kinds of question | front-17 |
| front-19 | `server.hype` by its parts | The server by its parts | front-18 |
| front-20 | Conversations with the server | Conversations hold the parts | front-19 |
| front-24 | One machinery for the actions | One machinery for the actions | front-15, front-16 |
| c-19 | Layers, a move without a change | The layers of C, a move | c-7, c-10, c-15 |
| c-20 | `check.c` in nine files, a move without a change | `check.c` in nine files, a move | c-10, c-19 |
| harness-14 | CI runs every check, and each once | Each check of CI once, and what fails is kept | c-17, harness-5 |
| harness-17 | `hype` is asked what the bootstrap is | `hype` is asked what the bootstrap is | harness-16 |
| harness-18 | What an executable states of itself | What an executable says of itself | harness-16 |
| harness-20 | One package for what the test programs share | The helpers of the test programs once | harness-3, harness-16 |
| front-26 | A chain is as long as it likes | A sum of 255 numbers is refused, against the document | front-10, sema-bodies-15, sema-bodies-17, c-19 |

### Wave 5. Speed and memory

Each has its number before and after, measured on the final shape.

| Batch | Title | Why here | Waits for |
|---|---|---|---|
| driver-26 | A table is copied at its own size | Needed by the next one | - |
| backend-14 | Keep a finished function in lists of its own size | 250 MiB less at the peak of a build | driver-26 |
| c-21 | Instances are found by hash | Half of the time of the bootstrap | c-6, c-7 |
| c-22 | A type with nothing to put in stays as it is | The rest of the same walk | c-21 |
| c-23 | Literals, copies and memory | Constants cost 4 % of the bootstrap's check | c-14, c-17 |
| sema-tables-24 | The body of an instance is written once | Instances are 12 % of a check | sema-tables-17, driver-19 |
| sema-tables-25 | The limit of instances is one of memory | The limit is told before the memory ends | sema-tables-24 |
| sema-bodies-21 | The buffers of a body are kept for the next | Buffers live longer than one body | sema-bodies-15, sema-bodies-19 |
| sema-tables-19 | Impls by the head of their type | Impls are found by the head of their type | sema-tables-18 |
| backend-24 | Write all functions in one pass | One pass where there are 19 rounds and joins on one thread | backend-8 |
| backend-32 | Write each file once, at its size | A file is written once | backend-18, backend-22 |
| backend-34 | Sign the pages of a Mach-O file on all threads | The signature on all threads | backend-7, driver-21 |
| backend-33 | Build what the tests of all packages share once | A fifth of that build is work done again for each package | backend-14 |
| backend-29 | Take the checks off a difference that a test before allows | A check that a test before it makes needless | backend-9 |
| backend-30 | Shorter code for numbers on x86-64 | Shorter code on x86-64 | - |
| backend-31 | Hold the sequences of the aarch64 assembler, and end a copy in one chunk | Shorter copies on aarch64 | - |
| front-23 | Files are parsed on several threads | Files are parsed on threads, 130 ms of 2.1 s | sema-tables-14, driver-25 |
| front-22 | Less waiting in the editor | The editor waits for one file and not for all | sema-tables-17, front-19 |
| core-std-22 | The scheduler with less in common | A wake without a second thread | core-std-20 |
| core-std-23 | Texts, maps and integers | Texts are compared by words, three times faster | core-std-8 |
| core-std-24 | Files and streams are read into their list | A file is read into its list, not copied twice | core-std-18 |
| net-libs-20 | Speed | Ciphers, headers and buffers | net-libs-16 |
| driver-22 | The search runs nothing twice | A tenth to a third of the tries are repeated | driver-9 |

### Wave 6. Cleanup, and tests that stand alone

Any time, once what they need is there. The last row is the last of the plan.

| Batch | Title | Why here | Waits for |
|---|---|---|---|
| driver-23 | Both ends of the protocol of a test meet | Holds the two texts of one protocol together | driver-9 |
| sema-tables-23 | One key for no bounds | One key for no bounds | sema-tables-16 |
| sema-tables-26 | Small things in `resolve/` | Small things | sema-tables-2 |
| sema-tables-27 | Small things in `program/` and `check/` | Small things | sema-tables-11 |
| sema-tables-29 | The slots of a table have a test of their own | A test of a table's slots | soundness-8, soundness-11, sema-tables-11 |
| sema-bodies-22 | Tests and one loop of the move analysis | Tests of the move analysis, and one loop | - |
| backend-35 | Small things of the linker | Small things | backend-7 |
| backend-36 | Small things of the assemblers | Small things | backend-30, backend-31 |
| c-18 | Windows, by reading | By reading, on Windows | c-14 |
| c-24 | Small repetition | Small repetition | c-20 |
| core-std-25 | What no test reaches | What no test reaches, and the check against MPFR | core-std-23 |
| harness-6 | The same inputs by a seed, and inputs that were missing | Inputs that were missing, and the same by a seed | net-libs-14, harness-5 |
| harness-7 | The times of secrets are held for what TLS signs with | Secrets that were never marked | net-libs-18 |
| harness-19 | One `hype` by more than one way | The same bytes by more than one way | c-6, harness-14 to harness-16 |
| harness-21 | One grammar | The grammars that nobody uses go | harness-8 |
| harness-22 | Pins that are one fact | One fact, one pin | harness-4 |
| harness-24 | The documents say one thing once | The documents say one thing once | - |
| harness-25 | What the removal left behind | Words about what is gone | harness-10 |
| harness-26 | A line of the library is no part of a case | An edit of the library changes no case | harness-12 |
| harness-28 | Programs in strings of CMake become cases | Programs in strings become cases | - |
| harness-27 | A changed program is told of alike | The last filter goes, once all texts agree | soundness-2 to soundness-16, soundness-18, soundness-19, sema-tables-1, sema-tables-3 to sema-tables-6, sema-tables-8, sema-tables-9, sema-bodies-1 to sema-bodies-4, sema-bodies-6, sema-bodies-10, sema-bodies-11, c-7 to c-16, front-1, front-7, front-10 to front-12, front-21, harness-16 |
| driver-20 | An interner is read one way | A change of names over all of `sema`, when it is quiet | driver-19 |
| driver-24 | What nothing uses | What nothing uses in the driver | driver-1 to driver-23, driver-25, driver-26 |
| front-25 | Cleanup | What nothing uses in the editor | front-14, front-24 |
| backend-37 | Remove imports that nothing reads | What nothing uses in the backend | backend-6 to backend-8, backend-25 |
| net-libs-22 | What nothing uses | What nothing uses in the libraries | net-libs-15, net-libs-16 |
| sema-tables-28 | Imports that nothing reads | The last unread imports, and then the warning that keeps them away | sema-tables-11, backend-37, front-25, driver-24, core-std-18, net-libs-22 |

## 5. Decisions of the owner

None is open. Each answer is among the decisions of section 2 in the file of its area, and what they put off is item 9 of `docs/release-roadmap.md`.

## 6. Dropped

- A rule that a signal is told by one count alone: the second count saves the lock on each event.
- A type `Turn` for the halves of a connection: the wait of `Mux` needs the value handed out, which is the channel again. Only the put-backs are repaired (net-libs-16).
- A cut of the ring in the rows of `syntax`: it reads worse than the ring.
- A move of `World` to `std.world`: it changes a path in each test and cuts no ring.
- Names exported from `std` for the test runner: they would serve one program. driver-23 holds the two ends together.
- A lock for each task in place of one for all scopes: not shown to be free of deadlock, and not measured.
- One function to round up, for `link` and `codegen`: the two do different things at the end of the range.
- One SHA-256 for the compiler and `crypto`: kept apart, with the reason written down.
- `Option.copied`: `.map(|x| *x)` says it.
- Every case built for every target: `tests/harness/AGENTS.md` refuses it for its time. backend-12 names a few that are.
- A flat matrix of bits in the borrow check, a kept shape of a frame in the comptime machine, `Builtin.from_name` by a column of symbols, `Mir.project` without its copy: each is under 1 % of a check.
- Reading floats faster in the parser: 3 % of the check of an empty program.
- Calls of a test's search without the closure: 2.15 against 2.00 ns.
- RSA on smaller numbers: 4 to 8 %, for a second size in each function.
- A shuffle without divisions: 7 %.
- The debug information of a Windows build written in pieces: at most 0.3 of 4.9 s, for three kinds of links to mend.
- `Libc` inside `Os`: nothing builds the wrong pair, and 14 files would change for two panics.
- A table of functions under both emitters of the bootstrap: the two real drifts are c-5 and c-23.
- One reader of the form of a case for the harness and CTest: CTest must run without cargo, and each case goes through both.
- The copies of parts of `core` taken out of the cases of `tests/check`: they make a check ten times faster, and the changed copies of cases rest on that.
