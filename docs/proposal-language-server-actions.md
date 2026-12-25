# What the language server offers to write

An editor shows what can be written at the cursor or over a selection. What is missing is offered, and a value is taken out into a `let`. The rest of
the same code in another form is not yet. What others offer is [here](research/2026-12-25-addresses-tests-editor-debug.md#what-a-language-server-offers).

## Decided one by one

- **Refactorings of three kinds**: code taken out, a thing put in the place of its uses, and a change of form.
- **An item moved to another module waits**, as where it may go is not decided. The protocol has no way to ask, so each place is a line in the menu: a
  new file alone, as gopls has it, or the modules that the file uses too.

## Mine, to be refused

### Refactorings

- **Take out**: an expression or statements become a function after the one they are in. Its parameters, by `&`,
  `&mut` or value, its result, its `uses` and whether it is `async` come from what the check knows of the body. A selection, less
  the spaces at its ends, is a whole expression or whole statements, else nothing is offered. What is bound in it and read after it is the result, a
  named tuple where there are several. The function takes the type parameters and bounds it names, and a `from` where its result needs one. A type
  with no name, as a closure's, refuses it, and so does a `return`, `break`, `continue`, `?` or `fail` that leaves the selection. In a type's own
  `impl` it stands in that block. In an `impl` of a trait it stands after it, and is refused where it names `self` or `Self`. Its name is
  `taken_out`, with a number where that is taken.
- **Put in place**: a `let` goes where it is read, and a call becomes the body of its function. Where an argument has an effect, may panic or is read
  twice, it becomes a `let` first, so all happens as often and in the same order. The body becomes a block, so its values end where they did. A
  function with a `return`, `?` or `fail` before its end is refused, as is one with no body, or called through a `dyn` or a `fn`.
- **Change of form**: a `match` of two arms to `if is`, or to `else` of an `Option` and `catch` of a `Result`, and back; an `if` with an `else` turned
  round, by `!( )`; and an `if` that is all another holds, neither with an `else`, joined by `&&`. A `match` changes only where what it tests is a
  place or has no destructor, as `is` ends it before the `else`. An `if` whose `is` binds a name is not turned round.

## Batches

1. Take out a function.
2. Put in place.
3. Change of form.

Each is held by cases of a text, a selection and what it becomes, by one that is refused, and by the check that the program has the errors it had.
Each refactoring is also made in the cases of `tests/run/`, at places picked by a fixed sequence, and each program prints what it did. `ide/AGENTS.md`
and `lsp/AGENTS.md` take the decisions over.
