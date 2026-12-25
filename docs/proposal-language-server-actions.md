# What the language server offers to write

An editor shows what can be written at the cursor, beside an error or over a selection: what is missing, and the same code in another form. What others offer is [here](research/2026-12-25-addresses-tests-editor-debug.md#what-a-language-server-offers).

## Decided one by one

- **What is missing, and refactorings of three kinds**: code taken out, a thing put in the place of its uses, and a change of form.
- **An item moved to another module waits**, as where it may go is not decided. The protocol has no way to ask, so each place is a line in the menu: a
  new file alone, as gopls has it, or the modules that the file uses too.
- **An effect that is missing is added to the function at the cursor alone**, and its callers are told next, by the same offer. Refused: an offer for
  every caller up to one that has it, as IntelliJ's for exceptions, which edits many files and widens signatures that nobody has read. Cost: a pick
  for each level.

## Mine, to be refused

### For all of them

- **What a refactoring would give is tried as what is missing is**, and it is given where the whole program has as many errors as before and each name that stays stands for what it did, as for a rename. Cost: a check of the file, or
  of all, 1.4 s at 65,000 lines, in which nothing else is answered.
- **A refactoring does the same things, as often and in the same order**, the ends of values included, which no count of errors shows. Where the check
  cannot tell, it is refused.
- **Comments in what moves go with it.** A comment that would be lost refuses the action, where gopls may
  lose it.
- **No refactoring is offered in a body that reflects, or in a program with a syntax error**, as for a rename.
- **`hype check` applies none.** Refused: a `--fix`, until someone asks for it.

### What is missing

| at | it writes | how many |
| --- | --- | --- |
| a method whose trait is not in scope | the trait's `use` | one for each trait |
| an `impl` that lacks functions | each with its signature, `not_implemented()` in it | one |
| a value that lacks fields | each field, with a binding of its name where there is one | one |
| an effect that is not declared | the effect in `uses` | one |
| a call of an `async fn` | `.await()` | one |
| a binding that is changed | `mut` | one |

- **A field gets the binding of its name and type**, with `.move()` where it is not copied, else `not_implemented()`. A pattern gets none.
- **An `impl` gets its functions, not its types**, which nothing states.
- **An effect is added to a function**, not to a `comptime` value, or to an `impl` of a trait that does not declare it.

### Refactorings

- **Take out**: an expression becomes a `let` before its statement, and statements a function after the one they are in. Its parameters, by `&`,
  `&mut` or value, its result, its `uses` and whether it is `async` come from what the check knows of the body. An expression is taken out only where
  nothing before it in its statement has an effect or may panic, where it runs exactly once, and where its value has no destructor. A selection, less
  the spaces at its ends, is a whole expression or whole statements, else nothing is offered. What is bound in it and read after it is the result, a
  named tuple where there are several. The function takes the type parameters and bounds it names, and a `from` where its result needs one. A type
  with no name, as a closure's, refuses it, and so does a `return`, `break`, `continue`, `?` or `fail` that leaves the selection. In a type's own
  `impl` it stands in that block. In an `impl` of a trait it stands after it, and is refused where it names `self` or `Self`. The names are `value`
  and `taken_out`, with a number where they are taken. A person then renames it, as the protocol has no way to ask for a name.
- **Put in place**: a `let` goes where it is read, and a call becomes the body of its function. Where an argument has an effect, may panic or is read
  twice, it becomes a `let` first, so all happens as often and in the same order. The body becomes a block, so its values end where they did. A
  function with a `return`, `?` or `fail` before its end is refused, as is one with no body, or called through a `dyn` or a `fn`.
- **Change of form**: a `match` of two arms to `if is`, or to `else` of an `Option` and `catch` of a `Result`, and back; an `if` with an `else` turned
  round, by `!( )`; and an `if` that is all another holds, neither with an `else`, joined by `&&`. A `match` changes only where what it tests is a
  place or has no destructor, as `is` ends it before the `else`. An `if` whose `is` binds a name is not turned round.

## Batches

1. The rest of what is missing.
2. Take out.
3. Put in place.
4. Change of form.

Each is held by cases of a text, a selection and what it becomes, by one that is refused, and by the check that the program has the errors it had.
Each refactoring is also made in the cases of `tests/run/`, at places picked by a fixed sequence, and each program prints what it did. `ide/AGENTS.md`
and `lsp/AGENTS.md` take the decisions over.
