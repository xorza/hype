# `hype lsp`

The compiler answers an editor: errors as one types, formatting, types, definitions, completion, references, renaming,
exact colors. Facts are in [`research/`](research/2026-12-22-workspaces-packages-lsp.md). It does not wait for
fetching, but for the optimizing backend, as it is written in the compiler in Hype alone.

## Why it can be simple

The compiler in Rust reads every declaration of the compiler in Hype, 65,600 lines, in 49 ms from its text, and a file's
bodies in 3 ms on average. Its whole check takes 1.28 s, nearly all of it bodies. The compiler in Hype takes [4 times as
long](research/2026-12-22-compiler-in-hype-measured.md) until it optimizes, past the limit below. A function's body
changes nothing outside it, as every signature is written out, so an editor needs the declarations and the bodies of the
file it shows.

## Decisions

- **A command of the one executable**, as [Gleam's](https://gleam.run/documentation/language-server-reference/) and
  [Deno's](https://docs.deno.com/runtime/reference/lsp_integration/). Refused: written in Rust first, by which the
  server is written twice.
- **A new program at each change, never a changed one**: the texts are kept in memory, and declarations are read again.
  Refused: queries that remember what they read, as rust-analyzer's, which pay for a language whose names are found
  through macros and globs ([matklad](https://matklad.github.io/2026/02/25/against-query-based-compilers.html)); trees kept
  from one program to the next, which save 35 ms at this size. **The limit is 100 ms from a change to the errors of the
  file, at 65,000 lines**; past it, trees are kept first.
- **Bodies are checked when asked for**: those of open files first, then all others, a body at a time. After each body
  the server looks for a message, and a change drops the program. So there is one thread, and nothing to cancel. The
  standard input must then say whether it holds anything, without waiting. Refused: a check on a thread of its own,
  which must be stopped from outside. Cost: a comptime value that runs long holds the answers up; its limit is the one
  `hype check` has.
- **The errors are those of `hype check`**, all of them, once typing stops for the length of a check. Refused: fewer checks
  in an editor, by which it says a program is right and the compiler does not.
- **A file with a syntax error is checked, here alone**: what holds the error reports the syntax error and no other, and still
  gives its types; every other item is checked in full. `hype check` goes on to stop there, as `sema` has it.
  Refused: the last text that parsed, whose places are no longer the file's.
- **What each name stands for is written down where it is resolved**, in every file of an editor's program, with the type of
  each binding and field. `Hir` ends with its body, and stays so. Hover, definitions, references and colors read this
  record. It is no slower: a check of the compiler takes 1.31 s with it and without. Refused: of open files alone, which is
  one more state to keep; the type at each node, which nothing shows.
- **Completion puts a name where the cursor is, and checks that body**, as IntelliJ and rust-analyzer do. So `x.` parses,
  and the type of `x` says what follows.
- **Two packages, `ide` and `lsp`**, with no I/O. The first answers in places and names of Hype and knows no protocol;
  the second is messages in, messages out, with the JSON it needs, written here as nothing is depended on. The driver has the
  streams, the files and the clock. As rust-analyzer's
  [layers](https://rust-analyzer.github.io/book/contributing/architecture.html).
- **UTF-8 positions where the client offers them, UTF-16 where not**, as every client has the second. The whole text comes
  at each change, not pieces.
- **One program a workspace**, or a package that stands alone, made when a file of it opens and dropped with its last. A file
  in no package gets syntax errors and formatting.
- **Zed starts it, VS Code does not yet**, as you decided. Zed's extension gets its first code, a small crate on
  `zed_extension_api`, which finds `hype` on the path or where the settings say. It is in no workspace of the compiler in
  Rust, whose own rule of no dependency stands. VS Code keeps its colors.

Taken while the batches were done:

- **A format is one edit, of the lines that differ**: what is alike at both ends stays, so a cursor there does. Refused:
  an edit for each difference, which Zed finds
  [by itself](https://github.com/zed-industries/zed/blob/main/crates/project/src/lsp_store.rs) in an edit of several lines.
- **Folds are made of the tokens**, by lines, so a text with an error has them too.
- **A JSON text is read into a flat list, and written with no tree.** Refused: reflection from structs of the protocol, as
  most fields of a message are not read, and a tree of values, an allocation each.
- **The check can stop before each body, each reflecting default and each instance**, and goes on from there. The three
  are asked one closure, `pause`, which is what the server looks for a message with.
- **`In.is_ready` says whether a read would wait**, in `DESIGN.md`. Refused: a thread that reads.
- **The server asks, and the driver answers**: `Server.work()` names what is to be done with the disk, and the driver
  gives it back, so the packages of the server have no I/O, as a [sans-I/O](https://sans-io.readthedocs.io/) protocol
  library. Refused: an `Fs` that lays the open texts over the disk, as an implementation of an effect reaches no other;
  a trait of the server's that the driver implements, whose methods would declare every effect of a load.
- **Trees are kept from one program to the next where the text is the same**, which the limit called for: of 92 ms from a
  change to the file's errors, 40 were parsing. It is 51 ms, on a high-end x86-64 laptop at 65,000 lines. Files are read
  from the disk again each time, 6 ms, so nothing on it is missed where an editor does not tell of it.
- **Every file is named by its one path from the root**, so one opened through a link is the program's own.
- **Nothing is fetched**: a release that is not in the cache is an error that names `hype check`, as
  [Deno's](https://docs.deno.com/runtime/reference/lsp_integration/) server says that a module is not cached. Refused:
  fetching, by which a mistyped address is asked again at each letter.
- **A server that panics ends, and the editor starts it again**, as gopls and clangd do. VS Code does so by itself, and Zed
  by its command. Refused: a small process before the server, which has to read every message and keep every text, and
  a way to write to a child that the library has not.

- **An item that cannot be read is left out of its list, for an editor alone**, so a stage meets an `Error` node only where a
  node has to be. Refused: an `Error` in every list, which each walk of one would skip.
- **What a syntax error may be the reason of is not told**: anything else in the innermost item that holds it, a name nothing
  is found under where such an item has it, and what a function with a wrong head takes. Where the braces of a file do not
  pair up, the whole file is such an item. rustc keeps
  [`ErrorGuaranteed`](https://rustc-dev-guide.rust-lang.org/diagnostics/error-guaranteed.html) for the same end. Refused: every
  error, of which one cut brace gave 48 that were none; none at all while a file has a syntax error, by which the
  errors of all others go and come at each word.
- **The server is held to two changed copies of each case in the gate**, by a fixed sequence, and was to 90,000 texts while it
  was written. Refused: more in the gate, at a second for each two.
- **A question waits for its program, and ends with `ContentModified` where its text changes first**, as the
  [protocol](https://microsoft.github.io/language-server-protocol/specifications/lsp/3.17/specification/#implementationConsiderations)
  has it. Its file is then checked to the end before anything else. Refused: an answer from the program before, whose places
  are others.
- **A hover shows the declaration as it is written**, without its body, and the documentation, as gopls and rust-analyzer do;
  of a binding its type. A field written short, `Point(x:)`, is shown as both things it is.
- **The type of a function is that of its result**, and of a slice, an array or a reference that of what is in it. Refused:
  what an `Option` holds, as the enum is a type to read too.
- **The body of a function that reflects is known once all is checked**, as it is checked for its instances alone. So
  nothing is offered in one.
- **What may be written is found where the check would report the name as unknown**: there it says what it knows of the place,
  a value's type, a module or the names in scope. Refused: a search of the tree in `ide`, which would name each thing by a
  second set of rules.
- **It takes a program of its own, read before the one of the text as it is**, which then takes its trees. So it costs one
  more reading of the declarations, 68 ms to the answer at 65,000 lines, and none where the next letter only filters the
  list. Refused: the name put in the one
  program, whose errors would tell of it.
- **A name of another module is offered once a letter is written**, 100 of them at most, after all others, with the `use` it
  takes as the formatter writes it. So is a method whose trait is not in scope.
- **All of an item is in the one answer**, its documentation too. Refused: `completionItem/resolve`, for which the server
  would keep the program of a text that is gone.
- **The parameters of a call are found by its tokens**, as a call that is being written has no tree yet. A field is the
  active one by its name.
- **References and renaming wait for the whole check**, 1.3 s after the last change at 65,000 lines, and nothing where it is
  done, as the record then has every use. Refused: the files that hold the name's text checked first, a second order of the
  check for the one second after a change.
- **A new name is tried**: the program is read again with it, and the rename is refused unless it has as many errors as before
  and every name stands for what it did. So a name that is hidden, taken, or has a meaning to the compiler is found by the
  rules of the language, not by a list of cases beside them. gopls
  [checks each scope](https://github.com/golang/tools/blob/master/gopls/internal/golang/rename_check.go) in place of it, and
  says where it does not. It costs one whole check, 1.4 s at 65,000 lines.
- **A rename is refused where the check does not know a name**: one with the same text in a `comptime` branch that is not
  taken, or in a function that reflects and has no instance, where it may stand for the thing. So is one of what is declared
  outside of the workspace's folder, or in a program with a syntax error. Refused: a rename with a warning, as a
  protocol without a place for it would hide one.
- **An item of a trait and that of each impl of it are one name**, for references too.
- **Of a field written short, the binding is renamed**: `Point(x:)` becomes `Point(x: y)`. The field is where it is declared
  or read by `p.x`.

## Plan

Each batch works in Zed when it ends. Tests are texts with a mark at the cursor and the answer beside them, and a few whole
conversations through the executable.

- [ ] **8. Colors and hints**: semantic tokens, and the types of bindings that state none.

Done when all of it works in Zed on this repository within the limit.

## Risks

- **A panic ends the server**, as no program in Hype catches one, so a stage that is new to a missing part is tried on changed
  copies of the suites' cases first.
- **The reflecting defaults take 483 ms of the whole check**, in one pass. It must stop between instances as between bodies.
- **Trying the extension takes Rust's `wasm32-wasip2` target**, which Zed builds it for. Whoever runs batch 1 needs it
  installed: `rustup target add wasm32-wasip2`. CI does not build the extension.
