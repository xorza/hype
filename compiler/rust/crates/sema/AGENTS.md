# sema

Decisions of the checker, the lowering, the borrow checker and the interpreter. The order of the modules
is in `src/lib.rs`, the language in `DESIGN.md`.

## The crate

- **One crate, as its parts call each other**: checking a type may evaluate a comptime value, which
  lowers and interprets a function, which checks its types. As rust-analyzer's
  [`hir-ty`](https://github.com/rust-lang/rust-analyzer/tree/master/crates/hir-ty). Refused: a crate a
  pass with the calls turned round through a trait or a table of functions, dynamic dispatch to split
  what is one recursion.
- **`Program::check` finds every instance, not the backend**: a function that reflects is checked for
  each, so making one can fail, and `check` must say so.

## Checking

- **A program with a syntax error is checked no further**, as Go's compiler does: an error in a recovered
  tree may be the recovery's alone. Refused: checking such trees, which an editor needs and a compiler
  run from a terminal does not. Cost: that round shows no other error.
- **One mistake, one error**: what does not fit has the error type from then on, which fits everywhere.
- **A closure that a `let` binds is called through its table**, as a `&fn` to it is, so there is one way into a
  closure. The compiler in Hype calls it straight where the table is known.
- **`?`, `else`, `catch`, `fail` and `for` are made of other `Hir`**, so no later stage knows
  them. Refused: a node for each, which every later stage would learn.
- **What a number has, `wrapping_add` or `sqrt`, the checker gives**, as an operator of the `Hir`. Refused: functions of
  `core`, as an `impl` block names one type and there are 130 integer types; a trait of the integers with an intrinsic
  behind each, two ways to say what one operator does.
- **What of a number is written in Hype is one block of `core`, `@lang(integer) impl[T: …] T`**, for every integer, and a block of each float type,
  so such a function needs no change of a compiler. Refused: each as an operation of both compilers, as `count_ones`, whose bodies would be
  written twice; a block for each of the 130 types; a trait for integers, which each file would bring in by `use`, as
  [`num`](https://docs.rs/num-traits) has it in Rust.
- **A float's functions are computed here from whole numbers**, as `core` in Rust has none of them, and a test holds them to
  the standard library's on edges and on a fixed run of numbers. The compiler in Hype has the functions themselves.
- **Whether a returned value is wrapped is asked before it is held to the return type**, by a check that
  binds nothing. Refused: holding it first, whose failure has already bound a literal to the wrong
  level.
- **An answer about a type not known yet is asked again at the body's end**: that it is copied, that it
  is not must-close, that an associated type of one is the type its place states. So none rests on a guess.
- **Two impls overlap where their headers unify**, a bound never telling them apart, so solving finds one
  impl or none. It is why `for` asks for `Iterator` and then `IntoIterator`, and `?` calls `From` only
  where the two errors differ: Rust's blanket impls behind both would overlap every other impl.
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
  `Columns[Player]`: refused, a new type for each as Zig's
  [`@Type`](https://ziglang.org/documentation/0.14.1/#Type) makes, which no impl of the generic one fits.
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
- **An enum that is one address, or 0, is held as an address**, by which an external function is passed an `Option[*T]` as C
  passes a pointer that may be null.
- **Which numbers are which variants is `Spare` and `HiddenTag`, and all that reads or writes a tag asks them**: the
  interpreter, the constants and each backend.

## Mir

- **A check that can panic is part of its operation**, an index's aside: no edge leaves for the panic, as
  nothing runs after one. Refused: a branch after every operation, as rustc's `Assert`, there for the
  cleanup of an unwinding panic. An index is a block's end, as the place it reaches is read by many.
- **A body's moves, drops and borrows are checked before it is done**, so comptime runs no body with
  anything wrong. Refused: borrows in a crate that runs after `Program::check`, where comptime would run
  a body before they are checked.
- **Borrows are checked by RFC 2094**, on the `Mir` as lowered, before its drops are decided. Refused:
  [Polonius](https://github.com/rust-lang/polonius), more precise and more to build than "as in Rust"
  asks.
- **A use of a place says how deep it goes, one of three, and what ends a value asks a question of its own**, as rustc's
  [`AccessDepth` and `PlaceConflictBias`](https://github.com/rust-lang/rust/blob/master/compiler/rustc_borrowck/src/places_conflict.rs).
  Refused: a flag where two places are compared, which leaves its callers to know the side to err to.
- **An assignment writes its place once, when each scope in its value has ended**: what one statement or call writes goes straight
  there, and any other value is made in a local first, as rustc's
  [`stmt_expr`](https://github.com/rust-lang/rust/blob/master/compiler/rustc_mir_build/src/builder/expr/stmt.rs) makes each. Refused:
  a local for each, a copy more in every `x = f(y)`.
- **An array of equal values is one value, `Repeat`**, as rustc's
  [`Rvalue::Repeat`](https://doc.rust-lang.org/nightly/nightly-rustc/rustc_middle/mir/enum.Rvalue.html), which a backend writes once
  and copies after itself, twice as much each time. Refused: a loop in the `Mir`, a step of the interpreter for each byte.
- **A drop is written out as calls once the types are known.** Refused: a drop that the interpreter and
  the backend each walk, two engines for one order.
- **An instance has a `Mir` of its own, its arguments put in once.** Refused: a generic one that each
  reader substitutes as it reads, a place to forget it.
- **What is passed for an effect is copied freely and is no loan**, held as long as a `&` would be, so a
  closure and the function it is passed to may use one effect. `borrowck/effects.rs` holds what makes
  that sound.
- **That a `with` answers only for what is made under it is told by regions**, in `borrowck/withs.rs`, once they are
  solved. A value goes there through no local whose type holds nothing that may ask the effect. A closure is checked before
  the function it is written in, which then answers for what the closure captured or is given. A body
  where `borrowck/effects.rs` found something is not checked for this, so one mistake is one error.
- **A `match` is lowered one arm after another.** Cost: a tag is read again for each arm that tests it,
  where rustc's decision tree reads it once.
- **A text in a pattern is found equal by a call of `Eq.eq`**, as `==` finds it and as rustc lowers it.
  Refused: its bytes compared one by one in the blocks, a second meaning of equal. Cost: a `match` on a text
  needs a library.

## The interpreter

- **It reads the program and never changes it, and returns where it needs the outside**:
  `Outcome::Extern`, which the caller answers and resumes. Refused: a trait of the host it calls, a
  generic over all of it or a `dyn` in its loop, for what a return value does.
- **A comptime value checks and makes all it will run before it runs**, so no run stops to ask for a body.
- **A pointer is an allocation, its life and an offset, and has no address**, so a run's answer does not
  hang on where a value lands. Refused: an address for each allocation, as Miri's
  [exposed provenance](https://doc.rust-lang.org/std/ptr/index.html#exposed-provenance), which a program
  would see.
- **Each allocation is its own buffer**, and the heap's calls make one each, so a use after a free, a
  second free and a read past an end are caught where they happen.
- **The pointers in an allocation are a `Vec` sorted by offset**, as rustc's interpreter keeps its
  [provenance](https://github.com/rust-lang/rust/blob/master/compiler/rustc_middle/src/mir/interpret/allocation/provenance_map.rs).
  Refused: a tree, as a list is pushed to at its end.
- **A run has one thread: `start_thread` always says that there is none to have**, so the library runs each closure where
  it is. Refused: threads in an order from a seed, as Miri runs them. Cost: no race in `unsafe` code is found.
- **A lock taken inside itself is reported where it is**, though it breaks no rule of
  `unsafe` code: the run would never end.
- **`interpret` recurses as deep as 8 MiB of locals hold, comptime 10 000 calls**: the first is about
  what an executable's stack takes, so a program runs in both. The two part at the edge.
