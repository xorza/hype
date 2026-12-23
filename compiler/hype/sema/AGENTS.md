# The check, for an editor

What `sema` has here and the one in Rust has not. The rest is
[as there](../../rust/crates/sema/AGENTS.md).

- **What each name stands for is written down where it is resolved**, in every file of an editor's program, with the type of
  each binding and field. `Hir` ends with its body, and stays so. Hover, definitions, references and colors read this
  record. A check of the compiler takes as long with it as without. Refused: of open files alone, which is one more state
  to keep; the type at each node, which nothing shows.
- **A file with a syntax error is checked, for an editor alone**: what holds the error reports the syntax error and no other,
  and still gives its types; every other item is checked in full. `hype check` goes on to stop there. Refused: the last
  text that parsed, whose places are no longer the file's.
- **An item that cannot be read is left out of its list, for an editor alone**, so a stage meets an `Error` node only where a
  node has to be. Refused: an `Error` in every list, which each walk of one would skip.
- **What a syntax error may be the reason of is not told**: anything else in the innermost item that holds it, a name nothing
  is found under where such an item has it, and what a function with a wrong head takes. Where the braces of a file do not
  pair up, the whole file is such an item. rustc keeps
  [`ErrorGuaranteed`](https://rustc-dev-guide.rust-lang.org/diagnostics/error-guaranteed.html) for the same end. Refused: every
  error, of which one cut brace gave 48 that were none; none at all while a file has a syntax error, by which the
  errors of all others go and come at each word.
- **The check can stop before each body, each reflecting default and each instance**, and goes on from there. The three
  are asked one closure, `pause`, which is what the server looks for a message with.
- **What may be written is found where the check would report the name as unknown**: there it says what it knows of the place,
  a value's type, a module or the names in scope. Refused: a search of the tree in `ide`, which would name each thing by a
  second set of rules.
