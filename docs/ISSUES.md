# Open issues

## Decide

- **May a closure state its result, `|x: i32| -> Result<i32, OutOfMemory> { … }`?**

  A closure that a `let` binds has no place that tells its result, so a `?` or a `fail` in it is an error. Since every allocation may fail, more of them need one: a local closure of a test that makes a `String` gives the `Result` on and the `?` stands after each call, and one that allocates twice is written as a function that is given what it captured.

  - *Leave it.* Nothing to learn. What needs a `?` inside is a function of its own, or is written where it is passed on, whose `fn` type states the result.
  - *A result after the parameters, with a block for the body.* As in [Rust](https://doc.rust-lang.org/reference/expressions/closure-expr.html), where a stated result asks for a block too. Cost: a form of the grammar in both compilers, `hype fmt` and the editors' grammars.
  - *A `let` that states a `fn` type may hold a closure with captures*, `let f: &fn(i32) -> R = |x| …`. No new syntax. Cost: a value with no name lives past its statement here alone. Today the error of a `?` in a closure names this form, and the error of this form names the closure bound first.

  My pick is the second: it says the one thing that is missing where it is missing, and changes no rule of what a reference may refer to.

- **Does the language server go on where memory fails in its background work?**

  A request that finds no memory is answered with an error, and the server goes on. Where memory fails while it reads or checks a program between two messages, it says `there is no more memory` and ends with status 1. By then a question may be taken out of the queue, or a program lent, so its state can't be used as it is.

  - *Leave it.* An editor starts a server that ended again and opens its documents anew. Cost: what was checked is lost, and an editor gives up after several ends in a short time.
  - *Drop what is derived and read it again.* The open documents stay, each question that waits is answered with the error, and the programs are read again at the next message. Cost: the questions and the lent programs need an owner that a failed step can't lose them from, in `Server`, `Queue`, `Workspaces` and `Disk`.
  - *Undo each step.* Nothing is lost. Cost: every step of a check has to be one that can be taken back.

  My pick is the second. It is a change of the server's own, after the batches of the allocation work.
