# What the language server offers to write

An editor shows what can be written at the cursor or over a selection. What is missing is offered, and a value or statements are taken out into a `let` or
a function. The rest of the same code in another form is not yet. What others offer is [here](research/2026-12-25-addresses-tests-editor-debug.md#what-a-language-server-offers).

## Decided one by one

- **Refactorings of three kinds**: code taken out, a thing put in the place of its uses, and a change of form.
- **An item moved to another module waits**, as where it may go is not decided. The protocol has no way to ask, so each place is a line in the menu: a
  new file alone, as gopls has it, or the modules that the file uses too.

## Mine, to be refused

### Refactorings

- **Put in place**: a `let` goes where it is read, and a call becomes the body of its function. Where an argument has an effect, may panic or is read
  twice, it becomes a `let` first, so all happens as often and in the same order. The body becomes a block, so its values end where they did. A
  function with a `return`, `?` or `fail` before its end is refused, as is one with no body, or called through a `dyn` or a `fn`.
- **Change of form**: a `match` of two arms to `if is`, or to `else` of an `Option` and `catch` of a `Result`, and back; an `if` with an `else` turned
  round, by `!( )`; and an `if` that is all another holds, neither with an `else`, joined by `&&`. A `match` changes only where what it tests is a
  place or has no destructor, as `is` ends it before the `else`. An `if` whose `is` binds a name is not turned round.

## Batches

1. Put in place.
2. Change of form.

Each is held by cases of a text, a selection and what it becomes, by one that is refused, and by the check that the program has the errors it had.
Each refactoring is also made in the cases of `tests/run/`, at places picked by a fixed sequence, and each program prints what it did. `ide/AGENTS.md`
and `lsp/AGENTS.md` take the decisions over.
