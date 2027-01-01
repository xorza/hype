# sema

Decisions of the checker, the lowering, the borrow checker and the interpreter. The language is [`DESIGN.md`](../../../docs/DESIGN.md)'s.

## The package

- **One package, as its parts call each other**: checking a type may evaluate a comptime value, which lowers and interprets a function, which checks its types. As rust-analyzer's [`hir-ty`](https://github.com/rust-lang/rust-analyzer/tree/master/crates/hir-ty).
- **The check finds every instance, not the backend**: a function that reflects is checked for each, so making one can fail, and `drive.check` must say so.
- **The modules stand in an order**, each using those before it: `value`, `program` (the tables), `types` (what is asked of types), `hir`, `mir`, `borrowck`, `machine`, `resolve`, `check`, `drive` (what runs the passes, and in which order) and `code`. A few uses go up, as a value is computed when a type names it, and the tables hold what later modules make; `layers.rs` of the [harness](../../../tests/harness/AGENTS.md) lists each and refuses another.

## Checking

- **A program with a syntax error is checked no further**, as Go's compiler does: an error in a recovered tree may be the recovery's alone.
  - Cost: that round shows no other error.
- **One mistake, one error**: what does not fit has the error type from then on, which fits everywhere.
- **Errors are told in the order of the text**, of two at one place an error before a warning, and then by what they say, so neither compiler's list hangs on what it looks at first.
- **A closure that a `let` binds is called through its table**, as a `&fn` to it is, so there is one way into a closure. [`ir`](../ir/AGENTS.md) calls it straight where the table is known.
- **`?`, `else`, `catch`, `fail` and `for` are made of other `Hir`**, so no later stage knows them.
- **How a function gives an `Option` or a `Result` is known before its body is read**, by what it is written to return, so each `return` and the end of the body is read as one or the other at once, `Expect.Value` and `Expect.End`. Each branch there takes the place of the whole, so one that ends in `f()?` hands over what `f` gave while the next wraps a value.
  - A place that is no copy is taken apart by its `?` all the same, unless it is written `.move()?`, as a `?` of it says nothing of a move.
- **The body of a test gives a status**, a `u8` that no source writes: 0 at its end and at a `return`, and 1 where an error leaves it, once `test_failed` told of it. So what the test holds ends as in any function.
  - Refused: a `test_failed` that ends the process, as `panic` does, by which a test that fails leaves its folder behind.
- **What of a number is written in Hype is in blocks of `core` for a group of them**, `@lang(number)`, `@lang(integer)` or `@lang(float) impl<T: …> T`, so such a function needs no change of a compiler. A parameter that is bounded by the trait of a group has the functions of its blocks. What a processor does with one, `wrapping_add` or `sqrt`, is an `@intrinsic` there, so it has a signature and a doc comment as the rest.
  - A body of every float parts them by `comptime if T.name`.
- **What needs a type that nothing states yet is an error where it asks**: whether a value is copied, whether it is must-close, how a closure is given what it captured. Every name has its type where it is declared, so one statement alone can leave a type open.
  - A name of no known type keeps its variable open to the body's end, so its error shows what a later line would have made of it. What is made of that name says nothing more.
  - Two types stay to be compared at the body's end where an associated type stands in one, as `T.Out == u8` before `T` is known: neither answers for the other until then.
- **Two impls are apart where their headers do not unify, or where a bound of one never holds of what both fit**, as [`types/never.hype`](src/types/never.hype) finds for the check and for the search alike, so solving finds one impl or none. It is why `?` calls `From` only where the two errors differ: Rust's `impl<T> From<T> for T` has no bound, and would overlap every impl for a type with a parameter.
- **A trait's `dyn` is judged before any value is computed**, with the signature of every function of every trait read: a value may make a table, whose slots are counted from them.
  - Refused: to read them on demand, which the reading of a signature that names the `dyn` waits on itself.
