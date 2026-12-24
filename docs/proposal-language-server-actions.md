# What the language server offers to write

An editor shows what can be written at the cursor, beside an error or over a selection: what is missing, and the same code in another form. And a name
is found in the whole workspace. What others offer is [here](research/2026-12-25-addresses-tests-editor-debug.md#what-a-language-server-offers).

## Decided one by one

- **What is missing, and refactorings of four kinds**: code taken out, a thing put in the place of its uses, a change of form, and an item moved to
  another module.

## Mine, to be refused

### For all of them

- **What an action would give is tried once it is picked**: the program is read again with the edit. What writes something missing is given where its
  error is gone from the file, whose bodies alone are checked. Others may come, as an error hides what is checked after it. A refactoring is given
  where the whole program has as many errors as before and each name that stays stands for what it did, as for a rename. Cost: a check of the file, or
  of all, 1.4 s at 65,000 lines, in which nothing else is answered.
- **A refactoring does the same things, as often and in the same order**, the ends of values included, which no count of errors shows. Where the check
  cannot tell, it is refused.
- **An editor is given the titles, and the edit once one is picked**, by `codeAction/resolve`, as it asks at each move of the cursor. A text that
  changed between gives `ContentModified`. An action's `data` names the document, its version, the selection and the action, and an editor that cannot
  resolve an `edit` is offered none. An action that is refused when picked says why. Refused: every edit in the first answer, a check for each.
- **The text is laid out by the formatter**, and comments in what moves go with it. A comment that would be lost refuses the action, where gopls may
  lose it.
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

- **`sema` says what is missing as one `export` enum**, made from the error and the tree, so `ide` names no error. Errors at one place make one
  action, and one with a single answer is the preferred one.
- **The arms are those the check finds left out**, each asked for as if those before it were written, 100 at most: `.Rect(..) => not_implemented()`.
  None is offered where a number or a text is left out. `_ =>` is written for a `@non_exhaustive` enum of another package alone, after its variants,
  as elsewhere it hides the next one.
- **A field gets the binding of its name and type**, with `.move()` where it is not copied, else `not_implemented()`. A pattern gets none.
- **An `impl` gets its functions, not its types**, which nothing states.
- **Each `use` that the written text needs comes with it**, `core.panic.not_implemented` among them. A name the module may not see refuses the action.
- **An effect is added to a function alone**, not to a `comptime` value, or to an `impl` of a trait that does not declare it.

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
- **Move**: an item, with its `impl` blocks and the tests that name it and nothing else of the module, to a new file beside its own, named after it in
  lower case with `_`. The `use` lines of each file of the workspace follow. What is now named from farther, moved or left behind, gets the narrowest
  of `pub(parent)` and `pub` that does. Its kind is
  [`refactor.move`](https://github.com/microsoft/language-server-protocol/blob/gh-pages/_specifications/lsp/3.18/language/codeAction.md). An editor
  that takes no `documentChanges` with `create` is offered none. The trial's texts may name a file that is not on the disk.

### A name in the workspace

- **`workspace/symbol` gives what the workspace declares**, with the module it is in. Refused: its dependencies, whose names bury one's own, and which
  going to a definition reaches.
- **A name matches where it holds the letters asked for, in order**, in either case, and the 100 best come first: the whole name, then its start, then
  the start of a word in it. Equals go by the shorter name, then by the path.
- **It is made of the trees alone**, by the outline of each file, so it answers before the check does. Each workspace with an open file is searched,
  once its files are read. Items, methods, fields, variants and tests count, `impl` blocks do not. Nothing typed matches all. A changed text does not
  end the question.

## Batches

1. `workspace/symbol`.
2. `codeAction` with its trial, and the `use` of a name and the arms of a `match`.
3. The rest of what is missing.
4. Take out.
5. Put in place.
6. Change of form.
7. Move, which edits several files.

Each is held by cases of a text, a selection and what it becomes, by one that is refused, and by the check that the program has the errors it had.
Each refactoring is also made in the cases of `tests/run/`, at places picked by a fixed sequence, and each program prints what it did. `ide/AGENTS.md`
and `lsp/AGENTS.md` take the decisions over.
