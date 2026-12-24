# What the language server offers to write

An editor shows what can be written at the cursor, beside an error or over a selection: what is missing, and the same code in another form. And a name
is found in the whole workspace. What others offer is [here](research/2026-12-25-addresses-tests-editor-debug.md#what-a-language-server-offers).

## Decided one by one

- **What is missing, and refactorings of four kinds**: code taken out, a thing put in the place of its uses, a change of form, and an item moved to
  another module.

## Mine, to be refused

### For all of them

- **What an action would give is tried**, as a rename is: the program is read again with the edit. What writes something missing is offered only if
  the error is gone and no other came, and a refactoring only if there are as many errors as before. So no action has rules of its own on names, moves
  and loans beside the compiler's. Cost: a check for the one that is picked.
- **An editor is given the titles, and the edit once one is picked**, by `codeAction/resolve`, as it asks at each move of the cursor. A text that
  changed between gives `ContentModified`. Refused: every edit in the first answer, a check for each. An action that is refused when picked says why.
- **The text is laid out by the formatter**, and comments in what moves go with it. A comment that would be lost refuses the action, where gopls loses
  it.
- **None is offered in a body that reflects, or in a program with a syntax error**, as for a rename. What is missing needs no whole program.
- **`hype check` applies none.** Refused: a `--fix`, until someone asks for it.

### What is missing

| at | it writes | how many |
| --- | --- | --- |
| a name that is not declared | its `use` | one for each module that has it |
| a method whose trait is not in scope | the trait's `use` | one for each trait |
| a `match` that leaves something out | an arm for each variant left out, `not_implemented()` in it | one |
| an `impl` that lacks functions | each with its signature, `not_implemented()` in it | one |
| a value that lacks fields | each field, with a binding of its name where there is one | one |
| an effect that is not declared | the effect in `uses` | one |
| a call of an `async fn` | `.await()` | one |
| a binding that is changed | `mut` | one |

- **An edit is made from the error's own data**, not its text, so `ide` asks `sema` what the error holds. An action with one answer is the preferred
  one.
- **`_ =>` is never offered**, as it hides the next variant from the check.

### Refactorings

- **Take out**: an expression becomes a `let` before its statement, and statements a function after the one they are in. Its parameters, by `&`,
  `&mut` or value, its result, its `uses` and whether it is `async` come from what the check knows of the body. It is refused where a `return`, a
  `break` or a `?` leaves the selection for a place that the function cannot. The names are `value` and `taken_out`, with a number where they are
  taken. A person then renames it, as the protocol has no way to ask for a name.
- **Put in place**: a `let` goes where it is read, and a call becomes the body of its function. Where an argument has an effect, may panic or is read
  twice, it becomes a `let` first, so all happens as often and in the same order. A function that returns from its middle is refused, as is one
  through a `dyn` or a closure.
- **Change of form**: a `match` of two arms to `if is` or `let else` and back, an `if` turned round, and a nested `if` joined by `&&`. Each only where
  it means the same.
- **Move**: an item, with its `impl` blocks and tests, to a new module named after it, or to one that the file already uses. The `use` lines of each
  file follow, and what is seen from farther gets the narrowest of `pub` that does. Its kind is `refactor`, as the protocol has none for a move.

### A name in the workspace

- **`workspace/symbol` gives what the workspace declares**, with the module it is in. Refused: its dependencies, whose names bury one's own, and which
  going to a definition reaches.
- **A name matches where it holds the letters asked for, in order**, in either case, and the 100 best come first: the whole name, then its start, then
  the start of a word in it. An editor sorts again by its own rules.
- **It is made of the trees alone**, by the outline of each file, so it answers before the check does.

## Batches

1. `workspace/symbol`.
2. `codeAction` with its trial, and the `use` of a name and the arms of a `match`.
3. The rest of what is missing.
4. Take out. 5. Put in place. 6. Change of form. 7. Move, which edits several files.

Each is held by cases of a text, a selection and what it becomes, by one that is refused, and by the check that the program has the errors it had.
`ide/AGENTS.md` and `lsp/AGENTS.md` take the decisions over.
