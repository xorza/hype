# Compiler architecture: what other compilers do (2026-12-21)

Facts the architecture proposal cites. Each names its source; nothing here is a decision.

## Data layout

- **Zig stores tokens as `{ tag, start }` and AST nodes as `{ tag, main_token, lhs, rhs }`**, 5 and
  13 bytes, in struct-of-arrays lists; a token's end is found by lexing it again, and lists of
  children go to a side array `extra_data`. The layout replaced a tree of heap nodes in 2021
  ([pull request](https://github.com/ziglang/zig/pull/7920),
  [Hashimoto on the parser](https://mitchellh.com/zig/parser),
  [Kelley's data-oriented design talk](https://vimeo.com/649009599)).
- **Zig formats from that AST**: an ordinary comment is not a token, only a doc comment is, and
  `zig fmt` parses to the AST and renders it, reading comments from the source between tokens
  ([how `zig fmt` works](https://ziggit.dev/t/how-does-zig-fmt-work/8126)).
- **rust-analyzer addresses IR nodes by a typed index, `Idx<T>` into an `Arena<T>`**, a generic
  with no macro ([la-arena](https://docs.rs/la-arena)); rustc declares each index type with the
  `newtype_index!` macro ([rustc_index](https://doc.rust-lang.org/nightly/nightly-rustc/rustc_index/index.html)).
- **rustc hashes with Fx**, a multiply-and-rotate hash with no flooding resistance, which a
  compiler does not need ([rustc-hash](https://github.com/rust-lang/rustc-hash)), and has
  `FxIndexMap`, an [indexmap](https://docs.rs/indexmap) under that hash, for a map that is
  iterated: it iterates in insertion order, so the output does not depend on a hash
  ([FxIndexMap](https://doc.rust-lang.org/nightly/nightly-rustc/rustc_data_structures/fx/type.FxIndexMap.html));
  Zig's `ArrayHashMap` is the same structure.

## Pipeline

- **rustc lowers AST → HIR → THIR → MIR.** Type checking produces a typed tree; MIR is a
  control-flow graph of places, rvalues and terminators, and the borrow checker, the compile-time
  interpreter and code generation all read it
  ([overview](https://rustc-dev-guide.rust-lang.org/overview.html),
  [MIR](https://rustc-dev-guide.rust-lang.org/mir/index.html)).
- **The borrow checker works on the control-flow graph**: non-lexical lifetimes compute where each
  reference is live and solve region constraints from that
  ([RFC 2094](https://rust-lang.github.io/rfcs/2094-nll.html)).
- **rustc evaluates constants by interpreting MIR** over a virtual memory of allocations; a pointer
  is an allocation id and an offset, as the final address is unknown at compile time
  ([interpreter](https://rustc-dev-guide.rust-lang.org/const-eval/interpret.html)). Miri is the same
  interpreter run on whole programs, where it also finds undefined behavior in `unsafe` code
  ([Miri](https://github.com/rust-lang/miri)). A constant that a type names is kept as a tree of
  scalars instead, so two equal values are one type argument
  ([const eval](https://rustc-dev-guide.rust-lang.org/const-eval.html)).
- **Types need values and values need function bodies**, so type checking and constant evaluation
  call each other. rustc cuts the cycle with a table of queries whose providers later crates
  register as function pointers ([queries](https://rustc-dev-guide.rust-lang.org/query.html));
  rust-analyzer keeps inference, MIR lowering, the MIR interpreter, constant evaluation and layout
  in one crate, `hir-ty`
  ([source](https://github.com/rust-lang/rust-analyzer/tree/master/crates/hir-ty/src)); Zig's
  `Sema` checks types and evaluates comptime code in one pass
  ([Hashimoto on Sema](https://mitchellh.com/zig/sema)).
- **rustc marks "an error was already reported" with a zero-sized token**, `ErrorGuaranteed`, so a
  later stage neither reports it again nor forgets that it happened
  ([ErrorGuaranteed](https://rustc-dev-guide.rust-lang.org/diagnostics/error-guaranteed.html)).

## Syntax

- **Go ends a statement at a newline by a rule on the last token of the line**, applied in the
  lexer, which is why a multi-line call needs a trailing comma and `else` sits on the line of the
  closing brace ([spec](https://go.dev/ref/spec#Semicolons)).
- **A Pratt parser handles operators by binding power** in one loop
  ([matklad](https://matklad.github.io/2020/04/13/simple-but-powerful-pratt-parsing.html)), and a
  hand-written recursive-descent parser recovers from an error at statement and item boundaries so
  one run reports several
  ([matklad](https://matklad.github.io/2023/05/21/resilient-ll-parsing-tutorial.html)).
- **Zig has one grammar for types and expressions**: a type is an expression whose value is a
  type, so the parser never decides which of the two an argument is
  ([language reference](https://ziglang.org/documentation/master/)).

## Semantics

- **Effects as capabilities**: Effekt treats an effect as a capability the callee receives, and a
  closure passed as an argument may use the effects of the place it is written in without the
  callee naming them, so the language needs no effect parameters
  ([Brachthäuser, Schuster, Ostermann 2020](https://doi.org/10.1145/3428194)).
- **Linear values**: Austral checks that a value of a linear type is used exactly once on every
  path, which is the rule a must-close type needs
  ([linear types](https://austral-lang.org/linear-types)).
- **Match exhaustiveness** is decided by Maranget's usefulness algorithm, which rustc uses
  ([paper](http://moscova.inria.fr/~maranget/papers/warn/index.html),
  [rustc](https://rustc-dev-guide.rust-lang.org/pat-exhaustive-checking.html)).

## Backends without LLVM

- **Zig's own x86-64 backend is its default for debug builds**; its aarch64 backend was not yet,
  as of 2025 ([devlog](https://ziglang.org/devlog/2025/),
  [Hashimoto](https://mitchellh.com/writing/zig-builds-getting-faster)). One Zig contributor
  reported building the Zig compiler in 15 s with the own backend against 84 s with LLVM, on a
  laptop, an informal figure
  ([comment](https://www.reddit.com/r/Zig/comments/1lb2vq8/trying_zigs_selfhosted_x86_backend_on_apple/)).
- **QBE is a small SSA backend whose stated goal is "70% of the performance of industrial
  optimizing compilers in 10% of the code"** ([QBE](https://c9x.me/compile/)).
- **Go's compiler has its own SSA backend and its own linker**, no system linker for pure Go
  ([compiler README](https://github.com/golang/go/blob/master/src/cmd/compile/README.md)).
- **A compiler grown one small language at a time, each compiled to native code and tested**,
  is Ghuloum's method ([paper](http://scheme2006.cs.uchicago.edu/11-ghuloum.pdf)).

## Platforms

- **Linux keeps its system calls stable, macOS does not**: Go calls the kernel directly on Linux
  and goes through `libSystem` on macOS from Go 1.12, as raw system calls "are not a supported
  ABI on Darwin"
  ([commit](https://go.googlesource.com/sys/+/45d26eb94bf33c7922ce3a86c8e5428d9d5193b1)).
- **macOS on Apple silicon runs native arm64 code only with a signature**; an ad-hoc one made by
  the linker is enough
  ([Apple platform security](https://support.apple.com/guide/security/secebb113be1/web)).
- **GitHub hosts arm64 Linux runners free for public repositories**, `ubuntu-24.04-arm`, generally
  available since August 2025
  ([changelog](https://github.blog/changelog/2025-08-07-arm64-hosted-runners-for-public-repositories-are-now-generally-available/)).

## Tests

- **rustc's UI tests are source files with their expected compiler output beside them**, rewritten
  by `--bless` ([UI tests](https://rustc-dev-guide.rust-lang.org/tests/ui.html)).
- **rust-analyzer's parser tests are one test over a directory of source files**, each with its
  expected tree beside it, rewritten when `UPDATE_EXPECT` is set
  ([expect-test](https://github.com/rust-analyzer/expect-test),
  [matklad on testing](https://matklad.github.io/2021/05/31/how-to-test.html)).
- **A library that takes bytes and returns bytes, with the I/O in its caller**, is the sans-I/O
  shape ([sans-io](https://sans-io.readthedocs.io/)).
