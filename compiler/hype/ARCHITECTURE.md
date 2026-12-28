# Architecture

What no single file shows: the forms a program goes through, who owns what, and the order the work
flows in. The packages are in [`AGENTS.md`](AGENTS.md); a package's own
decisions are in its `AGENTS.md`, beside its code.

## The pipeline

```text
text ─lex→ Tokens ─parse→ Ast ─collect, resolve, check→ Hir ─lower→ Mir ─┬→ interpreter (comptime)
                                                                         ├→ borrow check
                                                                         └→ SSA form ─optimize→ machine code ─link→ executable
```

- **`Tokens` and `Ast`** are what was written, a file at a time, from its text alone.
- **`Hir`** is one body as a typed tree: every name resolved, every method and overloaded operator a
  call of a known function, every `comptime for` unrolled. It lives from the check of the body to its
  lowering.
- **`Mir`** is one body as a graph of blocks over places and operands, where moves, drops, `defer` and
  `?` are explicit. It is the one definition of what a program does.
- **The form of [`ir`](ir/AGENTS.md)** is one instance in SSA, made of its `Mir` for the backend alone.
- **`Object`** is machine code and data with the places an address goes, and the linker makes the
  executable's bytes of it.

As rustc's AST, THIR and MIR
([Overview of the compiler](https://rustc-dev-guide.rust-lang.org/overview.html)).

## Who owns what

```text
main                                       driver
└─ Session: one program of a run of `hype`
   └─ Program                              sema
      ├─ Sources: files, their trees, packages, modules
      ├─ Defs: definitions and `impl` blocks, with what each declares: parameters, bounds, signature
      ├─ Members, Adts, Traits: what is found by a name in a type, what types are made of, what traits state
      ├─ Types, and the interners of names, values and instances
      ├─ Solver, Comptimes, Frames: what is found on demand and kept
      ├─ the Mir of each function and of each instance that runs
      └─ Told: every error beyond syntax

Checker (one body)                         borrows &mut Program, owns the body's Hir
Machine (one comptime value)               borrows &Program, owns its memory and its frames
Compiler (one executable)                  borrows &Program, owns the Object it writes
```

Nothing is shared. A reference from one row to another is an id into a table `Program` owns, and no
table removes a row, so no id goes stale. What a comptime value computed is copied into `Program` and
its `Machine` dropped.

## The order of the work

```text
check            Session.load       reads each package asked for, its workspace's file, then each dependency
                 drive.check        items and imports, then the bodies of what is asked for: Hir, Mir,
                                    moves, borrows, drops; every instance that the program reaches;
                                    then as much of the rest of each dependency, a package at a time
                 Session.report     every error, by file and position
build            … with no error: each instance through `ir` and `codegen` on several threads, one link,
                 the debug file and the executable written
run, test        … and the executable started
```

After `check`, nothing changes the program: the backend reads it through a `&Program`. A comptime
value turns the order into a recursion: checking a type may run a function, which is checked, lowered and
interpreted first. That is why `sema` is one package.

## Decisions

- **Every form is flat tables addressed by 32-bit ids**: a node is a row, a child an id, a list of
  children a run in a side array, as in Zig's compiler. Refused: a tree of boxes, and an arena, whose
  references each need a lifetime.
- **`Program` is one owner with parts, and a pass borrows all of it.** `&mut Program` says that a call may add types,
  `&Program` that a thread may read. As rustc's [`tcx`](https://rustc-dev-guide.rust-lang.org/ty.html) and Zig's
  [`Zcu`](https://github.com/ziglang/zig/blob/master/src/Zcu.zig). A fact stands with what writes it, however many read it.
  Refused: a result owned by each pass and handed on, as none is whole before the next pass starts; rustc's tables that
  are written behind a shared reference, by which no signature says what a call may add.
- **The files of a program are read, then parsed by several threads, then declared in one order by one.** So the number of
  a name, and with it the order of what prints, does not depend on which thread was faster. Refused: names interned by
  the threads.
- **The bodies are checked by one thread**, some [3 s for the compiler itself](../../docs/research/2026-12-28-check-on-threads.md), and a dependency that is kept is not checked again. The user's choice. Refused: a layer of tables for each body over a program that nobody changes, put in one after another and
  checked again where two computed the same, as [Block-STM](https://arxiv.org/abs/2203.06871) runs transactions, at most 5.7 times as fast on 8 threads. It takes `unsafe`, as no struct can keep a `&mut` to what holds a borrow, some 40 tables with two parts, and what it misses is wrong quietly; rustc had
  [an interner of each inference](https://rust-lang.github.io/compiler-team/minutes/design-meeting/2019-06-21-the-gcx-tcx-transition) over that of the program, and removed it. Refused too: tables behind locks, as [rustc](https://rustc-dev-guide.rust-lang.org/parallel-rustc.html) has, by which numbers follow the
  faster thread; only moves and borrows on threads, at most 1.36 times as fast; a thread for each package, at most 1.2.
- **Both engines read one `Mir`**, so the order of drops and of `defer` is decided once. Refused: an
  interpreter over `Hir`, a second implementation of those rules beside the lowering.
- **The interpreter is no way to run a program**: comptime needs it, and it checks `unsafe` code there as
  [Miri](https://github.com/rust-lang/miri) does. The [bootstrap's](../c/AGENTS.md), which reads the same `Mir`, runs
  whole programs, and is what both backends are tested against.
- **A test runs as what ships**: the backend's code and never the interpreter. What an executable of tests
  starts at is a body the check makes, as it does for a `main` that returns a `Result`: it asks the
  library's `is_test` for each test in turn, so the library reads the arguments and no backend knows of
  tests. The check makes it whichever command runs, as nothing changes a program after it.
  Refused: a check told which command it is for.
- **Work is driven by demand, one definition at a time, with no query framework**: each result is
  pending, running or done, and asking for a running one is the cycle error. Refused: a fixed order of
  passes, which cannot exist where a type names a comptime value; memoizing queries as rustc's and
  salsa's, whose wrong hits [turned incremental builds off](https://blog.rust-lang.org/2021/05/10/Rust-1.52.1/) once. What is kept from one run to the next is
  [of whole packages, programs and tests](driver/AGENTS.md#what-the-compiler-made).
- **A stage hands `Reported` to the next and no error**: a token that the error is told already, so
  none is told twice or dropped, as rustc's
  [`ErrorGuaranteed`](https://rustc-dev-guide.rust-lang.org/diagnostics/error-guaranteed.html). Only what tells of an error
  makes one, and what asks the program whether one is told, so a result left out with nothing said stops the compiler.
- **Every recursion, table and run has a stated bound**, a constant beside the code it limits: past
  what written code reaches, and low enough that meeting it is an error message and no hang.
