# The language server

`hype lsp`: messages in, messages out. What it answers is [`ide`](../ide/AGENTS.md)'s. The driver has
the streams, the files and the clock. The times are
[measured](../../../docs/research/2026-12-23-language-server.md).

- **A command of the one executable**, as [Gleam's](https://gleam.run/documentation/language-server-reference/) and
  [Deno's](https://docs.deno.com/runtime/reference/lsp_integration/).
- **The server asks, and the driver answers**: `Server.work()` names what is to be done with the disk, and the driver
  gives it back, so the server has no I/O, as a [sans-I/O](https://sans-io.readthedocs.io/) protocol library. Refused: an
  `Fs` that lays the open texts over the disk, as an implementation of an effect reaches no other; a trait of the
  server's that the driver implements, whose methods would declare every effect of a load.
- **A new program at each change, never a changed one**, which takes over the files that are the same, with their trees and their hashes. Refused:
  queries that remember what they read, as rust-analyzer's, which pay for a language whose names are found through macros
  and globs ([matklad](https://matklad.github.io/2026/02/25/against-query-based-compilers.html)); a copy of the program as it was before the packages that a change reaches, for which every table is copied and each pass over the declarations runs in two parts;
  one program taken back to that point, where an id that a table keeps by mistake gives a wrong answer. **The limit is 100 ms from a
  change to the errors of the file, at 65,000 lines**; at 346,000 an answer comes [176 ms](../../../docs/research/2026-12-28-language-server-reads.md) after a change.
- **The declarations of a dependency that is known to be right are held to the rules again**, as each pass that does so writes what others read too, as which types have a destructor.
  Refused: those that write nothing left out, [half a percent](../../../docs/research/2026-12-28-language-server-reads.md#what-is-right-already) of a small check.
- **One thread, and nothing that runs is cancelled**: a question that waits goes with `$/cancelRequest`. The bodies of the file that was opened or changed last are checked first, then those of the other open files, then all others, a body at a time. After
  each the server looks for a message, and a change drops the program. Refused: a check on a thread of its own, which must
  be stopped from outside. Cost: a comptime value that runs long holds the answers up, to the limit `hype check` has.
- **The errors are those of `hype check`**, all of them, once typing stops for the length of a check. Refused: fewer checks
  in an editor, by which it says a program is right and the compiler does not.
- **A package that is [known to be right](../driver/AGENTS.md#what-the-compiler-made), asked for or not, has its bodies checked once a question needs them**: all of them for references and a new name, where it declares what is asked about or depends on what does, and those of a file that is open. The check then goes on from where it was. So a change in a package of 2 lines
  that takes `std` costs [a ninth](../../../docs/research/2026-12-28-gate.md) of what it did. The user's choice. Refused: all bodies at each change, 0.3 s of a processor for `std` alone. Cost: the first such question after a change waits for that check.
- **One program a workspace**, or a package that stands alone, made when a file of it opens and dropped with its last. A file
  in no package gets syntax errors and formatting.
- **Every file is named by its one path from the root**, so one opened through a link is the program's own. Files are read from
  the disk again each time a program is, so what an editor does not tell of is missed until the next change or save.
- **A program is read again only where it has another text for the file**: one that is opened or closed as the disk has it changes
  nothing. At a close the driver is asked for the text on the disk. Refused: a mark on each document of whose text it
  has, which a tool that writes the file makes wrong; every program read again, 4 s of checking at 65,000 lines for each file that is opened.
- **Nothing is fetched**: a release that is not in the cache is an error that names `hype check`, as Deno's server says that
  a module is not cached. Refused: fetching, by which a mistyped address is asked again at each letter.
- **A question waits for its program, and ends with `ContentModified` where its text changes first**, as the
  [protocol][modified] has it. Its file is then checked to the end before anything else. Refused: an answer from the program
  before, whose places are others.
- **A name is looked for in each workspace with an open file, once all are read**, and no change ends the question, as it has
  no place in a text.
- **A new name is held to the names of the packages that are checked whole**, before and after, as one that is known to be right may be so in part, where a file of it is open, and has nothing that gets the name.
- **References and renaming wait for the whole check**, as the record then has every use. Refused: the files that hold the
  name's text checked first, a second order of the check for the one second after a change.
- **An editor is given the titles of what may be written, and the changes once one is picked**, by `codeAction/resolve`, as it asks at each
  move of the cursor. What it gives back names the document, its version, the selection and the title, and a text that changed
  between is `ContentModified`. An editor that cannot ask for the changes is offered none. Refused: all changes in the first
  answer, a check for each.
- **Code in another form waits for the whole check**, 1.4 s at 65,000 lines, as what is wrong elsewhere is counted. What is missing
  waits for its file alone.
- **Completion, renaming and an action take a program of their own**, read before the one of the text as it is, which then takes its
  trees. Refused: the name put in the one program, whose errors would tell of it.
- **The changes of a name and of an action are of the files as they lie on the disk**: before they are tried, each file of the
  program that is not open is compared with its text there, and where one differs all are read again, three times at most.
  Refused: the word of an editor that it tells of changes, as it watches only the folders it has open; the files that get a
  change alone, as a file that another tool wrote may name the thing too.
- **Changes have the versions of their texts** where the editor takes `documentChanges`, as the
  [protocol](https://microsoft.github.io/language-server-protocol/specifications/lsp/3.17/specification/#workspaceEdit)
  prefers, and `null` for a file that is not open: "the content on disk is the master".
- **All of an item is in the one answer**, its documentation too. Refused: `completionItem/resolve`, for which the server
  would keep the program of a text that is gone.
- **Colors are of the types and modifiers of the protocol**, and all of a file at once. Refused: types of
  its own, as rust-analyzer's, which each editor has to be taught; the parts that changed alone.
- **An editor is told to ask for its colors and hints again once all is checked**, as they may be from before a change of
  another file, or before a body that reflects was checked.
- **What an editor takes is read once, as it starts the server, and followed where the protocol makes it a condition**: `prepareProvider` goes only to one
  with [`prepareSupport`](https://microsoft.github.io/language-server-protocol/specifications/lsp/3.17/specification/#textDocument_rename).
  An editor has to take the outline as a tree (`hierarchicalDocumentSymbolSupport`) and all the kinds of names of 3.17. Refused: a second form of the outline and a second table of kinds, for editors that nobody named.
- **UTF-8 positions where the client offers them, UTF-16 where not**, as every client has the second. The whole text comes
  at each change, not pieces.
- **A message is a struct of what the server reads of it, or says in it**, by [`hype.serial`](../../../library/serial/AGENTS.md), which passes the members that no struct has. A
  message is gone through twice, for its method and then for the parameters of that method. Refused: a tree of values, an allocation each, and a name misspelled in one place is found by nobody.
- **A server that panics ends, and the editor starts it again**, as gopls and clangd do. VS Code does so by itself, and Zed
  by its command. Refused: a small process before the server, which has to read every message and keep every text.
- **The gate holds the server to changed copies of each case**, by a fixed sequence, and to few, as each takes long.

[modified]: https://microsoft.github.io/language-server-protocol/specifications/lsp/3.17/specification/#implementationConsiderations
