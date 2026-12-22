# Architecture

What no single file shows: the forms a program goes through, who owns what, and the order the work
flows in. The crates and the edges between them are in [`AGENTS.md`](AGENTS.md); a crate's own
decisions are in its `AGENTS.md`, beside its code.

## The pipeline

```text
text ─lex→ Tokens ─parse→ Ast ─collect, resolve, check→ Hir ─lower→ Mir ─┬→ interpreter (comptime, `hype interpret`)
                                                                         ├→ borrow check
                                                                         └→ machine code ─link→ executable
```

- **`Tokens` and `Ast`** are what was written, a file at a time, from its text alone.
- **`Hir`** is one body as a typed tree: every name resolved, every method and overloaded operator a
  call of a known function, every `comptime for` unrolled. It lives from the check of the body to its
  lowering.
- **`Mir`** is one body as a graph of blocks over places and operands, where moves, drops, `defer` and
  `?` are explicit. It is the one definition of what a program does.
- **`Object`** is machine code and data with the places an address goes, and the linker makes the
  executable's bytes of it.

As rustc's AST, THIR and MIR
([Overview of the compiler](https://rustc-dev-guide.rust-lang.org/overview.html)).

## Who owns what

```text
main                                       hype_driver
└─ Session: one run of `hype`
   └─ Program                              hype_sema
      ├─ files, their trees, packages, modules, definitions
      ├─ interners: names, types, values, instances
      ├─ what is found on demand: signatures, bodies, layouts, comptime values
      ├─ the Mir of each function and of each instance that runs
      └─ every error beyond syntax

Checker (one body)                         borrows &mut Program, owns the body's Hir
Machine (one comptime value, or one `hype interpret`)
                                           borrows &Program, owns its memory and its frames
Compiler (one executable)                  borrows &Program, owns the Object it writes
```

Nothing is shared. A reference from one row to another is an id into a table `Program` owns, and no
table removes a row, so no id goes stale. What a comptime value computed is copied into `Program` and
its `Machine` dropped.

## The order of the work

```text
hype check       Session::load      reads each package asked for, its workspace's file, then each dependency
                 Program::check     items and imports, then each body on demand: Hir, Mir, moves,
                                    borrows, drops; then every instance the program reaches
                 Session::report    every error, by file and position
hype interpret   … with no error: Machine runs `main`; at each external call it returns, the driver
                 answers and resumes it
hype build       … with no error: hype_codegen::compile, Object::link, one write
hype run         … then runs the executable
hype test        … of the tests in place of `main`, then runs it once a test
hype fmt         reads the files of the packages asked for, parses each alone, and writes those hype_fmt changes
```

After `check`, nothing changes the program: the interpreter and the backend read it through a
`&Program`. A comptime value turns the order into a recursion: checking a type may run a function,
which is checked, lowered and interpreted first. That is why `hype_sema` is one crate.

## Decisions

- **Every form is flat tables addressed by 32-bit ids**: a node is a row, a child an id, a list of
  children a run in a side array, as in Zig's compiler. It ports to Hype as written, where a stored
  reference needs a lifetime. Refused: a tree of boxes, `Rc`, and an arena with its lifetimes.
- **Both engines read one `Mir`**, so the order of drops and of `defer` is decided once. Refused: an
  interpreter over `Hir`, a second implementation of those rules beside the lowering.
- **The compiler in Rust stays the simple one**: its backend is the one pass of `hype_codegen`, and what makes
  the compiler itself faster is taken where it is basic and leaves the code as plain to read and to port. SSA, a
  register allocator and inlining are the compiler in Hype's alone, a stage after `Mir` that this one lacks.
  Refused: optimizing here first, work that is thrown away or kept twice.
- **The interpreter stays beside the backend**: comptime needs it, it is what a backend is tested
  against, and it checks `unsafe` code as [Miri](https://github.com/rust-lang/miri) does.
- **`hype test` runs what ships**: the backend's code and never the interpreter. What its executable
  starts at is a body the check makes, as it does for a `main` that returns a `Result`: it asks the
  library's `is_test` for each test in turn, so the library reads the arguments and no backend knows of
  tests. The check makes it whichever command runs, as nothing changes a program after it. Refused: a
  check told which command it is for.
- **Work is driven by demand, one definition at a time, with no query framework**: each result is
  pending, running or done, and asking for a running one is the cycle error. Refused: a fixed order of
  passes, which cannot exist where a type names a comptime value; memoizing queries as rustc's and
  salsa's, built for incremental rebuilds this compiler does not do.
- **A stage hands `Reported` to the next and no error**: a token that the error is told already, so
  none is told twice or dropped, as rustc's
  [`ErrorGuaranteed`](https://rustc-dev-guide.rust-lang.org/diagnostics/error-guaranteed.html).
- **Every recursion, table and run has a stated bound**, a constant beside the code it limits: past
  what written code reaches, and low enough that meeting it is an error message and no hang.
