# What an editor asks of a program

Answers in places and names of the language. It knows no protocol and does no I/O: [`lsp`](../lsp/AGENTS.md) speaks to the
editor, as rust-analyzer's [layers](https://rust-analyzer.github.io/book/contributing/architecture.html) have it.

- **What only `actions` uses lies in its folder, and is no package**, as rust-analyzer's [`ide-assists`](https://rust-analyzer.github.io/book/contributing/architecture.html) is: it shares `edit`, `names` and `standing` with the rest.
- **What may be written in a manifest is told by the tokens before the cursor and by the structs that the compiler reads the file as**, with the words that a marker of each field has. So a field is declared once, and a file with an open bracket is answered. Refused: the tree, which an error leaves without what stands around the cursor. Cost: a member is offered the fields that its workspace has for it too, which the check then tells.
- **A hover shows the declaration as it is written**, without its body, and the documentation, as gopls and rust-analyzer do;
  of a binding its type. A field written short, `Point(x:)`, is shown as both things it is. A value of several lines, or of more
  than 120 characters, is ` = …`, here and in completion, as a table was sent whole at each letter.
- **The type of a function is that of its result**, and of a slice, an array or a reference that of what is in it. Refused:
  what an `Option` holds, as the enum is a type to read too.
- **Completion puts a name where the cursor is, and checks that body**, as IntelliJ and rust-analyzer do. So `x.` parses,
  and the type of `x` says what follows.
- **A name of another module is offered once a letter is written**, the 100 best of them, after all others, with the `use` it
  takes as the formatter writes it. So is a method whose trait is not in scope, unless the module has that name for another thing.
- **The body of a function that reflects is known once all is checked**, as it is checked for its instances alone. So
  nothing is offered in one.
- **The parameters of a call are found by its tokens**, as a call that is being written has no tree yet. A field is the
  active one by its name.
