# Hype language audit (2026-12-23)

[`DESIGN.md`](../DESIGN.md) reviewed against the library, both compilers and other languages, from `1e52b46` to `8392749`.
40 small packages were given to both checkers, and 18 programs run by the interpreter and as executables: the two agreed in
each. Async was reviewed as a design alone. The programs and the full text are in git at `fa69ac6`. What was seen is of that
day; the last column says what became of it, and `DESIGN.md` has the reasons.

## What the programs showed

| Seen | Then |
| --- | --- |
| Reflection lent a `Mutex`'s private value with no lock, and the loan read `42`, then `99` | A field read by its description is private as a named one is |
| A file opened by one `Fs` was closed by another in force at the call | A handle keeps the implementation that made it |
| A destructor called a `&fn()` it held, and passing the value to an empty function printed a line | Kept, with its cost stated |
| `system.now_ns()` read the clock with no `uses Clock` | What asks the system is an `unsafe fn`, and the library's own |
| `type IntoIter = i32` passed until a loop used it, and `Vec` had no `a[i..j]` | A trait bounds its associated type, `@unsized` among them |
| A type with `Iterator` and `IntoIterator` gave `1, 0` to a loop and `0` by `.into_iter()` | An iterator is an `IntoIterator` by itself |
| `Some(LIMIT)` bound a new name and matched `42`, with `LIMIT` a constant of `1` | An error |
| A method added to a type took over a call that a trait's had answered | An error where both fit |
| A view's default source changed with a private field | A method's result is of `self`, and `from inner(self)` says otherwise |
| Three places searched an enum's variants by name for an index | `v.index`, and `len()` of `fields` and `variants` |
| A file handed on after a check that may fail needs a `catch` that closes it | Kept: no `errdefer` until such code recurs |
| `(z: …, a: …)` destroyed `a` before `z` | Stated: by name |
| `Handle[fn() uses dyn Out, dyn Named]` took `Named` for an effect | Stated, with the parentheses that end the list |

## What reading showed

| Advised | Then |
| --- | --- |
| `is` in place of `is_some` and its kin | Taken |
| `return`, `?` and `fail` end the innermost closure | Taken |
| A `fn()` taken by value is called at most once, and owns no must-close value | Taken |
| `Err(e)` allowed as a function's last expression | Refused: `fail` alone |
| No defaults for parameters | [Decided since](../DESIGN.md#structs-and-methods) |
| A grant of `unsafe` bound to a package's repository, and two sources of one name an error | Taken |
| `unsafe trait` for `Alloc`, `Send` and `Sync` | Taken |
| What `Eq` promises, stated apart from a map's key | Taken |

## Before async

The [planned model](../DESIGN.md#threads-and-async) is worth keeping. Structured tasks can borrow from their
parent and finish cleanup before it returns. Four questions affect whether the model can deliver that promise.

- **What happens to the losing result?** Both children can finish with an open handle before cancellation is
  observed. `race` can return only one. Keep the ordinary generic restriction on every result that may be
  discarded, including a late success in `timeout` and an error carrying a handle. Let `join` permit must-close
  results only if it hands back both. [Blood also restricts failure types to discardable values](https://raw.githubusercontent.com/anomalyco/blood/dev/docs/guide/effects.md).
- **Can cleanup itself wait?** If every wait immediately reports `Stopped`, an async close that must finish
  cannot make progress. Require a synchronous way to release ownership, leaving a fallible flush separate.
  State that a deadline requests cancellation and that an uncooperative task can delay return indefinitely.
  [Swift's cancellation model](https://github.com/swiftlang/swift-evolution/blob/main/proposals/0304-structured-concurrency.md#cancellation)
  and [Blood's scoped tasks](https://blood-lang.org/) make useful comparisons.
- **Where does a suspended borrow point?** A task can lend a local buffer to a pending read. Keep that frame at
  a stable address until the loan ends. Workers can pass a reference to it. `Send` alone does not preserve an
  address. This is the [self-reference problem behind Rust's pinning](https://doc.rust-lang.org/std/pin/index.html).
  Hype can solve it internally because a pending call cannot be taken as a value.
- **What is an operation?** A generic `Tasks.join` returning two different types cannot itself be a
  [nongeneric effect operation](../DESIGN.md#side-effects). Follow [Threads](../../library/std/src/threads.hype)
  with a generic library function over a fixed operation. Define `async` as permission to suspend a task.
  Plain stdin and process calls can still block a worker. [Swift distinguishes potential suspension points](https://github.com/swiftlang/swift-evolution/blob/main/proposals/0296-async-await.md#suspension-points)
  from ordinary long-running work.
