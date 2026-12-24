# What a `with` answers for

A `File` asks the `Fs` that opened it, whichever is in force. A call through it is held only to some `Fs` being in force, so a function that puts a
fake there uses its caller's real file and declares nothing, and so does a destructor. What was tried is [here](research/2026-12-24-handles.md).

## The rules

- **What an implementation gives out, to be given back to it, keeps a reference to it.** A `File`, each socket and a `Child` do. It holds for any
  library: a connection of TLS or of a database, a request, a folder being walked. What is only read, as an `Instant` or an `Address`, keeps none. The
  compiler does not hold a type to it, as a file's number is a number to it. Refused: the implementation in force at each call, as Zig, by which a
  file is closed by one that never opened it.
- **A function's `uses` names each effect that its code asks, whichever implementation answers, and a `with` answers only for what is made under it.**
  So `peek` is an error until it says `uses Fs`:

  ```
  fn peek(heap: Heap, file: &File) -> Result[String, IoError] {
      with Fs = Fake() { file.read_text(heap) }     // error: `file` keeps an `Fs` from outside this `with`
  }
  ```

These hold with no exception:

- **By every way to ask one**: the effect's name, a reference, a method of a type that keeps one, a trait's method of a `T` or a `dyn`, and each of
  them in a closure.
- **For a destructor**, which declares nothing, so it asks no implementation that its value brought.
- **For a closure as for a function.** One that is given a `&File` by whoever calls it says so in its type, `&fn(&File) -> i64 uses dyn Fs`. One given
  what its writer made, as by `Mutex.lock` or `Tasks.each`, does not have to.
- **A closure given as a `fn` with no `uses` is none either**: its writer wrote the call, and declares it. Who calls it chooses nothing.

Refused: the handle as the permission, by which a struct hides a file from a signature and a value deletes one as it ends; an error by the types of
the signature alone, by which `x.file().read()` is missed. Cost: a check in both compilers, and a fake beside a caller's file needs a `uses`.

- **`Env` takes `&self`, so each effect of `std` is made for sharing**, and a thread and a task read a variable. Refused: as it is, by which a server
  reads its variables before its first task. Cost: the list of the arguments, made at the first call, needs an atomic.

## How

- The regions of the borrow checker say whether a value came from outside a `with`, as they do for [an implementation that holds an
  effect](DESIGN.md#side-effects). A closure is judged with its writer, not alone. That and the closure given a file by its caller are what the copy
  did not do.
- It is built in both compilers, as each checks borrows.
- It comes before the first release, as it refuses programs that are taken today.

## Batches

1. The rule in `DESIGN.md`, and the first one in `library/AGENTS.md`.
2. The check, in both, with a case of each way above and of each that is right. `handles.hype` gets its two `uses Fs`.
3. `Env`, and the entries of the issue log and the [release roadmap](release-roadmap.md) go.
