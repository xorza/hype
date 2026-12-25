# sema

What `sema` has here and the one in Rust has not. The rest is
[as there](../../rust/crates/sema/AGENTS.md).

## The check, for an editor

- **What each name stands for is written down where it is resolved**, in every file of an editor's program, with the type of
  each binding and field. Hover, definitions, references and colors read this record. A check of the compiler takes as long with it as without. Refused: of open files alone, which is one more state
  to keep.
- **The `Hir` of each body with nothing wrong stays, for an editor alone**: it is what tells how often a value is evaluated,
  and in which order, for code that is written at another place. It costs 40 MB at 65,000 lines and no time that shows. Refused:
  the body checked again when it is asked for, a second way into the check.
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

## A function that waits

- **A task is a state machine with no stack.** Refused: a stack a task, which references point into, so it cannot move or
  grow and each reserves a whole one. Cost: a pass over `Mir` every later feature goes through, and a recursive `async fn`
  that is boxed by hand.
- **Its frame is laid out from the `Mir` of each instance, once every instance is found**, callees first: the checks, the
  borrow check and the drops see an ordinary body. Refused: a layout in `ir` after the optimizer, as LLVM's, whose frames
  are smaller, but `size_of` a closure then depends on what was optimized; one before the borrow check, which would be
  taught frames.
- **A frame holds the parameters, the result, what lives across an `await`, and the frame of the callee that runs.** Two that
  never live at one `await` share their room, and a value moved out is not alive. A large argument that leaves its place is
  lent where it lies, as a plain call has it, so no frame holds it twice, which Rust's
  [do](https://github.com/rust-lang/rust/issues/62958).
- **An `async` closure is its captures, then the room of its run**, which reads them through a pointer. Refused: a `boxed`
  call the compiler knows, an allocation for each read.
- **An awaited operation under `dyn` has the room of the largest implementation the program reaches**, taken from the tables.
- **A `comptime` value measures no `async` closure**, as a body it runs is made before all are known. Refused: a guess of its
  size, by which one program has two.