- **An item of a trait and that of each impl of it are one name**, for references and for renaming.
- **`references.unseen` gives the packages in whose bodies a name may stand unchecked**, so whoever asks for all its places has the check go on first.
- **A new name is tried**: the program is read again with it, and the rename is refused unless it has as many errors as before
  and every name stands for what it did. So a name that is hidden, taken, or has a meaning to the compiler is found by the
  rules of the language. gopls
  [checks each scope](https://github.com/golang/tools/blob/master/gopls/internal/golang/rename_check.go) in place of it,
  rules beside those of its compiler. It costs one whole check.
- **A rename is refused where the check does not know a name**: one with the same text in a function that reflects, in a
  branch that no instance takes or with no instance at all, where it may stand for the thing. So is one of what is
  declared outside of the workspace's folder, or in a program with a syntax error. Refused: a rename with a warning, which
  the protocol has no place for.
- **Of a field written short, the binding is renamed**: `Point(x:)` becomes `Point(x: y)`, and `Point(mut x:)`
  `Point(x: mut y)`. The field is renamed where it is declared, or read by `p.x`.
- **What is missing may be written**: the `use` of a name that nothing declares, one for each module that has it, and of a trait
  whose function is called, the arms that a `match` leaves out, the functions of an `impl`, the fields of a value, an effect in
  a signature or at a call, `.await()` and `mut`. `sema` says what is missing, made of its error, so this package names none of them.
- **An action is tried once it is picked**, as a new name is: the program is read again with it, and it is given where its error is gone
  from the file, whose bodies alone are checked, and nothing is wrong with what it writes. Others may come, as an error hides what is
  checked after it. It takes 90 ms at 70,000 lines. Refused: any new error of the item, by which the arms of a `match` could not be
  written before all after it is right.
- **The item that an action writes in is laid out by the formatter, and no other**, as the rest may be in another style. Each
  `use` that the written text needs comes with it. A name that stands for another thing there refuses the action.
- **The arms are those the check finds left out**, each asked for as if those before it were written, 100 at most:
  `.Rect(..) => not_implemented()`. None is offered where a number or a text is left out. `_ =>` is written for a `@non_exhaustive`
  enum of another package alone, after its variants, as elsewhere it hides the next one.
- **A field gets the binding of its name and type**, with `.move()` where it is not copied, else `not_implemented()`. A pattern gets
  none, as what it leaves out may be meant, and a value none where the module may not name one.
- **An `impl` gets its functions, not its types**, which nothing states. Each is what the trait writes, and names the same things: the
  header's arguments stand for the trait's parameters.
- **An effect is added to the function at the cursor alone**, and its callers are told next, by the same offer. None is offered in an
  `impl` of a trait that does not declare it. Refused: an offer for every caller up to one that has it, as IntelliJ's for exceptions, which edits
  many files and widens signatures that nobody has read. Cost: a pick for each level.
- **None is offered for what is wrong in one instance alone**, as others may lack nothing there.
- **Code in another form does the same things, as often and in the same order**, the ends of values included. The `Hir` says so before
  it is offered, as no count of errors would show it. Where it cannot tell, nothing is offered.
- **It is tried as a new name is**: it is given where the whole program has no error more and each name in it stands for what it
  did. None is offered in a body that reflects, or in a program with a syntax error. Nor is one in a body with a part that was not
  checked, as a branch that no turn of a `comptime for` takes, since another target may take it and what it names is not known.
- **A value is taken out into a `let` before its statement** where nothing before it there has an effect or may panic, it runs once, and
  it has no destructor. What is selected, less the spaces at its ends, is that value. It is named `value`, with a number where
  that is taken, as the protocol has no way to ask for a name. A person renames it. Its type is written where a number in it has none.
- **A value or statements are taken out into a function after the one they are in**, `taken_out`. A binding from around them is a parameter: by
  value where it is copied or given away, else lent by the `&` or the `&mut` that its uses take, and its body names it through that. What is
  bound in them and read after is the result, a named tuple where there are several. In a type's own `impl` it stands there. In an `impl` of a
  trait it stands after that, and is refused where it names `self` or `Self`. It is there under the conditions that they are.
- **None is offered where one of them would leave the function or end sooner**: a `return`, `?`, `break` or `defer` of what is around them, and a
  value whose end does something. A destructor of `core` gives memory back alone, so its end may move. So may none in an `unsafe` block, as the
  check of the program finds.
- **The value of a `let` goes to each place that reads it**, and the `let` goes. Where it is read more than once, or after something else is
  done, it has to be the same each time. `*x` of a `&y` becomes `y`.
- **A call becomes the body of its function**, a block unless that is one expression. An argument that is the same each time stands
  where its parameter is read, and any other is a `let` before the body, in their order, so all happens as often and as it did. `self` is
  then `this`. The names that the body has from another module are brought in, by their items.
- **A function of the same package alone is put in place, and one that is written**: another's body names what is
  its own, and may be another with its next release. Refused too: a body that is left before its end, one that a trait gives, one that names a
  type parameter or calls a trait's function on one, as the type may have its own by that name, and one with a private name of another module.
  One in another file is offered once that is checked.
- **Where a closure holds the value of a `let` that was put in it, its size may change**, as it captures one binding
  less. Nothing else that a program finds does.
- **A test has another form where its keyword is selected**: a `match` of two arms is an `if` by an `is`, an `else` of an `Option` or a `catch` of a
  `Result`, and each of these is a `match`. The branches of an `if` change places by `!( )`, and an `if` that is all another holds is joined to it
  by `&&`. `a == b` is turned to `a != b`, as whoever writes an `ne` of its own means that. Refused: an `if` of more conditions to a `match`, whose
  other arm would be written twice.
- **None is offered where what is tested acts as it ends**, or lends what does, as an `is` ends it before the `else` and a `match` after it. So is
  none of a `match` with a guard, or where a name would be bound that nothing can read.
- **Of an enum with two variants the other arm names the one that is left**, and `_` stands for more: a `_` would lose a value that is must-close.
- **An item is not moved to another module**, until it is decided where it may go. The protocol has no way to ask, so each place would be a line in
  the menu: a new file alone, as gopls has it, or the modules that the file uses too.
- **Comments in what moves go with it**, and where one would be lost, or be there twice, the action is refused. gopls may lose it.
- **`hype check` writes none of these.** Refused: a `--fix`, until someone asks for it.
- **A name is found in what the workspace declares.** Refused: its dependencies, whose names bury one's own, and which going
  to a definition reaches. An `impl` block is none, as its type is found.
- **A name matches where it holds the letters asked for, in order**, the 100 best first: the whole name, its start, the start
  of a word in it. It is of the trees alone, so it waits for no check: 10 ms at 65,000 lines.
- **Names alone are colored**, as the grammars get all else right from the text.
- **A hint is the type of a binding that states none**, after its name. A type past 25 bytes is shown without what is in its
  brackets, and a binding of another type at each turn of a `comptime for` has none. Refused: one after a short `x:`, which would
  read as the field's type; an edit that writes the type, as its names need not be in scope.
- **Folds are made of the tokens**, by lines, so a text with an error has them too. A line starts one at most, the outer, and `use`
  lines are one with those of several lines among them.
- **A format is one edit, of the lines that differ**: what is alike at both ends stays, so a cursor there does. Refused:
  an edit for each difference, which Zed finds
  [by itself](https://github.com/zed-industries/zed/blob/main/crates/project/src/lsp_store.rs) in an edit of several lines.
