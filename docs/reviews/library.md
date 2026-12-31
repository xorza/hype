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

## 1.5 The same thing is written twice, and the copies have parted

This is the cause of the most bugs. In each row the copies were alike once.

| Written twice | What has parted | One owner |
|---|---|---|
| the shape of a type in `serial`, by `Encode` and by `Decode` | nothing yet; a type of a program's own that parts cannot read its files back | `Shaped` |
| `Args` and `Commands` | nothing yet | `Args`, by `Self.is_enum` |

## 1.9 The target

Only what crosses from one part to another. The inside of a part is designed as its batch starts. A new function of batches 13 to 15 takes `A: Alloc`, as the notes of the
[library](../../library/AGENTS.md) have it. `Fs.list` and `Fs.read_link` are operations of an effect, which have no type parameters, so they keep `Heap`.

### `http`

```
/// A handshake that failed, or a request that was answered or cut off before its handler ran.
export struct Refused { export peer: Peer, export error: HttpError }

serve(alloc, listener, over, limits, until, refused: &fn(Refused) + Sync, handler) -> Result<(), NetError>
```

### `serial`, `args`

```
export trait Shaped { shape, is_key }                        // derived, by one body; `saved` asks for it beside `Encode` or `Decode`
export trait Args { … }                                      // of a struct and of an enum; `Commands` goes
```

## Decisions

- **The bugs are mended first, and the new interfaces come with batch 9 of `simplify.md`**, whose [order](../proposals/simplify.md#order) holds each batch here. That batch rewrites
  some 1,000 signatures of the library, so a function that is added before it is written twice.
- **`serve` gives what failed before a handler ran to a function of the program**, which is the user's choice, as Node has [`clientError`](https://nodejs.org/api/http.html#event-clienterror).
  - Refused: a record of `Log`, as Go's `ErrorLog`, by which the library picks a level and a program cannot count.
  - Cost: each call of `serve` has one more argument, and the program bounds what it writes of a flood.
- **`Pressed` and `Scrolled` have a field `modifiers`**, which is the user's choice, as `KeyPress` has it and Qt's [events](https://doc.qt.io/qt-6/qinputevent.html) do. It is what was held at that moment.
  - Refused: `Session.modifiers()`, which would answer for the last event told and not for now, as events wait in a queue.
- **A person's logging out of Windows is told as `CloseAsked`, and is refused until the program has closed its windows**, as on macOS. Unsaved work is lost today, and one act of a person
  means one thing on every system.
  - Cost: Windows shows its screen of the programs that hold it up.
- **`tls` keeps two things that look like mistakes**, as rustls does both: a server prefers P-384 to X25519, and a client that remembers a group sends a key for that one alone.

# 2. Plan

The batches up to 12 mend what is wrong and build the insides. They are part of batch 2 of [`simplify.md`](../proposals/simplify.md#order), before the language changes and after
batch 1 of the [C compiler's review](bootstrap-c.md), whose rule on what outlives what holds for the library too. Each stands alone but for what it names. Those from 13 on change
what a program names, and come with batch 9 of `simplify.md`. A test comes with each bug: the input is in the item.

## Changed

- **What a watch knows of a folder is two options, the system's name for its watch and why it cannot be read**, and no enum of three states: a folder that was read once and is shut since has both.
- **`-qh` of `args`, where nobody has a `-q`, is an error and no help**: what follows such a letter may be its value, as in `-chello`, and a program that prints its help tells a script that all went well. `-vvh` gives the help.
- **`Secret<T>` is of `core.mem` and not of `crypto`**, as it wipes the bytes of any type, which takes `unsafe` code, and `tls` and every program have the same need. `wipe` takes bytes alone.
- **What is being composed stays with each system's method of input**, and is not of `Inbox`: each says it in its own words and at its own time, and nothing of it is the same.
- **ECDSA by a fixed number takes the name of a hash too**, as both paddings of RSA, so a signature names its hash in one way.
- **`Recording` of `gpu` holds its commands and not its device**, which stands beside it: a struct has one lifetime for its references, so a `DrawPass` could not lend a recording that has one.
- **`StopError` has neither `Show` nor `Logged`**, where the review asks both of each error: it gives back a child, and no trait shows what must be closed. The error in each of its cases has them.

## Declined

- **Each pass of what overlaps waits for what came before, on Metal too**, though only the first has a barrier: one holds for [every later encoder of the queue](https://developer.apple.com/documentation/metal/mtl4commandencoder/barrier(afterqueuestages:beforestages:visibilityoptions:)). A dispatch and three passes at once now test it, which fail without the barrier.
- **`Str.rsplit_once` is not there.** Each of the five who look for the last mark take what is after it, or all where there is none, and `rfind` says that in fewer words.
- **A walk of a `SideTable` finds the run of each value, as before.** By whole runs a walk of 100,000 took from 94 to 112 us, for 94 and 95, and `clear` as long as it did.
- **`core` shows no list with a separator of the caller's.** Of some 55 loops that write a comma between two items, all but three write each item by a function of their own, a name of the program or a text in marks, and what stands between two is one line of them.

From here on with batch 9 of `simplify.md`.

## Batch 15: the other packages, for programs

- [ ] `serial`: `Shaped`; `write_to` for JSON and `.hon`, as the other two have it; the line and the column of an error; a map's key in the path of one; a test `whatever comes`, as each other package that reads a format has: it turns bytes and lengths, and gives what was read to each writer.
- [ ] `args`: `Args` for a struct and an enum. `Command.args` and its like can be given a list of `String`.
- [ ] `http`: `HttpError.status()` and `Request.refuse(error)`, as each handler maps errors by itself now, and the 413 that the documentation tells is sent by none; `Answer.moved_to`; statuses 406, 410, 412 and 416; `Refused`, and the function of `serve` that is given one (1.9), with a test for a failed handshake, a 400 and a 408.
- [ ] `tls`: `server_name()` and `version()` of a connection; `ServerName.parse` says why; one call that connects by a name under one `time`.
- [ ] `archive`: `Zip.file(nth)` gives a file in pieces and `TarWriter` takes one so, as a tar is read today; `ZipWriter.add` gives an error for what data can bring, a name twice or one too long.
