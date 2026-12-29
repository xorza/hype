# sema

Decisions of the checker, the lowering, the borrow checker and the interpreter. The language is
[`DESIGN.md`](../../../docs/DESIGN.md)'s.

## The package

- **One package, as its parts call each other**: checking a type may evaluate a comptime value, which
  lowers and interprets a function, which checks its types. As rust-analyzer's
  [`hir-ty`](https://github.com/rust-lang/rust-analyzer/tree/master/crates/hir-ty). Refused: a package a
  pass with the calls turned round through a trait or a table of functions, dynamic dispatch to split
  what is one recursion.
- **The check finds every instance, not the backend**: a function that reflects is checked for
  each, so making one can fail, and `drive.check` must say so.
- **The modules stand in an order**, each using those before it: `value`, `program` (the tables), `types` (what is
  asked of types), `hir`, `mir`, `borrowck`, `machine`, `resolve`, `check`, `drive` (what runs the passes, and in which order)
  and `code`. A few uses go up, as a value is computed when a type names it, and the tables hold what later modules
  make; `layers.rs` of the [harness](../../../tests/harness/AGENTS.md) lists each and refuses another. Refused: a folder
  for all that names the `Program`, where any file may use any, and so each hangs on every other; the order
  written and not checked, which the next import breaks.

## Checking

- **A program with a syntax error is checked no further**, as Go's compiler does: an error in a recovered
  tree may be the recovery's alone. Refused: checking such trees, which [an editor needs](#the-check-for-an-editor) and a
  compiler run from a terminal does not. Cost: that round shows no other error.
- **One mistake, one error**: what does not fit has the error type from then on, which fits everywhere.
- **Errors are told in the order of the text**, of two at one place an error before a warning, and then by what they say, so neither
  compiler's list hangs on what it looks at first. Refused: the order they are found in, which the two do not share.
- **A closure that a `let` binds is called through its table**, as a `&fn` to it is, so there is one way into a
  closure. [`ir`](../ir/AGENTS.md) calls it straight where the table is known.
- **`?`, `else`, `catch`, `fail` and `for` are made of other `Hir`**, so no later stage knows
  them. Refused: a node for each, which every later stage would learn.
- **What a number has, `wrapping_add` or `sqrt`, the checker gives**, as an operator of the `Hir`. Refused: functions of
  `core`, as an `impl` block names one type and there are 130 integer types; a trait of the integers with an intrinsic
  behind each, two ways to say what one operator does.
- **What of a number is written in Hype is one block of `core`, `@lang(integer) impl<T: …> T`**, for every integer, and a block of each float type,
  so such a function needs no change of a compiler. Refused: each as an operation of the compiler and of the bootstrap, as `count_ones`,
  whose bodies would be written twice; a block for each of the 130 types; a trait for integers, which each file would bring in by `use`, as
  [`num`](https://docs.rs/num-traits) has it in Rust.
- **Whether a returned value is wrapped is asked before it is held to the return type**, by a check that
  binds nothing. Refused: holding it first, whose failure has already bound a literal to the wrong
  level.
- **An answer about a type not known yet is asked again at the body's end**: that it is copied, that it
  is not must-close, that an associated type of one is the type its place states. So none rests on a guess.
- **Two impls overlap where their headers unify**, a bound never telling them apart, so solving finds one
  impl or none. It is why `for` asks for `Iterator` and then `IntoIterator`, and `?` calls `From` only
  where the two errors differ: Rust's blanket impls behind both would overlap every other impl.
- **A trait's `dyn` is judged before any value is computed**, with the signature of every function of every trait read: a value may make a
  table, whose slots are counted from them. Refused: to read them on demand, which the reading of a signature that names the `dyn` waits on
  itself.
- **`Send` and `Sync` are found by the solver from what a type holds**, a type that holds itself taken
  as so until something in it is not, as rustc's
  [auto traits](https://rustc-dev-guide.rust-lang.org/traits/resolution.html). An impl for a struct says all there is
  for it. An error names the type in the way and each field that leads to it. Refused: a mark kept on
  each struct, which a type parameter and a closure would still need the search for.
- **A derived struct whose argument is open is not `Send`**, with the reason, as what it holds is not known. Refused: to ask
  each instance again, by which a generic function passes its check and fails where it is called.
- **Facts are kept with a type as it is interned**, as rustc's
  [`TypeFlags`](https://github.com/rust-lang/rust/blob/master/compiler/rustc_type_ir/src/flags.rs). Refused: a memo in each walk
  that asks for one.
- **A type of an instance has a bound on its nodes, beside the one on nesting**, as rustc's
  [`type_length_limit`](https://doc.rust-lang.org/reference/attributes/limits.html#the-type_length_limit-attribute). Refused: the
  nesting alone, which a type that doubles meets after 2^128 nodes.
- **What a closure holds for an effect is judged by the effect**, not by the type of what implements it:
  a type may be `Sync` and its operations still take `&mut Self`.
- **What a derived struct may hold is told from its declaration**, every branch counted, so it is known
  before any condition is computed. It may say more than one type holds, never less. The type stays
  `Columns<Player>`: refused, a new type for each as Zig's
  [`@Type`](https://ziglang.org/documentation/0.14.1/#Type) makes, which no impl of the generic one fits.
- **A `fn` type that a declaration writes keeps what was written, and is settled once every struct is read**: which structs hold a reference says what its result
  depends on, and a header, a bound or a field may write one before. `types/open_fns.hype` then puts the settled type in every table that holds one, and
  one it leaves out panics where its sources are asked for. Refused: the fields read before the headers, which moves the question to a `fn` in a field; the
  type changed in its place, by which one with arguments put in and the same one written out are two.
- **A type read before a comptime value may be computed holds the value's name**, which each reader of the declaration puts the
  value in place of: what a value's body computes may name any type and call any impl. What every struct is asked before that,
  which holds a reference and which must be closed, no length changes. Refused: each struct read when first asked for, by which
  those answers wait on the values, and one of a ring is asked for half read.
- **A `comptime if` keeps the branches it does not choose until the body is checked**: the body is lowered with all of
  them, as if any could run, for its moves and its borrows, and once more with the chosen one, for its `Mir`. Refused:
  taking the others out of the `Mir`, a second way to number its blocks. Cost: a body with a branch not chosen is lowered
  twice.

## Layouts

- **Fields lie from the largest alignment to the smallest, those of one alignment in the order written**, a struct's, a tuple's,
  a variant's and what a closure captures, as rustc
  [sorts](https://github.com/rust-lang/rust/blob/master/compiler/rustc_abi/src/layout.rs) them: a type is a multiple of its
  alignment long, so nothing is between two fields. A struct marked `@layout(c)` keeps the order written. Offsets are asked for by a
  field's position as written, so nothing else knows of the order. Refused: the scalar with the most spare numbers moved to an end, as rustc does,
  which matters only where two variants with fields hide a tag.
- **A tag of its own lies after the largest payload**, where the padding is: `{ A(x: u64, y: u8), B }` takes 16 bytes, and 24 with the tag
  before. Refused: the tag first and each variant's fields from the smallest alignment on, rustc's way to the same size, a second order of fields.
- **An enum's tag is hidden in its payload where every variant but one takes no bytes**, and that one holds a scalar with a
  number it never is for each of the others, as rustc's
  [niches](https://doc.rust-lang.org/nightly/nightly-rustc/rustc_abi/enum.TagEncoding.html). Of several such scalars the one with
  the most numbers has it, and what is left is there for an enum around. Refused, until measured: a tag hidden where two
  variants have fields.
- **A closure and a `Shared` have no such number**: one that waits writes over what it captured, and another thread may write
  what a `Shared` holds while the tag is read. Cost: an `Option` of one keeps a tag of its own.
- **An enum that is one address, or 0, is held as an address**, by which an external function is passed an `Option<*T>` as C
  passes a pointer that may be null.
- **Which numbers are which variants is `Spare` and `HiddenTag`, and all that reads or writes a tag asks them**: the
  interpreter, the constants and the backend.

## Mir

- **A check that can panic is part of its operation**, an index's aside: no edge leaves for the panic, as
  nothing runs after one. Refused: a branch after every operation, as rustc's `Assert`, there for the
  cleanup of an unwinding panic. An index is a block's end, as the place it reaches is read by many.
- **A body's moves, drops and borrows are checked before it is done**, so comptime runs no body with
  anything wrong. Refused: borrows in a package that runs after `drive.check`, where comptime would run
  a body before they are checked.
- **Borrows are checked by RFC 2094**, on the `Mir` as lowered, before its drops are decided. Refused:
  [Polonius](https://github.com/rust-lang/polonius), more precise and more to build than "as in Rust"
  asks.
- **A use of a place says how deep it goes, one of three, and what ends a value asks a question of its own**, as rustc's
  [`AccessDepth` and `PlaceConflictBias`](https://github.com/rust-lang/rust/blob/master/compiler/rustc_borrowck/src/places_conflict.rs).
  Refused: a flag where two places are compared, which leaves its callers to know the side to err to.
- **A contract is a list of `Stated`, made by one function for both sides**, `state_contract`: a call makes each a constraint, and a body
  walks the list from each region of its signature. The body's list never goes to its constraints, by which it would prove itself right.
  Refused: a second reading for the body, into sets joined until none changes, that a comment keeps alike.
- **What a caller takes of a result is what the body is held to.** An exact region of a
  parameter given by value is the result's own, both ways, but for two references of different types, which are never the same
  one. Refused: both ways for every exact region, which makes a reference's own lifetime that of what is behind it.
- **A type parameter in scope has one region, of what a value of it refers to**, which the body does not see: where a `dyn` or a `fn` hides the value, and
  where a call takes a reference out of it. What it reaches of the signature is held to the signature that a caller knows, an impl's to its trait's. Rust has no
  such check, as a `Box<dyn Trait>` there is [`'static`](https://doc.rust-lang.org/reference/lifetime-elision.html#default-trait-object-lifetimes) unless it says less.
- **How a closure ties what it captured, what it is given for a type parameter and what it gives is told by its body**, which is checked first, to where it is taken as a `fn`, as rustc's
  [closure requirements](https://rustc-dev-guide.rust-lang.org/borrow-check/region-inference/closure-constraints.html) are.
  Refused: a guess by the types where it is taken, which refuses closures that keep the two apart.
- **What is matched is held by a loan of a kind of its own, `Borrow.Matched`**, while a later value or a guard runs: no reference that leads
  to it may be assigned, and another field beside it may. rustc keeps the same with
  [fake borrows](https://github.com/rust-lang/rust/blob/master/compiler/rustc_mir_build/src/builder/matches/util.rs), one of each prefix, as a `&`
  of `*r` does not keep `r` from being assigned. Refused: a plain `&` of each prefix, which refuses a guard that changes another field.
- **An index that runs code is checked again and lends nothing**, by a second comparison there alone. Refused: a loan of what is indexed while
  the index runs, as [rustc](https://github.com/rust-lang/rust/blob/master/compiler/rustc_mir_build/src/builder/expr/as_place.rs) has
  it, which refuses `self.rows[1][self.step()]`.
- **An intrinsic that reads through a value given away moves it first**, as of `text.move().len()`. Refused: the form an error, which is right for
  any other function.
- **What is lent as a `dyn` or a `fn` is no data of the program**: the body makes the value and its table. Refused: a link from the data to a
  table, as tables are made for each instance once its types are known.
- **An assignment writes its place once, when each scope in its value has ended**: what one statement or call writes goes straight
  there, and any other value is made in a local first, as rustc's
  [`stmt_expr`](https://github.com/rust-lang/rust/blob/master/compiler/rustc_mir_build/src/builder/expr/stmt.rs) makes each. So is one
  that reads through a loan made in the body, `x = *r` and `x = f(&x)`: the loan may be of the place, and is done with before the write.
  Refused: a local for each, a copy more in every `x = f(y)`; a point between the reads and the write of one statement, which a call has
  none of, as it writes its result while it still reads.
- **An array of equal values is one value, `Repeat`**, as rustc's
  [`Rvalue::Repeat`](https://doc.rust-lang.org/nightly/nightly-rustc/rustc_middle/mir/enum.Rvalue.html), which a backend writes once
  and copies after itself, twice as much each time. Refused: a loop in the `Mir`, a step of the interpreter for each byte.
- **A drop is written out as calls once the types are known.** Refused: a drop that the interpreter and
  the backend each walk, two engines for one order.
- **An instance has a `Mir` of its own, its arguments put in once.** Refused: a generic one that each
  reader substitutes as it reads, a place to forget it.
- **What is passed for an effect is copied freely and is no loan**, held as long as a `&` would be, so a
  closure and the function it is passed to may use one effect. `borrowck/effects.hype` holds what makes
  that sound.
- **That a `with` answers only for what is made under it is told by regions**, in `borrowck/withs.hype`, once they are
  solved. A value goes there through no local whose type holds nothing that may ask the effect. A closure is checked before
  the function it is written in, which then answers for what the closure captured or is given. A body
  where `borrowck/effects.hype` found something is not checked for this, so one mistake is one error.
- **A `match` is lowered one arm after another.** Cost: a tag is read again for each arm that tests it,
  where rustc's decision tree reads it once.
- **A text in a pattern is found equal by a call of `Eq.eq`**, as `==` finds it and as rustc lowers it.
  Refused: its bytes compared one by one in the blocks, a second meaning of equal. Cost: a `match` on a text
  needs a library.

## The interpreter

- **What a comptime value may keep is asked of the value and not of its type**: `None` of an `Option<&Atomic<i32>>` is kept, as in
  [Rust](https://doc.rust-lang.org/reference/const_eval.html), which refuses a borrow of what may change behind a `&` and no `None`.
- **It is comptime's alone, reads the program and never changes it, and returns where it needs the outside**, which ends the
  value: `Outcome.Extern`. Refused: a trait of the host it calls, a generic over all of it or a `dyn` in its loop, for
  what a return value does.
- **A comptime value checks and makes all it will run before it runs**, so no run stops to ask for a body.
- **A pointer is an allocation, its life and an offset, and has no address**, so a run's answer does not
  hang on where a value lands. Refused: an address for each allocation, as Miri's
  [exposed provenance](https://doc.rust-lang.org/std/ptr/index.html#exposed-provenance), which a program
  would see.
- **The locals of the calls that run are slots of one buffer, and each block of the heap has its own.** A pointer names a slot and an
  offset, held to the slot's end, so a use after a free, a second free and a read past an end are caught where they happen. Refused: a
  buffer for each local, kept for the next in its place: a large local reached at many depths left one at each.
- **What a byte is stands beside it: never written, of a number, or which byte of a pointer**, whose word is an identity of what it points into and
  an offset. So a copy carries a part of a pointer as one, as rustc's [provenance](https://github.com/rust-lang/rust/blob/master/compiler/rustc_middle/src/mir/interpret/allocation/provenance_map.rs)
  does of each byte, and none is read as a number. Refused: a list of the pointers sorted by offset, which takes square time for those written from the end, and forgets what is left of one.
- **An address is compared with nothing, 0 too**, and ends the value, as the run knows none. Refused: "no zero" as an answer, by which one comparison of all has one.
- **A run has one thread: `start_thread` always says that there is none to have**, so the library runs each closure where
  it is. Refused: threads in an order from a seed, as Miri runs them. Cost: no race in `unsafe` code is found.
- **A lock taken inside itself is reported where it is**, though it breaks no rule of `unsafe` code: the run would never
  end.
- **How deep a comptime value may call is a number of calls and of bytes, stated by the compiler**, so a program that
  compiles does so on every machine.

## The bodies of a dependency that is right

- **They are taken from the program that found them right, as its `Mir`, where the program reaches them**, and never by an editor's, which asks what each expression is. What a build saves by it is in [the research](../../../docs/research/2026-12-26-compiler-cache.md#with-the-bodies-of-dependencies).
- **A definition is named by its package and its place among those that the package declares**, a type, a list or a value by what it is made of, each in one row that all bodies share. A place is enough, as a proof is of the same files. Refused: its path, as rustc's metadata and Clang's
  [modules](https://clang.llvm.org/docs/PCHInternals.html) have it, which two items may share and which is looked up; a picture of the whole `Program`, which only programs with the same dependencies in the same order could take.
- **Its declarations are read from the source as before**, 7% of the build of `examples/echo`. Refused, until they are most of what is left: declarations in the entry, a second way to make each table of the program.
- **What is made of the number of a type, `T.id`, is checked by each program**, as another one numbers its types in another order. `TypeIds` notes who asks: a body, a function that a comptime value runs, a value that is named.
- **An instance of a function that reflects is kept by the package that depends on all others that it names**, its function's or that of a type among its arguments, as the key of that one is made of the files of all. One with no such package, as a function of `serial` with a type of a package that knows nothing of it, is checked by each program. So is
  one that uses an effect of another package, as the proof that has the instance does not say so of the package that has the function. Refused: kept by the package that reached it, by which two have it, or neither where a program is the first.
- **Bodies are taken only where the packages they name are declared in the same order**, as the effects a function is passed stand in the order of their declarations. The driver gives a program its packages [in one order](../driver/AGENTS.md#what-the-compiler-made), whatever is asked for, so only two of one name can be in another; then the bodies are checked. Refused: such a list in an order by names, which each comparison of two would pay for.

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
- **What the program reaches is checked first, and what is left of each dependency after it**, each after those it
  depends on. So what is made of the order, the numbers of `T.id` and the frames, is that of the program alone, whatever
  else a dependency has, and one that is known to be right need not be checked again. Refused: the bodies in the order
  declared, by which a line that no program reaches gives another executable; a dependency checked only as it is reached,
  where a mistake waits for the one who comes to it.
- **What is wrong with a dependency does not depend on the program it is in.** So the rest of one has a bound on its
  instances of its own, and a frame there has no room for what an awaited `dyn` runs, which only a program knows. Cost: a
  ring of waits through a `dyn` is told once a program reaches it.
- **Nor does what is wrong with a package that is asked for depend on what is asked for beside it.** Their frames are laid out together, and only where that fails for each alone, as what all put in force together is at least what one does. A ring that several reach is told once. An executable then has the frames of its own package laid out. Refused: each alone
  from the first, by which the frames of what they share are laid out for each. Cost: how deep instances go, and how many there are, is still held of all together, so a workspace near a limit may be told of what no member alone is.
- **A debugger is told how a type lies where the program asked**, not where the rest of a dependency did.
- **`--dump` prints the bodies in the order of their texts**, in both compilers, as they check them in different orders and
  a test compares what they print. Refused: the order declared, which a closure, a computed condition and an instance have
  no place in.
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
