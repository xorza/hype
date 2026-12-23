# Compiler architecture: what other compilers do (2026-12-21)

Facts the compiler's and the language's decisions rest on. Each names its source; nothing here is a decision.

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
- **In rustc's interpreter every variable is an allocation of its own**: "every global variable,
  stack variable and every dynamic allocation corresponds to an `Allocation`", a pointer is "a
  pair of an `AllocId` (indicating the allocation) and an offset into the allocation", and an
  allocation keeps a mask "for keeping track of which of its bytes are initialized"
  ([interpreter](https://rustc-dev-guide.rust-lang.org/const-eval/interpret.html)).
- **Rust's `Layout` bounds a size by `isize::MAX`** after rounding up to the alignment: "`size`,
  when rounded up to the nearest multiple of `align`, must not overflow `isize`". `Layout::extend`
  gives "the record for `self` followed by `next`, including any necessary padding to ensure that
  `next` will be properly aligned, but no trailing padding", and `pad_to_align` rounds "the size
  of this layout up to a multiple of the layout's alignment"
  ([`std::alloc::Layout`](https://doc.rust-lang.org/std/alloc/struct.Layout.html)).
- **Miri answers the interpreted program's system calls itself**, in isolation from the host
  unless `-Zmiri-disable-isolation` asks for "the real system APIs"
  ([Miri](https://github.com/rust-lang/miri)).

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
- **Match exhaustiveness and unreachable arms are one question, usefulness**; rustc's algorithm
  "is inspired from the one described in" Maranget's paper
  ([paper](http://moscova.inria.fr/~maranget/papers/warn/index.html),
  [rustc_pattern_analysis](https://doc.rust-lang.org/nightly/nightly-rustc/rustc_pattern_analysis/usefulness/index.html)).
- **Effekt and Koka declare an effect by its operations**: Effekt as
  `interface fileNotFound { … }`, Koka as `effect raise { … }`
  ([Effekt: effect handlers](https://effekt-lang.org/docs/concepts/effect-handlers),
  [Koka book](https://koka-lang.github.io/koka/doc/book.html)).
- **Zig's comptime code has no side effects**: "no syscalls, no IO"
  ([Hashimoto](https://mitchellh.com/writing/zig-comptime-conditional-disable)).
- **Go's compiler does not type-check a package with a syntax error**: the function that hands
  the parsed files to the type checker begins `if base.SyntaxErrors() != 0 { base.ErrorExit() }`
  ([`checkFiles`](https://github.com/golang/go/blob/master/src/cmd/compile/internal/noder/irgen.go)).
- **In Rust a `-` before a number is an operator**: "`-1i8`, for example, is an application of the
  negation operator to the literal expression `1i8`, not a single integer literal expression",
  and the lint that refuses a literal out of its type's range makes the most negative value its
  exception ([reference: literal expressions](https://doc.rust-lang.org/reference/expressions/literal-expr.html)).
- **Rust's operators by operand type**: `-` on floats and on integers "only for signed integer
  types"; `!` is "Bitwise NOT" on an integer and "Logical NOT" on a `bool`; `& | ^` take integers
  and `bool`, `<< >>` integers
  ([reference: operator expressions](https://doc.rust-lang.org/reference/expressions/operator-expr.html)).
- **Rust's operators by what they do with an operand**: the arithmetic and bit operators call a
  trait method that takes both by value, `Add::add(self, rhs)`, while the comparisons
  "implicitly take shared borrows of their operands"; `a[b]` is `*Index::index(&a, b)`, or
  `*IndexMut::index_mut(&mut a, b)` "in a mutable place expression context"; and a compound
  assignment on a type of the program calls its own trait, as `AddAssign::add_assign(&mut a, b)`
  ([reference: operator expressions](https://doc.rust-lang.org/reference/expressions/operator-expr.html),
  [index expressions](https://doc.rust-lang.org/reference/expressions/array-expr.html#array-and-slice-indexing-expressions)).
- **C# read a compound assignment through the binary operator until version 14**: "Before C# 14,
  the compound operators can't be overloaded. Overloading the corresponding binary operator
  implicitly overloads the corresponding compound assignment operator"; version 14 lets a type
  declare one, as `public void operator +=(Fraction operand)`
  ([operator overloading](https://learn.microsoft.com/en-us/dotnet/csharp/language-reference/operators/operator-overloading)).
- **Rust's derive bounds each type parameter by the derived trait**: `#[derive(PartialEq)]` on
  `struct Foo<T>` gives `impl<T: PartialEq> PartialEq for Foo<T>`
  ([reference: derive](https://doc.rust-lang.org/reference/attributes/derive.html)).
- **Rust 2024 has every `extern` block say `unsafe`**: "Starting with the 2024 Edition, it is now
  required to include the `unsafe` keyword on an `extern` block", which "helps to emphasize that
  it is the responsibility of the author of the `extern` block to ensure that the signatures are
  correct"; an item inside may be marked `safe`, and one with no mark "defaults to unsafe"
  ([edition guide: unsafe `extern`](https://doc.rust-lang.org/edition-guide/rust-2024/unsafe-extern.html)).
  The same edition warns, and does not refuse, an unsafe operation in the body of an `unsafe fn`
  outside a block
  ([edition guide: `unsafe_op_in_unsafe_fn`](https://doc.rust-lang.org/edition-guide/rust-2024/unsafe-op-in-unsafe-fn.html)).
- **Rust's default layout promises no field order, and `#[repr(C)]` does**: of the default, "The
  only data layout guarantees made by this representation are those required for soundness" and
  "The ordering does not have to be the same as the order in which the fields are specified";
  under `repr(C)` each field is placed "in declaration order"
  ([reference: type layout](https://doc.rust-lang.org/reference/type-layout.html)).
- **Rust's `main` returns a `Termination`**: `()`, an `ExitCode`, or a `Result<T: Termination,
  E: Debug>`; "In case of a failure, `libc::EXIT_FAILURE` is returned"
  ([std: `Termination`](https://doc.rust-lang.org/std/process/trait.Termination.html)). Its
  `args` "will panic during iteration if any argument to the process is not valid Unicode"
  ([std: `args`](https://doc.rust-lang.org/std/env/fn.args.html)).
- **Rust's allocator trait has unsafe methods**: `unsafe fn alloc(&self, layout: Layout) -> *mut u8`
  and `unsafe fn dealloc(&self, ptr: *mut u8, layout: Layout)`, in an `unsafe trait`
  ([std: `GlobalAlloc`](https://doc.rust-lang.org/std/alloc/trait.GlobalAlloc.html)).
- **A conversion that may not fit, in Rust and in Swift**: Rust's `From` "must not fail" and
  `TryFrom` is for conversions "that may fail in a controlled way"
  ([std: `From`](https://doc.rust-lang.org/std/convert/trait.From.html),
  [`TryFrom`](https://doc.rust-lang.org/std/convert/trait.TryFrom.html)); Swift's `init(_:)` is
  for "when you're sure that the value passed is representable in the new type" and a runtime
  error otherwise, beside `init(exactly:)`, `init(truncatingIfNeeded:)` and `init(clamping:)`
  ([Swift: `BinaryInteger`](https://developer.apple.com/documentation/swift/binaryinteger)).
- **A private type in a public declaration is an error in C# and a warning in Rust**: "The return
  type and each of the types referenced in the formal parameter list of a method must be at
  least as accessible as the method itself"
  ([CS0050](https://learn.microsoft.com/en-us/dotnet/csharp/language-reference/compiler-messages/cs0050));
  rustc's `private_interfaces` and `private_bounds` are warnings by default
  ([rustc: lints](https://doc.rust-lang.org/rustc/lints/listing/warn-by-default.html)).
- **Swift 6 has a generic parameter copyable unless it says otherwise**: "generic parameters now
  conform to `Copyable` by default", and `T: ~Copyable` takes every type, on an extension too
  ([SE-0427](https://github.com/swiftlang/swift-evolution/blob/main/proposals/0427-noncopyable-generics.md)).
- **Arguments and variables that are not Unicode, in Rust and in Go**: Rust's `args_os` "will not
  check if the arguments to the process are valid Unicode", where `args` panics
  ([std: `args_os`](https://doc.rust-lang.org/std/env/fn.args_os.html)); `var` returns
  `VarError::NotPresent` where "The variable is not set" or its "name contains an equal sign or
  NUL", and `VarError::NotUnicode` "if the variable's value is not valid Unicode"
  ([std: `var`](https://doc.rust-lang.org/std/env/fn.var.html)). `set_var` and `remove_var` are
  `unsafe` from the 2024 edition: "It can be unsound to call std::env::set_var or
  std::env::remove_var in a multithreaded program"
  ([edition guide: newly unsafe functions](https://doc.rust-lang.org/edition-guide/rust-2024/newly-unsafe-functions.html)).
  Go's `os.Args` is a `[]string`, which checks nothing: "Args hold the command-line arguments,
  starting with the program name" ([Go: `os`](https://pkg.go.dev/os#pkg-variables)).
- **Zig refuses a name that hides another**: "Identifiers are never allowed to "hide" other
  identifiers by using the same name"
  ([Zig: shadowing](https://ziglang.org/documentation/master/#Shadowing)).
- **A Rust struct that holds itself by value is an error**: "A recursive type has infinite size
  because it doesn't have an indirection"
  ([E0072](https://doc.rust-lang.org/error_codes/E0072.html)).
- **A Rust function declared in an external block is called in `unsafe` code**: "Calling unsafe
  functions or accessing unsafe statics that are declared in external blocks is only allowed in
  an unsafe context"
  ([reference: external blocks](https://doc.rust-lang.org/reference/items/external-blocks.html)).
- **Java evaluates operands left to right, a compound assignment's left side first**: "The
  left-hand operand of a binary operator appears to be fully evaluated before any part of the
  right-hand operand is evaluated" (15.7.1), and in `a += b` "the value of the left-hand operand
  is saved and then the right-hand operand is evaluated" (15.26.2)
  ([JLS 15](https://docs.oracle.com/javase/specs/jls/se21/html/jls-15.html)). Rust runs the right
  side of a compound assignment first where both types are primitive, and notes: "This is
  unusual. Elsewhere left to right evaluation is the norm"
  ([reference](https://doc.rust-lang.org/reference/expressions/operator-expr.html#compound-assignment-expressions)).
- **Integer division truncates and the remainder follows the dividend**, in Go, "with `x / y`
  truncated towards zero", and in Rust, where "the remainder will have the same sign as the
  dividend"
  ([reference](https://doc.rust-lang.org/reference/expressions/operator-expr.html#arithmetic-and-logical-binary-operators)). Of the most negative value by `-1` Go gives the quotient `x` "(and `r = 0`) due to
  two's-complement integer overflow"
  ([Go specification](https://go.dev/ref/spec#Integer_operators)).
- **Rust counts a shift as overflowing by its count alone**: "Using `<<` or `>>` where the
  right-hand argument is greater than or equal to the number of bits in the type of the
  left-hand argument, or is negative"
  ([reference](https://doc.rust-lang.org/reference/expressions/operator-expr.html#overflow)).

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
- **Apple's arm64 convention passes a variadic argument on the stack**, where the standard one
  uses registers first: "Assign the variadic argument to the appropriate number of 8-byte stack
  slots"
  ([Apple: writing arm64 code for Apple platforms](https://developer.apple.com/documentation/xcode/writing-arm64-code-for-apple-platforms)).
  A declaration that passes every argument in a register does not call `open` with a mode.
- **Go picks a file by its name**: a file named `*_GOOS`, `*_GOARCH` or `*_GOOS_GOARCH` has an
  implicit build constraint for that system
  ([Go: build constraints](https://pkg.go.dev/cmd/go#hdr-Build_constraints)).
- **macOS on Apple silicon runs native arm64 code only with a signature**; an ad-hoc one made by
  the linker is enough
  ([Apple platform security](https://support.apple.com/guide/security/secebb113be1/web)).
- **GitHub hosts arm64 Linux runners free for public repositories**, `ubuntu-24.04-arm`, generally
  available since August 2025
  ([changelog](https://github.blog/changelog/2025-08-07-arm64-hosted-runners-for-public-repositories-are-now-generally-available/)).
  The labels of the standard arm64 Linux runners are `ubuntu-26.04-arm`, `ubuntu-24.04-arm` and
  `ubuntu-22.04-arm`
  ([runner reference](https://docs.github.com/en/actions/reference/runners/github-hosted-runners)).

- **macOS on Apple silicon starts an executable only through its loader, `dyld`, and with the
  system's library loaded.** Measured on an Apple-silicon Mac with Apple's linker, 2026-12-21:
  a program linked `-static` is killed as it starts; the linker refuses a dynamic one that
  names no library, "dynamic executables or dylibs must link with libSystem.dylib"; one that
  loads `libSystem` runs, whether it calls the library or the kernel.
- **What Apple's linker writes for such a program, read from its output with `otool -l`**: the
  header's flags `NOUNDEFS`, `DYLDLINK`, `TWOLEVEL` and `PIE`; segments laid out by 16 KiB,
  `__PAGEZERO` of 4 GiB, `__TEXT` from the file's first byte, `__DATA_CONST` with the imports'
  addresses in `__got` and the flag `SG_READ_ONLY`, `__LINKEDIT`; then `LC_DYLD_CHAINED_FIXUPS`,
  `LC_DYLD_EXPORTS_TRIE`, `LC_SYMTAB`, `LC_DYSYMTAB`, `LC_LOAD_DYLINKER`, `LC_UUID`,
  `LC_BUILD_VERSION`, `LC_SOURCE_VERSION`, `LC_MAIN`, `LC_LOAD_DYLIB`, `LC_FUNCTION_STARTS`,
  `LC_DATA_IN_CODE` and `LC_CODE_SIGNATURE`. A file without the exports, the source version,
  the function starts and the data in code loads and runs, and `codesign --verify --strict`
  takes its signature.
- **An import is bound through chained fixups**: `LC_DYLD_CHAINED_FIXUPS` names a header, for
  each segment the pages that hold a chain, and the imports with their names; each address to
  fill holds its import's position and the distance to the next
  ([`mach-o/fixup-chains.h`](https://github.com/apple-oss-distributions/dyld/blob/main/include/mach-o/fixup-chains.h)).
  Apple's linker writes them for macOS 12.0 and later, its `supportsChainedFixups`
  ([`ld.hpp`](https://github.com/apple-oss-distributions/ld64/blob/main/src/ld/ld.hpp)).
- **A linker's signature is one `CodeDirectory` in a list of blobs**: the flags `adhoc` and
  `linker-signed`, an identifier, and the SHA-256 of each 4096 bytes of the file before it, all
  numbers high byte first
  ([`cs_blobs.h`](https://github.com/apple-oss-distributions/xnu/blob/main/osfmk/kern/cs_blobs.h)).
  Go's linker writes it itself, at an offset that is a multiple of 16 and with the identifier
  `a.out`
  ([`codesign.go`](https://github.com/golang/go/blob/master/src/cmd/internal/codesign/codesign.go)).
- **Go's linker asks for no version of `libSystem`**, declares the oldest macOS it supports and
  the newest SDK it was tested with, "on advice from Apple engineers", and gives every
  executable an `LC_UUID` made of a hash: with a recent SDK version declared, "dyld refuses to
  run any binary without an LC_UUID". It marks the UUID as version 3, as LLVM's linker does
  ([`macho.go`](https://github.com/golang/go/blob/master/src/cmd/link/internal/ld/macho.go),
  [`macho_update_uuid.go`](https://github.com/golang/go/blob/master/src/cmd/link/internal/ld/macho_update_uuid.go)).
- **macOS takes its time over the first run of a file written anew.** Measured on the same
  machine: 16 copies of one small signed executable, each run once, take 1.06 s one after
  another and 0.14 s side by side; a second run of one takes 4 ms.

## Tests

- **rustc's UI tests are source files with their expected compiler output beside them**, rewritten
  by `--bless` ([UI tests](https://rustc-dev-guide.rust-lang.org/tests/ui.html)).
- **rust-analyzer's parser tests are one test over a directory of source files**, each with its
  expected tree beside it, rewritten when `UPDATE_EXPECT` is set
  ([expect-test](https://github.com/rust-analyzer/expect-test),
  [matklad on testing](https://matklad.github.io/2021/05/31/how-to-test.html)).
- **A library that takes bytes and returns bytes, with the I/O in its caller**, is the sans-I/O
  shape ([sans-io](https://sans-io.readthedocs.io/)).
- **rust-analyzer writes a test's several files as one text**, each begun by a line
  `//- /main.rs` that may carry the file's crate and dependencies
  ([test-fixture](https://github.com/rust-lang/rust-analyzer/blob/master/crates/test-fixture/src/lib.rs)).
- **Checking the deepest tree the parser builds takes under 192 KiB of stack** at the test
  profile on a 64-bit machine, parsing it included: twelve forms nested or chained as far as each
  goes, 84 to 253 levels, pass on a thread of 192 KiB and overflow one of 160 KiB (measured
  2026-12-21, `hype_sema`'s `the_deepest_tree_is_checked_on_a_small_stack`).

## Ownership

- **rustc decides drops after borrow checking, by dataflow**: where a value may or may not have
  been moved, "one valid model for these rules is to keep a boolean flag (a 'drop flag')", and the
  pass that turns each drop into none, an unconditional one or one behind a flag is drop
  elaboration ([rustc dev guide](https://rustc-dev-guide.rust-lang.org/mir/drop-elaboration.html)).
- **rustc borrow-checks a body before its interpreter may run it**:
  `mir_drops_elaborated_and_const_checked`, which the MIR for compile-time evaluation starts
  from, "runs mir borrowck *before* doing so" and sets the body's `tainted_by_errors` from the
  result ([`rustc_mir_transform`](https://github.com/rust-lang/rust/blob/master/compiler/rustc_mir_transform/src/lib.rs)),
  and the interpreter's `load_mir` stops at a tainted body: "do not continue if typeck errors
  occurred"
  ([`eval_context.rs`](https://github.com/rust-lang/rust/blob/master/compiler/rustc_const_eval/src/interpret/eval_context.rs)).
- **A method call's receiver is borrowed in two phases**, which is what allows "nested method
  calls such as `vec.push(vec.len())`"
  ([rustc dev guide](https://rustc-dev-guide.rust-lang.org/borrow-check/two-phase-borrows.html)).
- **Austral ends a linear value by destructuring it**: "The file variable is consumed by being
  destructured", in the module that sees the record's fields
  ([specification](https://austral.github.io/spec/spec.html)).
- **Swift ends a noncopyable value without its `deinit` by `discard self`**, in a consuming
  method declared with the type
  ([SE-0390](https://github.com/swiftlang/swift-evolution/blob/main/proposals/0390-noncopyable-structs-and-enums.md)).

## Library

- **rustc finds the library's items it must know by an attribute**: "The marker is the attribute
  `#[lang = "..."]`"
  ([unstable book](https://doc.rust-lang.org/unstable-book/language-features/lang-items.html)).
- **Gleam lists its standard library as a dependency**: a new project's `gleam.toml` holds
  `gleam_stdlib = ">= 1.0.0 and < 2.0.0"` ([Writing Gleam](https://gleam.run/writing-gleam/)).
- **A Rust program that panics on its main thread ends "with code 101"**
  ([std: `panic!`](https://doc.rust-lang.org/std/macro.panic.html)).

## Methods and moves

- **Rust and Go keep a type's own methods in its crate or package**: "You can only define an
  inherent implementation for a type in the same crate where the type was defined"
  ([E0116](https://doc.rust-lang.org/error_codes/E0116.html)); "A receiver base type cannot be
  a pointer or interface type and it must be declared in the same package as the method"
  ([Go spec](https://go.dev/ref/spec#Method_declarations)). A primitive takes one through a
  trait: "A method or constant was implemented on a primitive type. This isn’t allowed, but
  using a trait to implement a method or constant is a good solution"
  ([E0390](https://doc.rust-lang.org/error_codes/E0390.html)).
- **Rust places a trait's impl by its orphan rule**: valid where "`Trait` is a local trait", or
  "At least one of the types `T0..=Tn` must be a local type" with "No uncovered type
  parameters `P1..=Pn`" before the first
  ([reference](https://doc.rust-lang.org/reference/items/implementations.html#orphan-rules)):
  "Without the rule, two crates could implement the same trait for the same type, and Rust
  wouldn't know which implementation to use"
  ([book](https://doc.rust-lang.org/book/ch10-02-traits.html)). Swift 6 warns of a conformance
  of another module's type to another module's protocol: "if Foundation decides to add this
  conformance in a later revision, this client will fail to build"
  ([SE-0364](https://github.com/swiftlang/swift-evolution/blob/main/proposals/0364-retroactive-conformance-warning.md)).
  GHC: "You should therefore do your best to have as few orphan modules as possible"
  ([users guide](https://downloads.haskell.org/ghc/latest/docs/users_guide/separate_compilation.html#orphan-modules-and-instance-declarations)).
- **A method call is sugar in Rust and Zig**: "All function calls are sugar for a more explicit
  fully-qualified syntax"
  ([reference](https://doc.rust-lang.org/reference/expressions/call-expr.html)); "Other than
  being available to call with dot syntax, struct methods are not special"
  ([Zig 0.14.1](https://ziglang.org/documentation/0.14.1/#struct)).
- **Rust coerces "`&mut T` to `&T`"**
  ([reference](https://doc.rust-lang.org/reference/type-coercions.html)).
- **Dropping or moving a copyable value is flagged as doing nothing**: rustc's
  `dropping_copy_types`, "does nothing for types that implement Copy, since the value will
  be copied and moved into the function on invocation"
  ([rustc lints](https://doc.rust-lang.org/rustc/lints/listing/warn-by-default.html#dropping-copy-types));
  clang-tidy warns "if `std::move()` is called with an argument of a trivially-copyable type"
  ([clang-tidy](https://clang.llvm.org/extra/clang-tidy/checks/performance/move-const-arg.html)).

## Threads and async

- **Rust's scoped threads borrow because the scope joins them**: they "can borrow
  non-`'static` data, as the scope guarantees all threads will be joined at the end of the
  scope" ([std: `scope`](https://doc.rust-lang.org/std/thread/fn.scope.html)). Swift: "a
  *child task* cannot live longer than the *parent task* (or scope) in which it was created"
  ([SE-0304](https://github.com/swiftlang/swift-evolution/blob/main/proposals/0304-structured-concurrency.md)).
- **Rust's `Send` and `Sync` are "automatically derived traits"**, "unsafe to implement", and
  "raw pointers are neither Send nor Sync"
  ([Rustonomicon](https://doc.rust-lang.org/nomicon/send-and-sync.html)).
- **Swift's `Mutex` is entered by a closure**: `withLock` "Calls the given closure after
  acquiring the lock and then releases ownership"
  ([Swift: `Mutex`](https://developer.apple.com/documentation/synchronization/mutex)); Rust's
  hands out "RAII guards returned from `lock`"
  ([std: `Mutex`](https://doc.rust-lang.org/std/sync/struct.Mutex.html)).
- **Swift's `async` functions give up their stack**: "think of an asynchronous function as an
  ordinary function that has the special power to give up its thread", and they "are able to
  completely give up that stack and use their own, separate storage"; "a synchronous function
  can't ordinarily call an asynchronous function"
  ([SE-0296](https://github.com/swiftlang/swift-evolution/blob/main/proposals/0296-async-await.md)).
- **Rust's state machines have no size behind recursion or `dyn`**: "An `async` function used
  recursion without boxing", where "The `Box<...>` ensures that the result is of known size"
  ([E0733](https://doc.rust-lang.org/error_codes/E0733.html)); "Traits that use `-> impl
  Trait` and `async fn` are not object-safe, which means they lack support for dynamic
  dispatch"
  ([Rust blog](https://blog.rust-lang.org/2023/12/21/async-fn-rpit-in-traits/)).
- **Zig 0.10's caller gave an async call its frame**: "Its frame is provided explicitly by the
  caller", and `@asyncCall` "performs an `async` call on a function pointer", where "The
  provided `frame_buffer` must be large enough to fit the entire function frame"
  ([Zig 0.10.1](https://ziglang.org/documentation/0.10.1/#Async-Functions)).
- **Sync code enters async code through one call**: Python's `asyncio.run` "should be used as a
  main entry point for asyncio programs" and "cannot be called when another asyncio event loop
  is running in the same thread"
  ([asyncio](https://docs.python.org/3/library/asyncio-runner.html)); Kotlin's `runBlocking`
  "is designed to bridge regular blocking code to libraries that are written in suspending
  style, to be used in `main` functions, in tests"
  ([kotlinx.coroutines](https://kotlinlang.org/api/kotlinx.coroutines/kotlinx-coroutines-core/kotlinx.coroutines/run-blocking.html));
  Tokio's `block_on` "Runs a future to completion on the Tokio runtime. This is the runtime's
  entry point", and "panics if ... called within an asynchronous execution context"
  ([tokio: `Runtime`](https://docs.rs/tokio/latest/tokio/runtime/struct.Runtime.html#method.block_on)).
  Swift lets `main` be `async`: it "is wrapped in a task and enqueued on the main queue when
  the main entrypoint is run"
  ([SE-0323](https://github.com/swiftlang/swift-evolution/blob/main/proposals/0323-async-main-semantics.md)).
- **Files have no asynchronous form on most systems**: "most operating systems do not provide
  asynchronous file system APIs. Because of that, Tokio will use ordinary blocking file
  operations behind the scenes"
  ([tokio: `fs`](https://docs.rs/tokio/latest/tokio/fs/index.html)).
- **A task is stopped by its own check in Swift, by a drop in Rust, by a passed value in Go**:
  "cancellation has no effect at all unless something checks for cancellation", and "When the
  scope exits via a thrown error, the child task will be implicitly cancelled before it is
  awaited" (SE-0304); "With asynchronous Rust, cancellation is performed by dropping a future"
  ([Tokio: select](https://tokio.rs/tokio/tutorial/select)); a `Context` "carries deadlines,
  cancellation signals, and other request-scoped values across API boundaries", passed
  "explicitly to each function that needs it" ([Go: `context`](https://pkg.go.dev/context)).

- **How a call that waits is marked**: Swift's `await` "has no additional semantics; like
  `try`, it merely marks that an asynchronous call is being made", and "An `await` operand
  may contain more than one potential suspension point" (SE-0296); Kotlin marks none, "We use
  a normal sequential invocation"
  ([Kotlin](https://kotlinlang.org/docs/composing-suspending-functions.html)); Rust's is
  postfix, `Expression . await`
  ([reference](https://doc.rust-lang.org/reference/expressions/await-expr.html)).
- **Rust boxes an `async` method behind `dyn`**: `async-trait` exists because Rust 1.75 "did
  not include support for using traits containing async functions as `dyn Trait`", and its
  methods "return `Pin<Box<dyn Future + Send + 'async_trait>>`"
  ([async-trait](https://docs.rs/async-trait/latest/async_trait/)); the state machines are
  "self-referential types" ([std: `pin`](https://doc.rust-lang.org/std/pin/index.html)).
- **Files have no event to wait on**: epoll's "The target file fd does not support epoll …
  a regular file or a directory"
  ([epoll_ctl(2)](https://man7.org/linux/man-pages/man2/epoll_ctl.2.html)); libuv has "no
  platform-specific file I/O primitives" and runs "blocking file I/O operations in a thread
  pool" ([libuv](https://docs.libuv.org/en/v1.x/design.html)); "io_uring is a Linux-specific
  API for asynchronous I/O" ([io_uring(7)](https://man7.org/linux/man-pages/man7/io_uring.7.html)).
- **Static and dynamic dispatch in Rust**: "we pay no runtime cost for using generics"
  ([book](https://doc.rust-lang.org/book/ch10-01-syntax.html)); a table's "lookup incurs a
  runtime cost that doesn’t occur with static dispatch" and "prevents the compiler from
  choosing to inline a method’s code"
  ([book](https://doc.rust-lang.org/book/ch18-02-trait-objects.html)). Zig 0.16's `Io` calls
  through `io.vtable`
  ([release notes](https://ziglang.org/download/0.16.0/release-notes.html#IO-as-an-Interface)).
- **Where a task runs**: Tokio's `spawn` takes `F: Future + Send + 'static`, and "The
  spawned task may execute on the current thread, or it may be sent to a different thread to
  be executed" ([tokio: `spawn`](https://docs.rs/tokio/latest/tokio/task/fn.spawn.html));
  its `LocalSet` is "A set of tasks which are executed on the same thread", to "run one or
  more futures that do not implement Send"
  ([tokio: `LocalSet`](https://docs.rs/tokio/latest/tokio/task/struct.LocalSet.html)).
  "Seastar runs one application thread per core, and depends on explicit message passing,
  not shared memory between threads" ([Seastar](https://seastar.io/shared-nothing/)), and
  Glommio: "Because only one task is executing per thread, the programmer never needs any
  locking to be held" ([glommio](https://docs.rs/glommio/latest/glommio/)).
- **How a type that hides its value says it crosses threads**: Rust writes
  `dyn Trait + Send + Sync`, "The set of traits is made up of a dyn compatible base trait
  plus any number of auto traits"
  ([reference: trait objects](https://doc.rust-lang.org/reference/types/trait-object.html));
  Swift marks the function type, "We propose defining a new attribute on function types
  named `@Sendable`", and "Closures that have `@Sendable` function type can only use
  by-value captures"
  ([SE-0302](https://github.com/swiftlang/swift-evolution/blob/main/proposals/0302-concurrent-value-and-concurrent-closures.md)).
- **What a function type says of the effects its value holds**: Scala 3, "The usual
  function type `A => B` now stands for a function that can capture arbitrary capabilities"
  and "the new single arrow function type `A -> B` stands for a function that cannot capture
  any capabilities"
  ([Scala 3: capture checking](https://docs.scala-lang.org/scala3/reference/experimental/capture-checking/basics.html));
  Effekt, "Computations, such as functions and objects, are second-class _by default_", and
  "Converting second-class computations to first-class values always needs to be done
  explicitly by `box`ing them" ([Effekt: captures](https://effekt-lang.org/tour/captures)).

## Packages

- **Go selects the highest of the minimums asked, and keeps no lock file**: "the build list is
  not saved in a “lock” file. MVS is deterministic, and the build list doesn't change when new
  versions of dependencies are released"
  ([Go modules: MVS](https://go.dev/ref/mod#minimal-version-selection)). `latest` is a query
  of `go get`, which rewrites `go.mod`; `replace` and `exclude` "only apply in the main
  module's `go.mod` file and are ignored in other modules".
- **A Go commit with no tag is ordered by a pseudo-version**, which "compares higher than its
  base version, but lower than the next tagged version", and a release that breaks takes a new
  path: "If an old package and a new package have the same import path, the new package must
  be backwards compatible" ([Cox](https://research.swtch.com/vgo-import)).
- **A Go proxy is a file server**: "even a site serving from a fixed file system (including a
  `file://` URL) can be a module proxy" ([Go modules](https://go.dev/ref/mod#goproxy-protocol)).
- **Cargo picks the newest and pins it in a lock file**: the resolver "prefers the highest
  version currently available" and `Cargo.lock` "contains exact information about your
  dependencies"; a git source and the registry are two packages until `[patch]`, and "Patch
  settings defined in dependencies will be ignored"
  ([resolver](https://doc.rust-lang.org/cargo/reference/resolver.html),
  [overriding](https://doc.rust-lang.org/cargo/reference/overriding-dependencies.html)).
- **SwiftPM added a registry to git URLs and a lookup between them**: "A version tag in the Git
  repository for a dependency can be reassigned to another commit at any time", and a service
  must "reconcile the URL-based dependency declaration with the package identifier"
  ([SE-0292](https://github.com/swiftlang/swift-evolution/blob/main/proposals/0292-package-registry-service.md)).
- **A Zig package is its hash**: "This field is the source of truth; packages do not come from
  a `url`; they come from a `hash`", and `name` with `fingerprint` "represent a globally unique
  package identifier"
  ([`build.zig.zon`](https://github.com/ziglang/zig/blob/0.14.1/doc/build.zig.zon.md)).
- **Which keys a manifest must have**: Cargo, "The only field required by Cargo is" `name`,
  and of `version`, "This field is optional and defaults to `0.0.0`", "The field is required
  for publishing packages"
  ([Cargo: the manifest](https://doc.rust-lang.org/cargo/reference/manifest.html)); Gleam,
  "The name of your project. This key is required." and "The version of your project. This
  key is required." ([Gleam: `gleam.toml`](https://gleam.run/documentation/gleam-toml-reference)).

## Text and tooling

- **C#'s raw strings take their indentation from the closing quotes**: "The opening quotes must
  be the last non-whitespace characters on their line", "Any whitespace to the left of the
  closing quotes is removed from all lines"; under `$$"""` "a single `{` or `}` remains a
  literal character"
  ([C#](https://learn.microsoft.com/en-us/dotnet/csharp/language-reference/tokens/raw-string)).
- **Kotlin substitutes with `${…}` in both forms**: "You can use string templates in both
  regular and multiline strings", and "Multiline strings don't support escape sequences"
  ([Kotlin: strings](https://kotlinlang.org/docs/strings.html)).
- **Zig checks where a doc comment stands**: "it is a compile error to have a doc comment in an
  unexpected place", and test declarations "are omitted from the build" outside `zig test`
  ([Zig 0.14.1](https://ziglang.org/documentation/0.14.1/)).
- **gofmt has one style**: people "never have a debate about spacing or brace position ever
  again" ([Go blog](https://go.dev/blog/gofmt)).
- **Rust declares a variadic function only in an external block**: "Functions within external
  blocks may be made variadic by specifying `...` as the last parameter"
  ([reference](https://doc.rust-lang.org/reference/items/external-blocks.html)).
- **Go writes DWARF into the executable on Linux and macOS**, and its linker's `-w` omits it
  ([GDB](https://go.dev/doc/gdb), [cmd/link](https://pkg.go.dev/cmd/link)).
- **Who breaks a formatted line**: gofmt leaves it to the author, "Go has no line length
  limit" and "If a line feels too long, wrap it and indent with an extra tab"
  ([Effective Go](https://go.dev/doc/effective_go#formatting)); Black breaks at a width,
  "*Black* defaults to 88 characters per line", and after a trailing comma "will know to
  always explode your collection into one item per line"
  ([Black](https://black.readthedocs.io/en/stable/the_black_code_style/current_style.html)).
  rustfmt's `max_width` of 100 and `tab_spaces` of 4 were not read word for word.
- **A block that wraps its value**: the `catch` of Rust's RFC 243, "If no exception is
  thrown, then the result is `Ok(v)` where `v` is the value of the block"
  ([RFC 243](https://rust-lang.github.io/rfcs/0243-trait-based-exception-handling.html)).

## Native code

- **An aarch64 Linux kernel runs pages of 4, 16 or 64 KiB**, so LLD aligns an aarch64
  executable's segments to 65 536 bytes ([D25079](https://reviews.llvm.org/D25079)).
- **AAPCS64 passes integers and pointers in `x0` to `x7`, floats in `v0` to `v7`, and the address
  of a large result in `x8`**
  ([AAPCS64](https://github.com/ARM-software/abi-aa/blob/main/aapcs64/aapcs64.rst)). From the
  same text, its parameter passing rules and the notes under them:
  - An integer or a pointer goes to `x[NGRN]` while that number is below 8 (rule C.9); the
    first that does not sets it to 8 (C.13), so every later one goes to the stack too. A float
    goes to `v[NSRN]` while that number is below 8 (C.1), counted apart from the integers. On
    the stack an argument of under 8 bytes takes 8 (C.5, C.16), at a multiple of 8 (C.14), and
    "the address of the first stacked argument is defined to be the initial value of SP".
  - "If the argument type is a Composite Type that is larger than 16 bytes, then the argument
    is copied to memory allocated by the caller and the argument is replaced by a pointer to
    the copy" (rule B.4).
  - "When an argument is assigned to a register any unused bits in the register have
    unspecified value", and "named integral values must be narrowed by the callee rather than
    the caller".
  - For a result that no register holds, "the address of the memory block shall be passed as
    an additional argument to the function in x8. The callee may modify the result memory
    block at any point during the execution of the subroutine".
  - "SP mod 16 = 0" at every public interface. `r9` to `r15` are caller-saved; `r16` and `r17`
    are scratch for a linker's veneer between a call and its target, and a routine's own
    between calls.
- **Linux on arm64 takes a system call by `svc #0`**: the number in `w8`, the arguments in `x0`
  to `x5`, the result in `x0` ([syscall(2)](https://man7.org/linux/man-pages/man2/syscall.2.html)).
  `write` is 64, `exit` 93 and `exit_group` 94
  ([`asm-generic/unistd.h`](https://github.com/torvalds/linux/blob/master/include/uapi/asm-generic/unistd.h)).
- **A loadable segment's address and its place in the file are equal modulo the page size**, and
  a `PT_GNU_STACK` header's flags say whether the stack is executable
  ([elf(5)](https://man7.org/linux/man-pages/man5/elf.5.html)).
- **Linux keeps a gap below a stack that grows down**, `stack_guard_gap`, 256 pages by default
  ([kernel parameters](https://docs.kernel.org/admin-guide/kernel-parameters.html)).
- **The instruction words in the encoder's tests are the system assembler's**: each of the 118
  expected words, written from the fields, equals what clang's assembler gives for the same
  line (2026-12-21).