- **`Send` and `Sync` are found by the solver from what a type holds**, a type that holds itself taken as so until something in it is not, as rustc's [auto traits](https://rustc-dev-guide.rust-lang.org/traits/resolution.html). An impl for a struct says all there is for it. An error names the type in the way and each field that leads to it.
- **A derived struct whose argument is open is not `Send`**, with the reason, as what it holds is not known.
  - Refused: to ask each instance again, by which a generic function passes its check and fails where it is called.
- **Facts are kept with a type as it is interned**, as rustc's [`TypeFlags`](https://github.com/rust-lang/rust/blob/master/compiler/rustc_type_ir/src/flags.rs).
- **A type of an instance has a bound on its nodes, beside the one on nesting**, as rustc's [`type_length_limit`](https://doc.rust-lang.org/reference/attributes/limits.html#the-type_length_limit-attribute).
  - Refused: the nesting alone, which a type that doubles meets after 2^128 nodes.
- **What a derived struct may hold is told from its declaration**, every branch counted, so it is known before any condition is computed. It may say more than one type holds, never less. The type stays `Columns<Player>`: refused, a new type for each as Zig's [`@Type`](https://ziglang.org/documentation/0.14.1/#Type) makes, which no impl of the generic one fits.
- **A `fn` type that a declaration writes keeps what was written, and is settled once every struct is read**: which structs hold a reference says what its result depends on, and a header, a bound or a field may write one before. `types/open_fns.hype` then puts the settled type in every table that holds one, and one it leaves out panics where its sources are asked for.
  - Refused: the fields read before the headers, which moves the question to a `fn` in a field.
- **A type read before a comptime value may be computed holds the value's name**, which each reader of the declaration puts the value in place of: what a value's body computes may name any type and call any impl. What every struct is asked before that, which holds a reference and which must be closed, no length changes.
- **A `comptime if` keeps the branches it does not choose until the body is checked**: the body is lowered with all of them, as if any could run, for its moves and its borrows, and once more with the chosen one, for its `Mir`.
  - Cost: a body with a branch not chosen is lowered twice.

## Layouts

