# Roadmap

What is not built, in the order it is recommended to be taken in. The first release comes before all of it and has a [list of its
own](release-roadmap.md). What is decided of an item is in [`DESIGN.md`](DESIGN.md), in its proposal or here; the facts and sources are in
[`research/`](research/2026-12-21-compiler-architecture.md). An item gets a proposal when it is next, which takes over what stands here, and it leaves
this file when it lands.

## In order

1. **What a dependency may use**, `Fs` or `Net`, stated in the manifest beside `allow_unsafe`, by its [proposal](proposal-dependency-effects.md). It
   stops a program from compiling until its list is written, so the sooner it lands the fewer programs that is.
2. **The compiler keeps what it made of a package, and takes it again where nothing it was made of has changed.** Every body of every dependency is
   checked, as now, and each once: of the 171 ms that a check of a small program with `std` takes, some 120 are the bodies of `std` that it does
   not reach, [anew each time](research/2026-12-25-self-hosting-by-test.md#after-the-refactorings). As much is kept as can be. Go keeps the output of
   each step by a [hash of all that goes into it](https://pkg.go.dev/cmd/go/internal/cache), and rustc the
   [results of its queries](https://rustc-dev-guide.rust-lang.org/queries/incremental-compilation-in-detail.html) and what each was made of.
   Refused: the bodies of a dependency checked as they are reached, as those of `core` are, by which an error in a function that no program calls yet
   is [found by the first that does](https://ziggit.dev/t/lazy-compilation-causing-no-compile-errors-within-unused-functions-is-a-headache/11821).
   Until then each check reads and checks everything. Its proposal answers:
   - what is kept: that a package was found right, its trees, its checked bodies, its machine code;
   - by what it is known: the texts, the compiler, the target and the options, and what of a dependency a package is made of;
   - how much room it may take and what leaves first, as nothing leaves the cache of fetched packages today;
   - what an editor keeps in memory in place of it;
   - how the tests show that a program built from what was kept is the one built from nothing.

## Decisions

Taken as the items were built, where their proposals left them open.

- **The data that a program for Linux moves is read-only in its file**, and its start code makes it writable for that time. Refused: writable in the
  file, as the proposal had it, as musl gives [what is left of such pages](https://github.com/kraj/musl/blob/v1.2.5/ldso/dynlink.c#L614) to
  `malloc`, which then writes to what is read-only. Cost: a second system call at each start.
- **That data starts with a page of 4 KiB**, where the proposal had one of 64 KiB: in a small file such a page
  holds the headers, and Linux [tells the loader](https://github.com/torvalds/linux/blob/v6.12/fs/binfmt_elf.c#L1178) of the last segment that has
  them. On aarch64 the start code asks the kernel for the size of a page. Refused: padding of up to 64 KiB in a small program.
- **For musl, a library beside the executable is named by its file, and its folder is told apart**, in `DT_RUNPATH`, as musl
  [expands `$ORIGIN`](https://github.com/kraj/musl/blob/v1.2.5/ldso/dynlink.c#L899) there alone. Two of one file's name are an error at
  `hype build`. Refused: an error for every `$ORIGIN`, by which no program for musl has a library of its own.
- **A struct for C is taken apart in `ir`, and its parts are placed in `codegen`**, where the proposal had both in `codegen`: the parts are values of
  the form, which are made before a register is chosen. Refused: a struct as one value of the form until then, a kind of value for one use.

- **A child's input is a part of `Streams.Read`, of 65,536 bytes at most**, where the proposal for tests by properties had an `input` of `Command`: beside
  `Streams.Shared` it would mean nothing. A pipe [holds as many](https://man7.org/linux/man-pages/man7/pipe.7.html), so the whole of it is there
  before the child starts. Refused: a second thread, or a `read` that also writes, for more than a program needs.
- **The search for a smaller failure takes the low bits of a number first, and then halves what is left**, after the unread numbers are
  cut off. It ends in 36 to 364 tries where the trial took 1,534 to 14,840. Refused: more passes, as
  [Hypothesis](https://github.com/HypothesisWorks/hypothesis/blob/hypothesis-python-6.122.3/hypothesis-python/src/hypothesis/internal/conjecture/shrinker.py) has, until a failure is found that ends too large.

- **The search for a byte in `core` stays one by words**, where the proposal had it go through `Simd` if that gains: it does where the byte is far, and
  loses up to 1.8 times where it is [near on aarch64](research/2026-12-25-byte-search.md), as at the end of each short line. Refused: words first and
  vectors after, which lose there too. A program that reads far writes its own loop.

- **An `impl` of a trait for `f16` stands in the file of its trait, and the compiler in Rust reads it as blank**, where the proposal had every file with
  an `f16` left out: `Simd` and `Made` are in files that the compiler needs. Refused: the type in both compilers.

- **The debug file came before what else goes into it**, the first of its proposal's batches, as the others write to it.
- **A type in the debug info has the name that a function's symbol has it by**, `hype.core/vec.Vec[i64, hype.core/alloc.Heap]`, where the proposal had
  `Vec[i64]`: two packages may name a type alike, and the names of functions tell them apart in this way already.
- **Its DWARF has a table of addresses, which the proposal did not name**: LLDB [takes a `dSYM`'s
  code](https://github.com/llvm/llvm-project/blob/main/lldb/source/Plugins/SymbolFile/DWARF/DWARFDebugInfo.cpp) from there alone. It is on every
  system, one form. A `dSYM` has no `Info.plist`, which nothing asks for that finds it beside its executable. Refused: one, for Spotlight's search.
- **A block of a PDB stands once for each run of its code**, where the proposal had the locals of one with several in the block around it: Windows'
  debugger takes the first of two names there, so a local that another one hides was shown for it.
- **An `i8` is a `char` in a PDB**, as [the engine of WinDbg](research/2026-12-25-addresses-tests-editor-debug.md#locals-and-types-in-the-debug-info) shows no text
  once it has met another type of that name.

## Changed

- **What is sent in a `World` takes 10 µs at the least**, where the proposal had nothing late for a zero: a task that asks and is answered over and
  over would hold the clock still, and a `timeout` around it never end.
- **A turn in a `World` is halved by chance wherever there is a second task**, where the proposal drew nothing with one alone ready: what that one
  does makes others ready, and is to be parted there too.
- **What a test asks `Random` for itself has no bound**, where the proposal had zeros after 4,096 numbers: a test that shuffles a long list would
  shuffle a part of it. A failure that needs a later one is printed as it was found, and says so.
- **Failures are made smaller after all the tests ran**, one after another, where the proposal had it beside them: so each has every processor, and
  the 10 seconds are shared in the order of the report.
- **A test with no `@cases` that fails by its random numbers is not made smaller**: it runs once by what its author wrote.
- **A request to stop on macOS** has a handler that does nothing, where the proposal had the signal ignored: a child would be started with it
  ignored.

- **`Simd`'s functions are `Simd.of([..])`, `rotated[1](a)` and `Simd[u64, 2].from_bits(a)`**, where the proposal had `from`, `a.rotated[1]()` and
  `a.cast[u64, 2]()`: a trait's `from` tells a literal no type, and a call of a method states no argument of its own.
- **Its operations take values and not references, and a shift's count is a `u32`**, as a `Simd` is copied like a number and a count is none of its
  parts.
- **A wrong number of parts is an error where a `Simd` is made**, where the proposal had it where the type is written: a type's parameters have no
  condition.
- **The operators of bits have a trait each, for any type**, which `Simd` needs as one of `core` that the compiler does not know the operators of.
- **The tests and the benches of a module share their names**, which the proposal for benches left open.
- **A bench that takes no `Bench` is an error of `hype check`**, where the proposal had it fail as it ran. One that never calls `run` still does.
- **The compiler in Rust leaves out `std.bench`, as any file with a `bench`**, where the proposal had it know the names that are declared there. So
  `core` has no benches, and a file of `std` that the reference needs has none: they stand in `std.bench`.
- **A turn has 1,000 runs at most, and its two tenths of a second count what `run_on` takes to make its inputs**, where the proposal bounded neither.
- **`mul_add` of a `Simd[f16, N]` on x86-64 goes through `f32`**, where the proposal had `f64`: with what the sum lost told apart it is
  [rounded once too](research/2026-12-25-f16.md#is-it-rounded-once), in half as many registers.

## Declined

- **[`hype.crypto` and `hype.tls`](proposal-crypto-and-tls.md), and [`hype.http`](proposal-http.md) after them, are not begun.** Each is decided to be a repository
  of its own, which is the owner's to make, and no branch of this one can hold them. What they need of the language and of `std` is there: `mul_wide`, `wipe`,
  `even_timing`, what the compiler promises to code that keeps a secret, and `write_some`. Their proposals stay, each with its batches.

## Not planned

- **A target past the four there are.** Refused: WebAssembly, where a raw pointer and `syscall` mean nothing. A 32-bit one would bring the target to
  `layout`, which takes none today.
