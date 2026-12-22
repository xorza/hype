# What is decided and not built

The reasons behind rules `DESIGN.md` already states, or gives as to come, for work with no proposal yet.
A proposal takes its section over and deletes it here. The facts and sources are in
[`research/`](research/2026-12-21-compiler-architecture.md).

## Threads

- **A thread lives no longer than the call that starts it**, as Rust's
  [`thread::scope`](https://doc.rust-lang.org/std/thread/fn.scope.html), so its closure borrows as any
  closure does. Refused: a detached thread beside it, a second kind that owns all it captures. Cost: one
  that serves for the program's life is started in `main`.
- **A shared effect is told by its operations' `&Self`.** Refused: a mark on the effect, two ways to say
  one thing; a thread's closure with no effect, where no server gives a thread to a connection.
- **Two traits, `Send` and `Sync`.** Refused: one for both, where an arena a thread does not compile, as an
  arena moves and is not shared.
- **A `Mutex` is entered by a closure**, as Swift's
  [`withLock`](https://developer.apple.com/documentation/synchronization/mutex). Refused: a guard, a lock
  held to its block's end and a type that is `Sync` and not `Send`; channels alone, where a counter is a
  thread and a protocol; `lock` as an effect, which no implementation of an effect could call. Cost: no
  lock spans two statements of its caller.
- **`+ Send` and `+ Sync` end a `fn` or a `dyn`, and neither is assumed**, as Rust's `dyn Trait + Send`.
  Refused: a marker before the type, a second spelling of a trait; every such type both, which refuses a
  closure that pushes to an arena. The flags are the type's own, in `TyKind`.
- **Threads in the compiler itself** have one place: `hype_codegen` a function at a time over the
  `&Program` that `check` leaves. Parsing a file is a function of its text, and moves beside it when a
  measurement asks.

## `async`

- **`async fn` is a kind of function, awaited where it is called**, as
  [Swift's](https://github.com/swiftlang/swift-evolution/blob/main/proposals/0296-async-await.md). Refused:
  one kind over effects that wait, as Go and Zig's `Io`, which needs stacks switched in the runtime; a
  future as a value, as Rust, which needs `Pin` in a language with no lifetime to write; no mark at the
  call, as Kotlin; a postfix `.await()`, a method on what is no value.
- **A task is a state machine with no stack.** Refused: a stack a task, which references point into, so it
  cannot move or grow and each reserves a whole one. Cost: a pass over `Mir` every later feature goes
  through, and a recursive `async fn` that is boxed by hand.
- **A closure's captures and the state of its run are one value**, so nothing is pinned: who awaits it owns
  it or borrows it through `&mut`. Refused: a `boxed` call the compiler knows, an allocation a read; a
  `dyn Trait` with an `async` method, whose size grows with implementations far from the call. An
  effect's awaited operation is sized by the implementations the program puts in force.
- **`main` may be `async`, run by the library's `@lang` loop.** Refused: a plain `main` that calls a
  function to run one, two ways to start.
- **Files are plain.** No file is waited on with [epoll](https://man7.org/linux/man-pages/man2/epoll_ctl.2.html),
  so an `async` `Fs` is a pool of threads nobody named, and makes every program that opens a file `async`.
  Refused: both forms of what waits, a library above them written twice.
- **A task is stopped by an error from its own waits**, as Swift's cancellation asks to be checked. Refused:
  the state dropped at its `await`, as [Tokio](https://tokio.rs/tokio/tutorial/select), under which no
  must-close value is held across one; a deadline passed by hand, as Go's `context`. Cost: a task that
  computes is not stopped before its next wait.
- **A task may go on on another thread.** Refused: one that stays on its loop's, which needs no `Send` and
  gives the network one core. Cost: what tasks share holds a `Mutex`.
- **To settle**: whether an `await` written after an operator, which covers the rest of its expression, is
  an error.

## Packages

- **A package is the name it declares**, as Zig's. Refused: the repository's address, as Go's, where a
  repository moved is a package renamed. Cost: two packages may declare one name, and a build that meets
  both fails.
- **A part of a name is lowercase letters, digits and `_`.** Refused: capitals, two packages in one folder
  where a file system does not tell the cases apart; `-`, by which `my-game` and `my_game` read as one.
- **A manifest names minimums and there is no lock file**, as
  [Go's minimal version selection](https://go.dev/ref/mod#minimal-version-selection). Refused: `latest` in a
  manifest beside a lock file, two files that state the dependencies; the newest at or above the minimum,
  where nobody builds what a manifest claims.
- **A commit is a minimum by history.** Its date is refused, as a commit states it for itself. Cost: it needs
  the repository's history, so it is of a git source alone.
- **Pins count only in the package being built**, as Go's
  [`replace`](https://go.dev/ref/mod#go-mod-file-replace). Refused: an exact version in any manifest, by
  which a library holds its users from a fix.
- **A command that compiles fetches what is missing, through the machine's `git`.** Refused: fetching
  written in Hype, whose TLS is a dependency or cryptography of its own; the network for `add` and
  `update` alone, by which a fresh checkout takes two commands.
- **`version` stands in the manifest and must match the tag.** Refused: the tag alone, unknown to a bare
  folder; a minimum compiler beside it, a guess until the language holds still.
- **As built**: two folders that declare one name are two packages, each loaded once by where it is; a `git`
  source and `pins` are reported as not checked yet, and a `version` is only held to be a string. A crate of its own, `hype_package`,
  is where fetching goes.

## `hype test`

- **Tests run as an executable, started again after a panic**, so one failure hides no other. Refused: the
  interpreter as the runner, which tests no code that ships; a process that ends at the first panic, as
  Go's. Cost: a start of the executable a failing test.

## `hype fmt`

- **No option changes the style**, as [gofmt](https://go.dev/blog/gofmt). Refused: settings, a debate a
  project.
- **The formatter breaks the lines, so the text follows from the tokens alone.** Refused: breaks left to the
  author, as gofmt, where two layouts of one program pass; a trailing comma that keeps a list broken, as
  Black's, a comma that means something.
- **It works over `Ast` and the comments between its tokens**, as `zig fmt`, in a crate of its own,
  `hype_fmt`.

## Debug info

- **The line table and an entry a function come first, in the executable itself**, as
  [Go's](https://go.dev/doc/gdb), with no `dSYM`. Parameters, locals and their types follow in plain DWARF.
  Refused: scripts for each debugger, which follow every change of the library.
- **Every function keeps a frame record already**, so a stack is walked with no table.

## The optimizing backend

- **It brings the SSA form, the register allocator and inlining.** What waits for it: a tag hidden in a value
  the payload cannot take, the indirect call of a closure, the copies the lowering makes for `a = f()` and
  `a.x = f()`, a decision tree for `match`, fields moved within a struct not marked `@layout(c)`.

## More targets

- **Windows on aarch64 follows x86-64**, which brought both Windows and the second set of instructions.
  Refused: Windows on aarch64 first, with the second set of instructions tried
  last; WebAssembly, where a raw pointer and `syscall` mean nothing.
- **A path of 260 characters or more fails on Windows** without a `\\?\` before it: an `IoError` until a program
  meets one.
- **A 32-bit target brings the target to `layout`**, which takes none today.
- **An external function on Linux waits for dynamic linking**, and one of a library other than the system's
  on macOS likewise. A position-independent executable comes with the first.

## The language server

- **It is a command of the one executable**, as [Gleam's](https://gleam.run/documentation/language-server-reference/)
  and [Deno's](https://docs.deno.com/runtime/reference/lsp_integration/) are.
- **`hype lsp` checks trees with a part missing**, which `hype check` does not, and gives editors the
  exact colors a TextMate grammar cannot.