- **Fields lie from the largest alignment to the smallest, those of one alignment in the order written**, a struct's, a tuple's, a variant's and what a closure captures, as rustc [sorts](https://github.com/rust-lang/rust/blob/master/compiler/rustc_abi/src/layout.rs) them: a type is a multiple of its alignment long, so nothing is between two fields. A struct marked `@layout(c)` keeps the order written. Offsets are asked for by a field's position as written, so nothing else knows of the order.
- **A tag of its own lies after the largest payload**, where the padding is: `{ A(x: u64, y: u8), B }` takes 16 bytes, and 24 with the tag before.
- **An enum's tag is hidden in its payload where every variant but one takes no bytes**, and that one holds a scalar with a number it never is for each of the others, as rustc's [niches](https://doc.rust-lang.org/nightly/nightly-rustc/rustc_abi/enum.TagEncoding.html). Of several such scalars the one with the most numbers has it, and what is left is there for an enum around.
  - Refused: a tag hidden where two variants have fields.
- **A closure and an `UnsafeCell` have no such number**: one that waits writes over what it captured, and another thread may write what an `UnsafeCell` holds while the tag is read.
  - Cost: an `Option` of one keeps a tag of its own.
- **An enum that is one address, or 0, is held as an address**, by which an external function is passed an `Option<*T>` as C passes a pointer that may be null.
- **Which numbers are which variants is `Spare` and `HiddenTag`, and all that reads or writes a tag asks them**: the interpreter, the constants and the backend.

## Mir

- **A check that can panic is part of its operation**, an index's aside: no edge leaves for the panic, as nothing runs after one. An index is a block's end, as the place it reaches is read by many.
- **A body's moves, drops and borrows are checked before it is done**, so comptime runs no body with anything wrong.
- **Borrows are checked by RFC 2094**, on the `Mir` as lowered, before its drops are decided.
  - Refused: [Polonius](https://github.com/rust-lang/polonius), more precise and more to build than "as in Rust" asks.
- **A use of a place says how deep it goes, one of three, and what ends a value asks a question of its own**, as rustc's [`AccessDepth` and `PlaceConflictBias`](https://github.com/rust-lang/rust/blob/master/compiler/rustc_borrowck/src/places_conflict.rs).
- **A contract is a list of `Stated`, made by one function for both sides**, `state_contract`: a call makes each a constraint, and a body walks the list from each region of its signature. The body's list never goes to its constraints, by which it would prove itself right.
- **What a caller takes of a result is what the body is held to.** An exact region of a parameter given by value is the result's own, both ways, but for two references of different types, which are never the same one.
- **A type parameter in scope has one region, of what a value of it refers to**, which the body does not see: where a `dyn` or a `fn` hides the value, and where a call takes a reference out of it. What it reaches of the signature is held to the signature that a caller knows, an impl's to its trait's. Rust has no such check, as a `Box<dyn Trait>` there is [`'static`](https://doc.rust-lang.org/reference/lifetime-elision.html#default-trait-object-lifetimes) unless it says less.
- **How a closure ties what it captured, what it is given for a type parameter and what it gives is told by its body**, which is checked first, to where it is taken as a `fn`, as rustc's [closure requirements](https://rustc-dev-guide.rust-lang.org/borrow-check/region-inference/closure-constraints.html) are.
- **What is matched is held by a loan of a kind of its own, `Borrow.Matched`**, while a later value or a guard runs: no reference that leads to it may be assigned, and another field beside it may. rustc keeps the same with [fake borrows](https://github.com/rust-lang/rust/blob/master/compiler/rustc_mir_build/src/builder/matches/util.rs), one of each prefix, as a `&` of `*r` does not keep `r` from being assigned.
- **An index that runs code is checked again and lends nothing**, by a second comparison there alone.
  - Refused: a loan of what is indexed while the index runs, as [rustc](https://github.com/rust-lang/rust/blob/master/compiler/rustc_mir_build/src/builder/expr/as_place.rs) has it, which refuses `self.rows[1][self.step()]`.
- **An intrinsic that reads through a value given away moves it first**, as of `text.move().len()`.
- **What is lent as a `dyn` or a `fn` is no data of the program**: the body makes the value and its table.
- **An assignment writes its place once, when each scope in its value has ended**: what one statement or call writes goes straight there, and any other value is made in a local first, as rustc's [`stmt_expr`](https://github.com/rust-lang/rust/blob/master/compiler/rustc_mir_build/src/builder/expr/stmt.rs) makes each. So is one that reads through a loan made in the body, `x = *r` and `x = f(&x)`: the loan may be of the place, and is done with before the write.
- **An array of equal values is one value, `Repeat`**, as rustc's [`Rvalue::Repeat`](https://doc.rust-lang.org/nightly/nightly-rustc/rustc_middle/mir/enum.Rvalue.html), which a backend writes once and copies after itself, twice as much each time.
- **The ways out of a body share what they end**, as in rustc's [drop tree](https://github.com/rust-lang/rust/blob/main/compiler/rustc_mir_build/src/builder/scope.rs). Each `return` and `?` is lowered with all that it ends, and once the drops of a body are decided one block stands for all that do the same, by `mir/ways_out.hype`. A drop is a block of its own for that, as what comes before it is the way out's alone, and is the end of its block again where no other shares it. It is a step of its own that every body takes, so what the two compilers write does not hang on which of them finds something to drop. Without it a function grows by its ways out times what it holds: the compiler's code was [23% larger](../../../docs/research/2026-12-31-failed-allocations.md).
  - Refused: a tree made while lowering, as rustc's. An error of a move or a loan is told of the way out that has it, and two ways out that end different values would need a flag.
  - Cost: where several ways out end a value by one block, a debugger shows the end of the body and not the `return` it came from.
- **A drop is written out as calls once the types are known.**
- **An instance has a `Mir` of its own, its arguments put in once.**
- **What is passed for an effect is copied freely and is no loan**, held as long as a `&` would be, so a closure and the function it is passed to may use one effect. This is sound as every operation takes `&Self`.
- **That a `with` answers only for what is made under it is told by regions**, in `borrowck/withs.hype`, once they are solved. A value goes there through no local whose type holds nothing that may ask the effect. A closure is checked before the function it is written in, which then answers for what the closure captured or is given.
- **A `match` is lowered one arm after another.**
  - Cost: a tag is read again for each arm that tests it, where rustc's decision tree reads it once.
- **A text in a pattern is found equal by a call of `Eq.eq`**, as `==` finds it and as rustc lowers it.

## The interpreter

- **What a comptime value may keep is asked of the value and not of its type**: `None` of an `Option<&Atomic<i32>>` is kept, as in [Rust](https://doc.rust-lang.org/reference/const_eval.html), which refuses a borrow of what may change behind a `&` and no `None`.
- **It is comptime's alone, reads the program and never changes it, and returns where it needs the outside**, which ends the value: `Outcome.Extern`.
- **A comptime value checks and makes all it will run before it runs**, so no run stops to ask for a body.
- **A pointer is an allocation, its life and an offset, and has no address**, so a run's answer does not hang on where a value lands.
- **The locals of the calls that run are slots of one buffer, and each block of the heap has its own.** A pointer names a slot and an offset, held to the slot's end, so a use after a free, a second free and a read past an end are caught where they happen.
- **What a byte is stands beside it: never written, of a number, or which byte of a pointer**, whose word is an identity of what it points into and an offset. So a copy carries a part of a pointer as one, as rustc's [provenance](https://github.com/rust-lang/rust/blob/master/compiler/rustc_middle/src/mir/interpret/allocation/provenance_map.rs) does of each byte, and none is read as a number.
- **An address is compared with nothing, 0 too**, and ends the value, as the run knows none.
- **A run has one thread: `start_thread` always says that there is none to have**, so the library runs each closure where it is.
  - Cost: no race in `unsafe` code is found.
- **A lock taken inside itself is reported where it is**, though it breaks no rule of `unsafe` code: the run would never end.
- **How deep a comptime value may call is a number of calls and of bytes, stated by the compiler**, so a program that compiles does so on every machine.

## Functions for the GPU

- **The body of a generic `gpu fn` is checked once for what is wrong with it, and again for each instance that a shader names**, as a function that reflects is, so the writer meets no parameter, no trait and no associated type.
  - Refused: types put in as the writer reads. It would have to pick the impl of each call, which only the check does.
- **A shader that is named is reached as a function whose address is taken**, and its value is that of its root and of what is to be set, whatever is expected of it. The build writes its words between the check and the backend, so a `comptime` value that comes to one is an error: zeros in their place would be a quiet wrong answer.
- **What is the same for all threads is found from a summary of each function**, read once, and for a name from all that it is given.
  - Refused: what a name holds from each assignment on, as WGSL has it, and to read it from an instruction's text, which the compiler in C does not know.
- **A stage is a marker of the library**, a struct that is a `@lang` item, so its numbers are computed and told of as those of any other.
  - Refused: markers of the language's own, in lower case, as [WGSL](https://www.w3.org/TR/WGSL/#entry-points) has them, each with a reading and errors of its own in both compilers.
- **A corner's place is any struct `Vec4` of four `f32`**, found by its fields, as no type of `hype.linear` is known here.

## The bodies of a dependency that is right

- **They are taken from the program that found them right, as its `Mir`, where the program reaches them**, and never by an editor's, which asks what each expression is. What a build saves by it is in [the research](../../../docs/research/2026-12-26-compiler-cache.md#with-the-bodies-of-dependencies).
- **A definition is named by its package and its place among those that the package declares**, a type, a list or a value by what it is made of, each in one row that all bodies share. A place is enough, as a proof is of the same files.
- **Its declarations are read from the source as before**, 7% of the build of `examples/echo`. Refused, until they are most of what is left: declarations in the entry, a second way to make each table of the program.
- **What is made of the number of a type, `T.id`, is checked by each program**, as another one numbers its types in another order. `TypeIds` notes who asks: a body, a function that a comptime value runs, a value that is named.
- **An instance of a function that reflects is kept by the package that depends on all others that it names**, its function's or that of a type among its arguments, as the key of that one is made of the files of all. One with no such package, as a function of `serial` with a type of a package that knows nothing of it, is checked by each program. So is one that uses an effect of another package, as the proof that has the instance does not say so of the package that has the function.
  - Refused: kept by the package that reached it, by which two have it, or neither where a program is the first.
- **Bodies are taken only where the packages they name are declared in the same order**, as the effects a function is passed stand in the order of their declarations. The driver gives a program its packages [in one order](../driver/AGENTS.md#what-the-compiler-made), whatever is asked for, so only two of one name can be in another; then the bodies are checked.

## The check, for an editor

- **What each name stands for is written down where it is resolved**, in every file of an editor's program, with the type of each binding and field. Hover, definitions, references and colors read this record. A check of the compiler takes as long with it as without.
- **The `Hir` of each body with nothing wrong stays, for an editor alone**: it is what tells how often a value is evaluated, and in which order, for code that is written at another place. It costs 40 MB at 65,000 lines and no time that shows.
- **A file with a syntax error is checked, for an editor alone**: what holds the error reports the syntax error and no other, and still gives its types; every other item is checked in full. `hype check` goes on to stop there.
- **An item that cannot be read is left out of its list, for an editor alone**, so a stage meets an `Error` node only where a node has to be.
- **What a syntax error may be the reason of is not told**: anything else in the innermost item that holds it, a name nothing is found under where such an item has it, and what a function with a wrong head takes. Where the braces of a file do not pair up, the whole file is such an item. rustc keeps [`ErrorGuaranteed`](https://rustc-dev-guide.rust-lang.org/diagnostics/error-guaranteed.html) for the same end.
  - Refused: every error, of which one cut brace gave 48 that were none.
- **What the program reaches is checked first, and what is left of each dependency after it**, each after those it depends on. So what is made of the order, the numbers of `T.id` and the frames, is that of the program alone, whatever else a dependency has, and one that is known to be right need not be checked again.
- **What is wrong with a dependency does not depend on the program it is in.** So the rest of one has a bound on its instances of its own, and a frame there has no room for what an awaited `dyn` runs, which only a program knows.
  - Cost: a ring of waits through a `dyn` is told once a program reaches it.
- **Nor does what is wrong with a package that is asked for depend on what is asked for beside it.** Their frames are laid out together, and only where that fails for each alone, as what all put in force together is at least what one does. A ring that several reach is told once. An executable then has the frames of its own package laid out.
  - Cost: how deep instances go, and how many there are, is still held of all together, so a workspace near a limit may be told of what no member alone is.
- **A debugger is told how a type lies where the program asked**, not where the rest of a dependency did.
- **`--dump` prints the bodies in the order of their texts**, in both compilers, as they check them in different orders and a test compares what they print.
- **The check can stop before each body, each reflecting default and each instance**, and goes on from there.
- **What may be written is found where the check would report the name as unknown**: there it says what it knows of the place, a value's type, a module or the names in scope.

## A function that waits

- **A task is a state machine with no stack.**
  - Cost: a pass over `Mir` every later feature goes through, and a recursive `async fn` that is boxed by hand.
- **Its frame is laid out from the `Mir` of each instance, once every instance is found**, callees first: the checks, the borrow check and the drops see an ordinary body.
  - Refused: a layout in `ir` after the optimizer, as LLVM's, whose frames are smaller, but `size_of` a closure then depends on what was optimized.
- **A frame holds the parameters, the result, what lives across an `await`, and the frame of the callee that runs.** Two that never live at one `await` share their room, and a value moved out is not alive. A large argument that leaves its place is lent where it lies, as a plain call has it, so no frame holds it twice, which Rust's [do](https://github.com/rust-lang/rust/issues/62958).
- **An `async` closure is its captures, then the room of its run**, which reads them through a pointer.
- **An awaited operation under `dyn` has the room of the largest implementation the program reaches**, taken from the tables.
- **A `comptime` value measures no `async` closure**, as a body it runs is made before all are known.
