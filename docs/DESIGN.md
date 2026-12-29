<p align="center"><img src="../assets/logo.svg" alt="Hype logo" width="196" height="196"></p>

# Hype

File extension: `.hype`, and `.hon` for a [value in a file](HON.md). Library type and function names in the examples are placeholders, and the examples leave out their `use` lines. What is stated here is decided, built or not: what is not built is in the [roadmap](roadmap.md).

## Goals

- Safe, strictly typed, compiled.
- Fast compilation. Runtime speed grows with backend optimizations.
- If it compiles, it works: as many checks as possible at compile time.
- Comptime metaprogramming: inspecting types, generating methods, building new types from existing ones.
- No global state.
- A signature shows everything its caller supplies that a function can affect.
- **An effect never comes unnoticed.** A function declares its effects, and a call into another package names them, so a version of a library that gains one [stops the build](#side-effects) at each call of it.
- **What allocates shows it in its declaration**, by the [allocator](#allocators) it takes or by a parameter that holds one, and whoever calls it, `main` or a test in the end, says which allocator that is.
- Consistent syntax.
- One set of rules for everyone: what the library can do, any package can do in the same way.
- All-in-one and very simple.

## Implementation

- **Two compilers, one language.** [`bootstrap-c`](../compiler/c/AGENTS.md) and [`hype`](../compiler/hype/AGENTS.md) each ship as a single executable with their own backend and no LLVM. The C compiler also builds the first `hype` from source, so a small C toolchain suffices and no [compiler binary](https://ziglang.org/news/goodbye-cpp/) has to be trusted.
- **The C compiler serves only `build` and `check`.** Both compilers accept the same programs, local packages and workspaces on every target, with the same diagnostics, word for word, and program behavior. So it stays for good: any version is built from C source, and each rule is checked twice. The user's choice. Refused: C restricted to the language used by `hype`, which left whole files unchecked; C frozen at the first release, as [Go's from 1.4](https://go.dev/doc/install/source), by which later features have one checker and a build from nothing has a step more with each release; a wrong program told alike in its first place alone, by which a bad error that no test has is seen by nobody. Cost: each change of the language, and each wording, is written twice.
- **The implementations stay independent through linking.** Sharing a stage would let its mistakes pass both checks. Change shared behavior in both compilers and their [shared tests](../tests/AGENTS.md). The C syntax and interpreter tools belong to the tests alone.
- **Only `hype` provides the other commands, [package fetching](#packages), compiler caches, backend optimization and debug information.** The C compiler checks and builds afresh from local sources and emits machine code directly from MIR. The user's choice keeps an independent check on caching and optimization at the cost of slower builds and programs.
- **The compiler treats no name in its own way where a rule for all would do.** So the library is written as anyone's package is, and who reads a call knows its rules from the signature. What seems to need a special case is, in this order: written in plain Hype; made possible by a rule that every package may use, a trait, a marker, a value parameter or an effect; and
  only then known to the compiler, where no Hype can say it, as an instruction of the processor or the trait behind `+`. Such an item is declared with a marker, `@intrinsic` or `@lang`, has an ordinary signature, and is called, passed on and refused as any other, so only its body is special. [Carbon](https://github.com/carbon-language/carbon-lang/blob/trunk/docs/project/principles/library_apis_only.md)
  holds its library to much the same. Refused: a special case because it is shorter or quicker to build, which every user meets as an exception and nobody else can use. Cost: a feature for all takes longer to design than one for a single function. What breaks the rule today is mended when it is worked on, or says here why it stays.
- The compiler in Hype optimizes every build, with no option and no second mode, so what is tested is what ships, as in [Go](https://go.dev/doc/gdb). Refused: a `--release`, as Cargo and Zig have, by which programs run several times slower until someone asks; a `--debug`, a second backend to keep, where the check is most of a build. Cost: a debugger steps back and forth between lines.
- No compatibility with Rust libraries.
- The library is [`core` and `std`](#packages), whose text is in the compiler and which every program has, the first asking the system for nothing and the second asking it, and packages that are fetched from a repository like any other: `crypto`, cryptography, `tls`, `http` and more, which most programs do not name.
- Each command takes the folder of a package or of a [workspace](#workspaces), the current one by default, but for `hype add` and `hype update`, which change what the current folder [depends on](#packages), and `hype lsp`, the language server an editor runs. `hype help` lists them.
- **What `hype` checked, built and saw pass is kept, and taken again where nothing it was made of has changed**, for all projects of a person in one folder. It changes no error, no warning and no byte of what is built. `hype cache` prints where the folder is and what it holds, `--limit 10GB` has it hold more than the 5 GB it does by default, or nothing by 0, and `--clear` empties it. How it is held is in [the driver](../compiler/hype/driver/AGENTS.md#what-the-compiler-made).
- The native targets are Linux on aarch64 and on x86-64, as a static executable that links nothing unless the program [calls a function of a C library](#unsafe-code), and aarch64 macOS and x86-64 Windows, as an executable that loads the system's library: neither keeps a system call the same from one version to the next. Every target is 64-bit and little-endian.
- Code for x86-64 needs an [x86-64-v3](https://gitlab.com/x86-psABIs/x86-64-ABI) processor, Intel's since Haswell and AMD's since Excavator, with AES and the product without carries, and code for aarch64 one of ARMv8.1 that has both too and computes on floats of 16 bits, as the Neoverse N1. No option asks for less or more, so what is tested is what runs. A program asks the processor as it starts, and on an older one says what it needs and ends, as [Go's](https://github.com/golang/go/blob/master/src/runtime/asm_amd64.s) does. Refused: code for every x86-64 processor, which leaves out instructions that nearly each of them has; two versions of a function, picked as the program runs, as Go and Rust have for AES; AES asked for on x86-64 alone, two rules. Cost: Intel Atoms without AVX, some as late as 2023, and boards as the Raspberry Pi 4 are left out, and a virtual machine that hides AES. On aarch64 AES is licensed apart, and [LLVM does not count on it](research/2026-12-24-simd.md#aes-and-the-product-without-carries) in 26 of the 65 cores that qualify otherwise.
- **`hype build` writes two files: the executable, which names no function, and beside it what a debugger reads**, `pong.debug` for Linux, the bundle `pong.dSYM` for macOS and `pong.pdb` for Windows, always there, so it is not missing on the day of the crash. One ships the first and keeps the second. By it a debugger steps by source line and names the functions on the stack, as every function keeps a frame record, one that was put in the place of its call too. It shows what each parameter and local is, by a name in Rust's form in DWARF and in C++'s in a PDB, as the debuggers know those languages and not this one: an enum as its variant, a text as a text, a slice as a list. A value that the code no longer needs is "optimized out", as the code is the same whether or not a debugger looks. `hype run` and `hype test` write it as well. Refused: the names of the functions in the executable, 0.26 MB for the compiler; all of it in the executable, with an option for a file, two forms to test on each system; an option to leave it out. Cost: an executable without its file shows addresses alone, in a debugger and in `perf`.
- The two name a source file as a panic does, `src/main.hype` and `hype.std/src/vec.hype`, so two machines build the same bytes and none names its folders. One that was fetched has its release, `mona.json@v1.4.0/src/parse.hype`, in an error too. Refused: absolute paths. Cost: a debugger starts in the package's folder, and is told where a dependency lies.
- `hype build` builds for the machine it runs on, or for the one `--target <arch>-<os>` names, as `aarch64-linux`; `hype check` takes the same option. The executable goes to `build/<target>/<name>` in the folder of the package, or of the [workspace](#workspaces) that lists it, with `.exe` after it for Windows, which runs no file without, or to the path `--output` names, as it is written. `hype run` builds for the machine it runs on, waits for the program and ends with its status. Refused: becoming the program, as Cargo does on Linux and macOS, which Windows has nothing for.
- An error prints as `path:line:col: error: message`, then the source line with carets under the place. A related place follows as `path:line:col: note: message`. Lines and columns count from 1. Of a line wider than 140 characters the part around the place is shown, with `...` for the rest, as [rustc's](https://github.com/rust-lang/annotate-snippets-rs/blob/master/src/renderer/mod.rs) does, so many errors in one long line do not print it whole each time. Refused: an end after some number of errors, as Go's and Clang's, which leaves the others untold.

## Effects and resources

### Side effects

A function can affect only four things:

- its return value;
- data it received through `&mut`;
- what a value it was given reaches by itself: a `Mutex`, an `Atomic`, a `Once`, an allocator, a closure or a `dyn`;
- the outside world, through effects declared in the braces of its signature.

Reading the outside world also requires an effect. The library declares the effects that reach the system: files, network, clock, random numbers, output, and the program's arguments: `Env.args()` gives a `Result` of a `&[&Str]` that lives as long as the program, or the error that an argument is not UTF-8. `Env.var(name)` reads a variable of the environment: `None` where it is not set, as no name that is empty or holds a `=` is, and an error for a value that is not UTF-8. A program sets none. Any package may declare its own. What the library has for child processes and the standard input is in [its own document](../library/std/AGENTS.md#child-processes-and-the-standard-input). Refused: arguments as a parameter of `main`, passed down by hand; a panic for one that is not UTF-8, as Rust's [`args`](https://doc.rust-lang.org/std/env/fn.args.html), as a mistake of the input is no broken program.

```
fn total(items: &[Item]) -> i32                               // computes only
fn load{Fs}(path: &Str) -> Result<Config, Error>          // may read files
async fn fetch{Net}(url: &Str) -> Bytes         // may use the network, and wait
fn report{dyn Out}(lines: &[Line])     // compiled once, whatever Out is

fn total(items: &[Item]) -> i32 {
    load("a.toml")                                            // error: total does not declare Fs
}
```

- A function may call only functions whose effects are included in its own.
- **The effects stand in braces after the name and its types, before the parameters**, `fn load{Fs}(path: &Str)`, and in the same place in a `fn` type and an `impl`: `fn{dyn Out}(i32)`, `impl{Fs} Log for FileLog`. One with none has no braces. Braces hold the effects in the signatures of [Flix](https://doc.flix.dev/effects-and-handlers.html) and
  [Effekt](https://effekt-lang.org/tour/effects). Refused: a word after the result, `fn load(path: &Str) -> Config uses Fs`, which stands far from the name, and in a list needs a rule by which a comma goes on the effects or the list.
- **A call of another package's function names each effect that it uses**, `load<Config>{Fs, Net}(url)`, and one left out is an error, so a new version of a package that starts to use `Net` stops the build at each call. In any order, and without `dyn`: the names say what is used, not how it is passed. What stands before the `(` already is not said twice: `Out.print(x)` names `Out`, and `Net.connect{Tasks}(heap, name, port)` what is beside it.
  Refused: a word at the import, by which a method that gains an effect is not told of; a mark with no name, as the `!` of [Roc](https://roc-lang.org/docs/main/langref/functions/), by which a second effect is not; signatures compared by a command, as [Flix](https://github.com/flix/book/blob/master/src/locking-effects.md) has, which nobody runs for a package in a local folder. Cost: a function that has `{Fs}` and read a file may delete one tomorrow.
- **A call within a package names none**, as who changes the function sees its calls. The package is the unit and not the workspace, so one reads the same wherever it is built. Of a type that is known the function is the impl's, and of a `T`, a `dyn`, or where the trait gives the body, the trait's.
- **A call of a value names the effects of its type, in every package**, `job{Clock, Net}(&client)`, as a value does not say which package wrote its type.
- **The bare name of another package's function that uses an effect is no value**, as it would hide that. A closure passes it on: `urls.each(|url| fetch{Net}(url))`. Refused: `urls.each(fetch{Net})`, as braces with no call after them are a block.
- **A name that says nothing is a warning**: of an effect that the call does not use, one within a package, or one that the callee's name has. So a version that uses less breaks no build.
- **A module names a set of two effects or more, `effect Web = {Clock, Net, Random, Tasks}`**, and `{Web}` stands wherever they would, in a signature, a `fn` type, an `impl`, a test and a call, beside others too, `{Web, Fs}`; `{dyn Web}` is each with `dyn`. It is its effects written out, so a call is held to each, and an error tells them and not the set. It holds effects and no other set, is `local` or `pub` and never an `export`, and stands for no value and in no `with`, `from` or manifest. The user's choice. Refused: a set that a library exports, which grows with no word to who names it; `effect Web: Clock, Net`, which reads as `trait Ord: Eq` does, a new one built on others; `comptime Web = {Clock, Net}`, which its commas alone tell from a block; none, as [Flix](https://doc.flix.dev/effect-system.html) and [Effekt](https://effekt-lang.org/tour/effects), where long lists stand at each signature of an HTTP client.
- **A `{` after an expression opens a block, but where names and a `}` with a `(` right after it follow.**
- Under `{Net}` the function is compiled for each implementation that reaches it and calls its operations directly, as a generic function is compiled for each type. Under `{dyn Net}` it is compiled once and reaches the implementation through a table, as a `dyn` reference does. A function of either kind calls one of the other. Refused: `{impl Net}` for the first, a word at each effect for the form nearly every function has, where `T: Trait` is the plain form of a bound; a table for every effect, as Zig's [`Io`](https://ziglang.org/download/0.16.0/release-notes.html#IO-as-an-Interface), an indirect call an operation. Cost: that a function is compiled for each implementation is not said.
- A function type's effect is always `dyn`, `fn{dyn Out}()`, as its code is reached through a table. One without the word is an error. A trait's method with `{E}`, with no `dyn`, is not called through `dyn Trait`. An external function is passed no implementation, and its effect takes no `dyn`.
- The name of an effect is a value where the effect is used: `Fs` is a reference to the implementation in force, a `&dyn Fs`, which a field keeps as any reference. So a handle asks the implementation that made it, whichever is in force as it is used: a `File` closes through the `Fs` that opened it. A call through one needs the effect as any other does, so a handle hides nothing from a signature, and a destructor cannot use one. The name alone gives one, never a `&` to an implementation. It is `Send` and `Sync`. As Java's [`Path`](https://docs.oracle.com/en/java/javase/21/docs/api/java.base/java/nio/file/Path.html) gives the file system that created it, and a file of Go's [`fs.FS`](https://pkg.go.dev/io/fs) closes itself. Refused: the implementation in force at each call, by which a file is closed by one that never opened it, as in [Zig](https://ziglang.org/download/0.16.0/release-notes.html#IO-as-an-Interface), where `file.close(io)` takes any; a [type for each `with`](https://docs.rs/generativity/latest/generativity/), a second relation beside borrowing and blind behind a type parameter; a method that gives the reference, a name each effect would leave free. Cost: two words in each handle, and a call through a table for each of its operations.
- Trait methods can do only what the trait declares: an impl's method declares the same effects, passed the same way.
- A closure's effects are inferred from its body, and are among those of the function it is written in. The closure uses the implementation in force where it is written, not where it is called, and holds it as it holds a capture by reference: it does not outlive the function that wrote it. It holds one that is passed to nothing too, where it calls an external function that uses the effect or an operation on a reference, and in a function that C calls, which is handed none, such a closure is an error but under a `with`. Refused: the innermost `with` where the closure is called, as Koka's handlers, by which a function changes what a closure does and declares nothing.
- `main` declares the effects the program needs.
- An effect's implementation is replaced with a `with` block, which answers only for what is made under it. A function's effects name each that its code asks, whichever implementation answers. So a function that is given a `file: &File` and calls `file.read_text(heap)` under `with Fs = Fake()` is an error until it has `{Fs}`, as the file asks the `Fs` that opened it. It holds for each way to ask: a reference to the implementation, a method of a type that keeps one, and a trait's method of a `T` or a `dyn`. A value of a type parameter's type counts always, as what is called with it [may read its fields](#reflection). The regions of the borrow checker tell where a value came from. Refused: the handle as the permission, by which a struct hides a file from a signature and a value deletes one as it ends; an error by the types of the signature alone, by which `x.file().read()` is missed. Cost: a fake beside a caller's file needs an effect in the signature.
- **The block is the one way to put another implementation in force.** It covers what no mark at one call can: operations called by the effect's name, `Clock.now()`; closures, which hold the implementation in force where they are written; and one fake that keeps its state over many calls. A call under it names its effects as anywhere else. Refused: `fetch{Net = fake}(url)`, which does none of the three, in its place or beside it.
- For what a closure asks its writer answers, who wrote the call: for what it captured, and for what it is given of the writer's, as by `Mutex.lock` or `Tasks.each`. For what whoever calls it chooses, the type it is passed as declares the effect: `&fn{dyn Fs}(&File) -> i64`. A `fn` with no effects asks nothing of its caller's.
- A function with no `&mut`, no effects and no `Mutex`, `Atomic`, `Once`, closure or `dyn` in what it is given is deterministic: the same arguments give the same result. A closure or a `dyn` may read the clock through what it captured.
- There is no `Cell` or `RefCell`: data can be changed only through `&mut`, so `&` means read-only. The only exceptions are the allocator, `Mutex`, `Atomic` and `Once`.

```
trait Shape { fn area(self: &Self) -> f32 }    // no implementation can use the network

async fn main{Fs, Net}() {
    let cfg = load("a.toml") catch _ { default_config() }
}

with Fs = mem_fs(files) {
    let cfg = load("a.toml")?
}
```

An effect is declared with `effect`, in the shape of a trait, and implemented like one. It has no generic parameters, as its name alone stands for the implementation in force: in `{Fs}`, in `Fs.open` and in `from Fs`. An operation takes `self: &Self`, any other being an error, and names `Self` nowhere else, and has no body, no generic parameters and no effects of its own: every implementation is called the same way, by its type or through a table. A function that names the effect in its braces calls its operations, through the effect's name or a reference to an implementation. Code outside the effect's module calls those marked `local`, `pub` or `export` alone, each where its mark lets it, and an implementation anywhere gives them all, with no mark: `Fs.open`, which gives a bare number, is called by `File` and by nothing outside of `std`. `with` takes a value whose type implements the effect and keeps it for the block, or a `&` to one, `with Log = &kept`, which the program looks at after. Refused: any trait in the braces, whose methods a function that names none calls too; parameters, as [Koka](https://koka-lang.github.io/koka/doc/book.html)'s `effect state<a>`, which would put arguments in each of those three and need a rule for `Choose<u8>` and `Choose<i64>` both in force; every operation seen as far as its effect, by which any code closes a file by its number; an operation with a body, which would call the others while one runs.

```
effect Clock { fn now(self: &Self) -> Instant }

struct FakeClock { t: Instant }

impl Clock for FakeClock {
    fn now(self: &Self) -> Instant { self.t }
}

fn elapsed{Clock}(start: Instant) -> Duration { Clock.now() - start }

with Clock = FakeClock(t: start) {
    let d = elapsed(start)
}
```

- **What is built of an effect's operations is a function of the effect, in an `impl` block of it**, and is called by its name: `Out.print(x)`, `Fs.remove_all(heap, path)`. So a call that reaches the world says what it reaches, and one `use` of the effect brings all of it. The effect's module alone declares them, as a type's module does its methods. One is no operation: it takes no `self`, may be generic, has effects of its own, and no implementation gives another in its place, nor has it the name of an operation. What belongs to no one effect is called by its own name, as `load(path)` is, and its signature says the rest. Refused: a mark at each call of what uses an effect, `do load()`, which most lines of a program that does anything would have, where [Effekt](https://effekt-lang.org/tour/effects) has its `do` at an operation alone; the module before the name, `out.print`, by habit, which nothing holds a program to; `print(x)`, whose effect is read only in the library.

```
impl Log {
    export fn line{Log}(text: &Str) {
        Log.write(text)
        Log.write("\n")
    }
}
```

- **An implementation asks the effects that its `impl` names, `impl{Fs} Log for FileLog`, through what it keeps alone**: a `file: &File`, or the `fs: &dyn Fs` that is `Fs` where it was made. What is in force where an operation is called is not passed to it, so none calls itself for ever, and what an operation is given it does not ask either, as that is its caller's. A function that takes one is called under a `with`: `with Fs = self.fs { self.file.write(line) }`. Whoever writes `with Log = FileLog.new(&file)` answers for it and has `{Fs}`, as for each other thing that asks it, so a signature hides nothing. An operation's own signature stays as it is, and one marked `@default` names none. Refused: no effect in an implementation, by which a program sends its log to no file but by `unsafe` code; only the effect that it implements, by which `std` brings every destination; what is in force at the `with` passed on to each operation, as [Koka's handlers](https://koka-lang.github.io/koka/doc/book.html#sec-handling-effects) have it, a second value beside the one that the program wrote.
- An implementation with no such name touches the world in its `unsafe` code. Every function that asks the system something is an `unsafe fn`, the library's own that read a clock or the words threads share among them, so none is called with no word of it. What calls one answers for the effect by which a signature tells of it. Refused: a function private to its package, which leaves the same way around the effect to the rest of the package.
- An operation's result does not refer into the implementation: it depends on the one other parameter that holds a reference, and `from` names them where several do. A closure passed to an operation may use the same effect, as [its operations change nothing alone](#threads-and-async).
- `main` may list an effect only where one implementation is marked `@default`, on a struct with no fields and no generic parameters. The program starts with that one, so `main` names the effect alone, `{Out}`, and never `dyn Out`. The library marks the ones that reach the system.

### Allocators

There is no global allocator. The allocator is passed as an argument when a container is created, and the container remembers it: a value is freed automatically at the end of its block, and there is nowhere else to get the allocator from at that point. The heap comes into `main` as an argument.

```
fn main{Fs}(heap: Heap) {
    mut names: Vec<String> = Vec.new(heap)       // on the heap
    names.push(make_name(heap))                  // no allocator needed when adding

    let arena = Arena.new(heap)
    mut tmp: Vec<i32, &Arena> = Vec.new(&arena)  // tied to arena
    mut ids: Vec<u32, &Arena> = Vec.new(&arena)  // a second container on the same arena
}                                                // tmp and ids are freed before arena
```

- **A function allocates only by an allocator that it is given, or by one that a value it is given holds**, as `names.push(x)` by that of `names`. A program makes no `Heap` of its own: `main`, a test and comptime code are given it. The runtime of `std` alone asks for memory with none, in `unsafe` code, for what the system wants of it. Refused: `Vec.new()` on a heap that nothing names, as Rust's, by which no declaration tells; an effect `{Heap}`, which `with` could not replace, as a `Vec` would be freed by another heap than made it, and which leaves out `push` or stands on a third of all functions.
- **A library's function takes any allocator, and a program may name its own**: `export fn read_text<A: Alloc>(alloc: A) -> String<A>`, and a type that holds memory has `A: Alloc = Heap` last, so who uses the heap writes no more for it, and `main` or a test gives another, one that counts or an arena. As [Zig advises](https://ziglang.org/documentation/master/#Choosing-an-Allocator) of a library and a program. The user's choice. An operation of an effect has no type parameters, so it takes a `Heap`, or fills a buffer of its caller's. Refused: every function generic, where a program passes one allocator alone; `&dyn Alloc`, as C++'s [`std::pmr`](https://en.cppreference.com/w/cpp/memory/polymorphic_allocator), 16 bytes in each container and an indirect call at each allocation; one choice for a program, as Rust's [`#[global_allocator]`](https://doc.rust-lang.org/std/alloc/index.html), by which a test chooses for no call of its own.
- The allocator is part of the container's type: `Vec<T>` is on the heap, `Vec<T, &Arena>` is on an arena. This is how the compiler stops a container from outliving its arena.
- `Heap` takes zero bytes, so a heap container stores nothing. An arena container stores a reference.
- Memory can be allocated through `&arena`, because several containers live on one arena. Allocators are written in unsafe code.

### Destructors

Memory is freed automatically at the end of a block. Everything else is closed explicitly, so the code has no implicit effects.

- A destructor is the method of a trait the compiler knows: `impl Destroy for T { fn destroy(self: &mut Self) { ... } }`. It runs where the value's block ends or at `.drop()`, and the fields are destroyed after it, in the order declared. Refused: a reserved name, as Swift's `deinit`, where a misspelling declares a method that never runs.
- **A destructor is one of every value of its type**: the header of its `impl` names the type's parameters, each once, and asks no more of them than the type states, as in Rust ([E0366](https://doc.rust-lang.org/error_codes/E0366.html), [E0367](https://doc.rust-lang.org/error_codes/E0367.html)). No call asks for it where a value ends, so nothing would tell that one does not fit. Refused: one for some arguments alone, by which a value of the others ends with no word.
- A destructor is not called by its name, which would run it twice: `.drop()` ends a value early.
- A destructor declares no effects, as the trait has none. It may call a closure its value holds, directly, through a trait's method or through a `dyn`, whose effects are those of the function that wrote it and declares them. Such a closure does not leave that function, and neither does the value. Refused: `{}`, a promise of no outside effects on `destroy`, on `Alloc.free` and on every type of a callback, which takes effects inferred through each call; an error where a destructor reaches a closure or a `dyn`, which refuses a harmless one too and is found only for each type a generic one is used with. Cost: output may happen where a value ends and no line shows it, by a function with no effects, so no optimization may take the end of such a value for one that does nothing.
- A type with a destructor is not copied, and a field cannot be moved out of it.
- What a value with a destructor holds by a `&mut` is changed as it ends, for all the compiler knows, so a reference to a part of it lives no longer than the value. Behind a `&` nothing is changed, and such a reference may outlive the value.
- A type whose cleanup needs an effect (a file, a socket) has no destructor. It is marked `@must_close`, and a type that holds one is must-close by its field, with no mark. It is closed with an explicit call.
- An unclosed value of such a type is a compile error. `.drop()` is not allowed on it, and it is not copied.
- A type parameter takes a must-close type only where it is marked: `fn unwrap<@must_close T>(self: Option<T>) -> T`. Code under the mark never drops a `T`: it hands it on. A parameter without the mark refuses such a type, as `Vec<File>`. This holds for a parameter of a function, a type or an impl, and for a trait a must-close type implements, `@must_close trait Show`. An associated type is never must-close. As Swift's [`~Copyable`](https://github.com/swiftlang/swift-evolution/blob/main/proposals/0427-noncopyable-generics.md). Refused: the rule checked at each instance, where the error names the library's code.
- A type with no size of its own, a `Str`, a slice `[T]`, a `dyn` or the closure behind a `fn`, is held behind a reference or a pointer, which carries its length or its table. A type parameter takes such a type only where it is marked: `struct Box<@unsized T, A = Heap>`. A trait is implemented for such a type only where it is marked too, `@unsized trait Show`, and its default bodies then hold no `Self` by value.
- The library's `Box<T, A>` owns one value in memory of the allocator `A`. The value is reached as through a reference, with nothing written: `b.name`, `b.area()`, `b[i]`, and `*b` for the whole. No other type is reached through so, and what a `Box` holds is not moved out through it: `b.move().into_value()` gives the value and frees the memory, where the value has a size of its own. Refused: `(*b).move()`, as [Rust's `*b`](https://doc.rust-lang.org/reference/expressions.html), after which the compiler ends a `Box` that holds nothing. A `Box` of a type that implements a trait, of a closure or function, or of an array is taken where a `Box` of the `dyn`, of the `fn` or of the slice is expected, with the same allocator: `let s: Box<dyn Shape> = Box.new(heap, circle)`. Refused: a trait that any type may be reached through, as Rust's [`Deref`](https://doc.rust-lang.org/std/ops/trait.Deref.html), whose calls no line shows.
- **A value has one owner, and the library has no counted reference**, as Rust's [`Rc`](https://doc.rust-lang.org/std/rc/struct.Rc.html) and [`Arc`](https://doc.rust-lang.org/std/sync/struct.Arc.html) are, so a signature shows who owns a value, and no library hands out a share of one. Whoever else uses the value borrows it from an owner that outlives them, which a thread's starter always does, as a thread lives no longer than the call that starts it. What threads change lies in a `Mutex` or an `Atomic`, values that end together lie in an `Arena`, and values that refer to each other name one another by an index, or by the id of a `SlotMap`, which finds nothing once its value is gone. A value that is replaced while others still use it lies in a `Leases` of `std`, which counts its uses, and whoever ends the last one of a value that is retired is given it. An `Arc` of a value that does not change is looked at again once a program needs values that share parts and end apart, as the versions of a document, or a second type that counts its uses, as `Leases` does, is written. Refused: that `Arc` now, a second way to own a thing, which libraries would then ask for and give, before a program needs it; an `Rc` beside it, whose only gain is a cheaper counter. Cost: who owns a value is decided first, an index, where it is no such id, may name what took the place of what is gone, and versions of a value that share parts of it end together, are copied, or are counted by `unsafe` code of the program's own.
- **`forget(value)` of `core.mem` takes a value whose destructor then does not run**, and any code may call it on any value but a must-close one. What is lost is memory, and no code can go wrong by memory that is kept, so it is no `unsafe fn`. So a destructor is no promise: `unsafe` code may not count on that of a value it handed out, and what has to happen is `@must_close`, as closing a file, or stands in the function that calls a closure, as `Threads.run`, which waits for its threads. Rust [came to the same](https://rust-lang.github.io/rfcs/1066-safe-mem-forget.html) after a thread's guard that could be leaked, and has no type that must be closed. Refused: an `unsafe fn`, by which a `Box` could leak nothing but what is `Copy`, and a pointer counted by its holders could stand in no cycle; a value with a destructor taken apart by a pattern in its own module, as Swift's [`discard self`](https://github.com/swiftlang/swift-evolution/blob/main/proposals/0390-noncopyable-structs-and-enums.md), which no code outside can use.
- **`wipe(&mut key, 0)` of `core.mem` has each value be the zero it is handed, also where nobody reads them after**, where the compiler may leave out other writes that nobody reads. Nothing more is promised: a value that moves leaves its bytes behind, and one in a register leaves them there. Refused: registers and the stack wiped too, as Go's [`runtime/secret`](https://pkg.go.dev/runtime/secret), an experiment on Linux alone; zeros put in with no value handed over, which are no value of every type that is `Copy`, as a reference.
- **`even_timing(|| …)` of `core.timing` runs a closure with the processor told that each instruction is to take the same time whatever its data is**, as Go's [`WithDataIndependentTiming`](https://pkg.go.dev/crypto/subtle#WithDataIndependentTiming). ARM [promises that](https://developer.arm.com/documentation/ddi0595/latest/AArch64-Registers/DIT--Data-Independent-Timing) only while a bit of the thread is set. Where the processor has no such bit, as before ARMv8.4 and on x86-64, the closure just runs. It is a plain one, which waits for nothing, as the bit is a thread's and a task goes on in another. **What `hype.crypto` does with a private key runs in it by itself**, a key made of its bytes, a signature, a secret agreed on or decapsulated, and so `hype.tls` has it, whose connection waits. The user's choice. Refused: set by each short operation with a secret, two writes of the bit each time; by the program alone, as [Go](https://go.dev/doc/godebug) and [AWS-LC](https://github.com/aws/aws-lc/blob/main/crypto/fipsmodule/cpucap/internal.h) have it, of which who does not know goes without. Cost: a cipher, a MAC and a hash are without ARM's promise where the program does not ask.
- **`Box.leak()` gives the value for as long as the program runs**, or as what the value and its allocator refer to, so none leaks out of an arena. It is the one that leaks: a `Vec` or a `String` gives its memory to a `Box` with `into_box()`, and `primes.move().into_box().leak()` is a `&[u32]`. Refused: a `leak` on each container, the same few lines of `unsafe` code in every one; a `&mut`, as Rust's, which [data of the program](#data-known-at-compile-time) cannot be.
- A must-close value ends by being taken apart with a pattern, `let File(fd:) = self.move()`. Only code where every field is visible can write that, with `..` too, the type's own module unless its fields are marked, so the type's author writes the function that closes it. As [Austral](https://austral.github.io/spec/spec.html) consumes a linear value. Refused: a `.forget()` in the type's module, a third operation beside `.move()` and `.drop()`.
- A value handed on where a function succeeds is closed by hand where it fails: `check(&file) catch e { file.move().close(); fail e }`, on lines of its own, as a `defer` would close it on both ways. Refused: [Zig's `errdefer`](https://ziglang.org/documentation/0.17.1/#errdefer), a second rule of what a block's end runs, which has to say too whether a `Result` that a block ends with has failed. A file left open is an error without it, so it would save lines alone, and few: of 26 places in the library that close by hand and then fail, 9 make another error first and need the `catch` still, and two functions alone do it more than once.
- `defer` postpones a call until the block exits, including exits through `?` and `fail`. The whole call runs there, its arguments too, the last `defer` first and before the block's variables end. A deferred call cannot leave its block: a `break`, `continue` or `return` in it is an error, and so is a `?` or a `fail` in what it is given.

```
mut n = 1_i32
defer Out.print(n)               // 2: `n` is read as the block ends
n = 2
```

```
fn read{Fs}(heap: Heap, path: &Str) -> Result<Config, Error> {
    let f = File.open(path)?
    defer f.move().close()
    parse(&f.read_text(heap)?)
}

fn bad{Fs}() -> Result<(), Error> {
    let f = File.open("a.txt")?
    Ok(())
}                                // error: f is neither closed nor passed on

@must_close
struct File { fd: i32, fs: &dyn Fs }

impl File {
    fn open{Fs}(path: &Str) -> Result<File, IoError> from Fs {
        Ok(File(fd: Fs.open(path)?, fs: Fs))
    }

    fn close{Fs}(self: Self) {
        let File(fd:, fs:) = self.move()    // takes the value apart: nothing is left to close
        fs.close(fd)                        // the one that opened it
    }
}
```

### Threads and async

- A thread lives no longer than the call that starts it. Threads run the closures handed to one function of `std.threads`, which returns when every one has ended: `Threads.join(|| left(&a), || right(&b))` gives what the two gave, as `left` and `right`, and `Threads.each(&mut chunks, |c| step(c))` calls its closure with each item. The closures borrow what they capture, as any closure passed to a function does. Refused: a detached thread beside it, a second kind that owns all it captures.
- `Threads.join` and `Threads.each` are [functions of the library's effect](#side-effects) `Threads`, which has one operation: `Threads.run(count, job)` calls `job` with each number below `count`. Refused: `join` and `each` as operations, which are generic, so no table would hold them and there would be no `dyn Threads`.
- The closures of one call may run one after another, in any order, so none may wait for another. No more threads run than the machine has processors, and what finds none free runs on its caller, as in [rayon](https://docs.rs/rayon/latest/rayon/fn.join.html): `join` inside `join` stays bounded, and the interpreter, which has one thread, runs a program right. Refused: a thread for each closure, as Rust's [`thread::scope`](https://doc.rust-lang.org/std/thread/fn.scope.html), where a parallel sort starts thousands. Cost: a loop that serves for the program's life may keep its neighbour from running, and belongs to `Tasks`.
- A value moves to another thread where its type is `Send`, and two threads share a `&` to it where it is `Sync`. The compiler derives both from a type's fields: a raw pointer is neither, and with `&` read-only every other type is both. A derived struct has the fields its arguments give it, so with a parameter for one neither is known. A type built on raw pointers states them itself, `unsafe impl Send for Arena {}`, as both are an `unsafe trait`. Refused: one trait for both, where an arena a thread does not compile, as an arena moves and is not shared.
- A type that hides what it holds, a `fn(...)` type or a `dyn Trait`, is neither unless it says so at its end: `f: &fn(&mut T) + Sync`, `Box<dyn Shape + Send>`, `Box<async fn{dyn Net}(&Request) -> Response + Send + Sync>`. Only these two traits follow a `+` there, and a value is given where such a type is expected only if it is so itself. `Threads` and `Tasks` declare their closures this way. Refused: a marker before the type; every such type both, which refuses a closure that pushes to an arena.
- **Every effect is made for sharing**: its operations take `self: &Self`, so an implementation is reached from several threads through a `&`, and is `Sync`. What a closure holds for an effect is `Send` and `Sync`, so a thread's closure uses any effect, and one passed to an operation may use that effect: threads start threads. The user's choice. Refused: effects whose operations take `&mut Self` beside them, for the first thread alone, a second kind with rules of its own for closures and handles, which one effect of the library had; a thread's closure with no effect, where no server gives a thread to a connection. Cost: a clock made for a test counts in an `Atomic`, the list of the program's arguments, made at the first call, needs a lock, and [what belongs to the first thread](#threads-and-async) is asked for as the program runs.
- State that several threads change lies in a `Mutex<T>` of the library, entered by a closure: `counts.lock(|c| c.push(x))` holds the lock for the closure and no longer. `lock` declares no effect, so an effect's implementation may hold a `Mutex`. A closure that locks the `Mutex` it is called by never returns or ends the program, by the system, and the interpreter reports it. Refused: a panic there, which takes the number of the thread at each lock; a guard, a lock held to its block's end and a type that is `Sync` and not `Send`; channels alone, where a counter is a thread and a protocol. Cost: no lock spans two statements.
- `Atomic<T>` of the library is a number of 32 or 64 bits, a `bool`, or a type that says how it is a `u64`, which several threads change through a `&` with no lock: `next.add(1)`. Every operation runs in one order for all threads, as in [Go](https://pkg.go.dev/sync/atomic). `add` panics where the sum does not fit, as `+` does. Refused: `Mutex` alone, where a shared counter takes a lock; an order of memory at each call, as Rust's, wrong in ways no test shows; `add` that wraps, the one place where an overflow would pass unseen.
- `Once<T>` of the library is a value that the first thread to ask for it makes, and that changes no more: `table.get_or_make(|| made())` gives a `&T`, for which others wait while it is made. As Rust's [`OnceLock`](https://doc.rust-lang.org/std/sync/struct.OnceLock.html), Go's [`sync.OnceValue`](https://pkg.go.dev/sync#OnceValue) and C++'s [`call_once`](https://en.cppreference.com/w/cpp/thread/call_once). A closure that asks the `Once` it makes the value of never returns or ends the program, as one that locks its own `Mutex`. Refused: a value that one thread sets and others wait for, as the locks of macOS and Windows are given back by the thread that took them, so it needs a thing more of each system.
- A function that may wait is declared `async fn` and called with `.await()` after the call, inside another `async fn` or an `async` closure only: `let page = fetch(url).await()`. The call gives no value to hold: it is awaited where it is written. To the checks of moves and borrows it is a call as any other. Refused: one kind of function over effects that wait, as Go and Zig's `Io`, which needs stacks switched as the program runs; a future as a value, as Rust, which needs `Pin` in a language with no lifetime to write; no mark at the call, as Kotlin, by which no line shows where a task may be stopped.
- Nothing waits in a plain closure or in a `defer`. So no lock is held across a wait, and what a block's end runs does not wait. Refused: a `defer` that waits, as Swift has [since 6.4](https://github.com/swiftlang/swift-evolution/blob/main/proposals/0493-defer-async.md): in a stopped task it returns at once with its work not done. It can be allowed later, and breaks nothing.
- `.await()` is of the one call right before it, and stands where the wait happens: `Net.read(s, &mut buf).await()?` waits, and the `?` takes the result. It is a form of the language and no method: `await` is a keyword, and in parentheses it takes nothing. An `async` call without it is an error, and so is it after anything else. Refused: `await` before the call, as in [Swift](https://github.com/swiftlang/swift-evolution/blob/main/proposals/0296-async-await.md), one word over every call to its right, where a wait inside a chain needs parentheses; `.await` with no parentheses, as in [Rust](https://boats.gitlab.io/blog/post/await-decision/), which reads as a field. Cost: it looks like a method of a value, and there is none.
- Several run at once through an operation that takes `async` closures and returns when all have ended, `Tasks.join(async || fetch(a).await(), async || fetch(b).await()).await()`. It gives both results, whether one failed or not. `Tasks.race` gives both too, once the first to end has had the other stopped: nothing is discarded, so either may be must-close. Refused: the first result alone, as Tokio's `select!`. Cost: the caller looks at both, and is not told which was first.
- `Tasks.each(heap, 10_000, async || next(&listener).await(), async |stream| serve(stream.move()).await()).await()` runs as many tasks as there are items, 10,000 at once and no more. The first closure waits for the next item in the task that called, and `None` ends it; the call returns once every run has ended. An item may be must-close.
- Tasks hand each other values through a `Channel<T>` of the library, a queue of a fixed length: `send` waits where it is full and `receive` where it is empty, and after `close` it gives what is left, then `Err(ChannelError.Closed)`. Refused: a queue with no bound.
- A task may run on any thread: the library's loop runs tasks on as many threads as it has, and a task goes on after a wait on whichever is free. One that another task wakes goes on on that one's thread, once it waits or has done 8 more operations: so one that computes for long after it woke another holds that one up. So a closure handed to `Tasks` is a thread's closure: what it captures is `Send`. The task of `main` stays on the thread the program starts on. Where every task waits for another, the program panics, as Go's does.
- What goes into a task is `Send`, and what is made in it is not asked. A closure's captures are, and so is what one task gives another. All else a task holds was made in it and goes with it to the next thread, so an arena, a raw pointer or an unmarked `dyn` is held across an `await` with no word. Refused: each value held across an `await`, as Rust, by which safe code is an error, and [an edit of a body fails a caller](https://rust-lang.github.io/rfcs/3654-return-type-notation.html).
- This is sound as a task is a thread to the rules, and the system's threads are what runs it: it does one step after another, and hands them on under a lock. `Send` says that owning a value does not depend on which thread does ([RustBelt](https://plv.mpi-sws.org/rustbelt/popl18/paper.pdf), 1.2 and 4.1), so nothing may tell a task from a thread: safe code asks nothing of the thread it is on, and there are no thread-locals and no globals, now or later. What the library does that stays on one thread, as a lock given back, is in a plain function, which no wait parts. What another library binds to the first thread, as windows, is reached through an effect whose operation panics in all but the task of `main` on that thread, on every system alike, and gives a value that is not `Send`: a task that is on that thread by chance may go on on another.
- A task has no stack of its own. The compiler keeps what an `async fn` holds across an `await` in a value of a size it knows, inside its caller's, so a task costs what its locals take.
- An `async` closure is one value: its captures and the state of its run. Its type is `async fn(A) -> R`. It runs one call at a time, so it is called by value, through `&mut` or in a `Box`, never through `&`. A call in a `Box` changes nothing a program sees, so the `Box` needs no `mut`. An `&async fn` is taken by the library alone, which gives each run room of its own, so that one closure runs several times at once. Refused: a call of one in any body, whose frame would need room of a size nobody knows there. A function that a `comptime` value runs holds none, as its size is known once every function is checked. A trait's method and an effect's operation may be `async fn`, and the impl says `async` too.
- An `async fn` that reaches itself is an error. The call is made through a boxed closure, which holds the state in memory of the allocator's:

```
async fn crawl{Net}(heap: Heap, url: &Str, depth: u32) {
    if depth == 0 { return }
    let page = fetch(url).await()
    for link in page.links() {
        let next = Box.new(heap, async || crawl(heap, link, depth - 1).await())
        next().await()
    }
}
```

- `main` may be an `async fn`, and so may a test: the program's entry runs it on the library's loop. A function that is not `async` starts no `async` one, so a program that waits anywhere has an `async fn main`.
- What waits on others is `async`, with no plain twin. `Fs`, `Out`, `Env`, the clock's `now`, the standard input and a child process are plain, and are called from `async` code as from any. A long read leaves the loop by `Tasks.blocking(|| load(path)).await()`, which runs a plain closure on another thread. Refused: a child process that is `async`, by which a program that runs one command has an `async fn main`. Cost: a child waited for in `async` code holds a thread.
- A task is stopped by its own waits. `Tasks.timeout(d, async || fetch(url).await()).await()` and `Tasks.race(a, b).await()` mark a task stopped, and from then on each operation that waits in it returns an error at once, as `Err(NetError.Stopped)`. The task leaves by `?` as on any failure, closing what it must, and the operation that stopped it returns when the task has ended. A closure given to `timeout` gives a `Result`, and `timeout` gives the same: an `Ok` however late, and `TimedOut` for an error that comes once the time is up. Refused: the task's state dropped at its wait, as [Tokio](https://tokio.rs/tokio/tutorial/select), under which no must-close value is held across one; a deadline passed by hand, as Go's `context`. Cost: a task that never waits is not stopped, and delays what stopped it.
- An awaited operation of an effect under `dyn` allocates nothing: it takes the room of the largest implementation the program puts in force. A run that would so hold itself is an error of each package that reaches it with what it depends on, whatever else is checked beside it, as packages that are checked together are no one program. Refused: all of them taken for one, by which what a member of a workspace is told depends on the others. A trait with an `async` method is no `dyn`, as one with a generic method is not: a generic stands in, or a boxed closure, `Box<async fn{dyn Net}(&Request) -> Response>`. Refused: such a method left out of the table, by which the error stands at a call and not at the type. Refused: a size that grows with implementations far from the call.

### Unsafe code

- All language guarantees hold for code without `unsafe`. Inside an `unsafe` block the author is responsible for them.
- An external function is declared with the effects its author assigns to it. The compiler takes this on trust.
- A package must allow `unsafe` in its manifest (`has_unsafe: true`); otherwise it is a compile error. **One that says so and has no `unsafe` code is an error too**, whichever target its code is for, so nobody grants it for nothing. The user's choice. Refused: read off the code, as effects are, by which `unsafe` enters a member of a workspace with no word of it.
- The package being built lists by name every other package of its build that may have `unsafe` code, `allow_unsafe: ["mona.sqlite"]`, those it reaches through others too; one with `has_unsafe: true` that is not listed is an error. An effect touches the world in `unsafe` code alone, so the list is of all that does. It is read as `pins` are: only in the manifest of the package being built, never in a dependency's, and for a member in its workspace's file alone. The members of that workspace are not listed, as their own word is written in the same repository. A name in the list that the build does not reach is no error, as a build of one member does not reach all that its workspace lists. A name says nothing of who wrote a package, so one that is fetched is granted only where a dependency of a member, the workspace or a pin names its repository too. Refused: the name alone, by which a dependency that takes the name from another repository takes the grant with it; a grant in each dependency's entry, by which a dependency trusts for its user; the package's own word alone, which an update may change unseen; `trusted`, as Bun's [`trustedDependencies`](https://bun.sh/docs/install/lifecycle), which does not say with what, where [Cackle](https://github.com/cackle-rs/cackle/blob/main/CONFIG.md) says `allow_unsafe`; a warning, which [pnpm](https://pnpm.io/settings/build) gives only where it is told not to fail the install. Cost: a dependency that is new far down stops a build until it is listed.
- The package being built says too which other package may use which effect, `allow_effects: (Fs: ["mona.toml"], Net: ["mona.http", "mona.dns"])`, as a signature and a call tell the caller and not the program: where a package further down starts to send what it parses, the calls that stop are of the package between, whose author may add the name. A name covers each effect that has it, whichever package declares one. Every effect of another package is listed, so nothing has to say which are harmless, and for one with `unsafe` code too, so a new version that openly starts to use `Net` stops the build. The rest is as `allow_unsafe` has it. A grant is of the whole effect, as a folder or an address in the list would have to be held by the implementation as the program runs. Refused: a line for each package, as [Cackle](https://github.com/cackle-rs/cackle/blob/main/CONFIG.md), where who uses the network is found by reading every line; a grant in each dependency's entry, as [Blood](https://github.com/anomalyco/blood/blob/dev/docs/guide/packages.md), where a package further down has none; a word of the package's own manifest beside, which would have to be held to its code. Cost: a package with three effects stands in three lists, an HTTP client is listed for `Tasks` beside `Net`, and lists too long are not read.
- **What counts is each use in a package's code**, of an effect it does not declare itself: an operation, a call of what uses the effect, such a function named as a value, and a call through a reference, under a `with` as well, as a handle asks the implementation that made it. A generic function whose body is each instance's own uses what it declares. What stands under `@when(test)` counts, and so does code for another system or an option that is off, so the answer is the same on each machine and for each command; a dependency's `test` and `bench` do not, as nobody else runs them. Refused: the effects its functions declare, by which a closure written for another package's type [uses one that no signature of its package has](research/2026-12-24-what-a-dependency-may-use.md#what-bounds-a-package-with-no-unsafe-code); what the program reaches, as Cackle, by which an edit of the program asks for a new grant and a library checked alone has no answer. Cost: a package is listed for a function nobody calls.
- **All the grants that are missing are one error, which gives the lines of `allow_unsafe` and `allow_effects` to paste**, as they are to stand. The user's choice. Refused: an error for each, 15 for a small server.
- A listed package that is in the build and does not use the effect is a warning, given where the program has no error: the grant waits for a version that does. Cost: a workspace of which one member is built hears nothing of a package that member does not reach.
- The list promises nothing of a package with `unsafe` code, which goes around it, nor of what a package computes: a wrong result, or an address it hands to a package that may use `Net`. `Fs` and `Processes` are each as good as everything, as who writes files can write a start-up script.
- A function of a library is declared only in such a package, as its signature is taken on trust, and called only in an `unsafe` block.
- A function that is safe only under a condition is an `unsafe fn`: declared only in such a package and called only in an `unsafe` block. Its body is ordinary code, with `unsafe` blocks of its own. A trait's method may be one, and its impl then says so too: an allocator's `free` is.
- A trait that asks of its implementer what no check finds is an `unsafe trait`, and each impl of it an `unsafe impl`, both only in such a package, as in [Rust](https://doc.rust-lang.org/reference/items/traits.html#unsafe-traits). So `unsafe fn` says what a caller answers for, and `unsafe trait` what an implementer does. `Alloc`, `Send` and `Sync` are such: safe code writes to what an allocator gives, and relies on it to be as large and as aligned as asked, apart from every block in use, and to stay there until `free`, wherever the allocator moves, as Rust's [`Allocator`](https://doc.rust-lang.org/std/alloc/trait.Allocator.html) has it. An `unsafe impl` of any other trait is an error. Refused: an `unsafe fn free` alone, by which a safe impl gives one block twice and safe code breaks.
- A raw pointer, `*T` or `*mut T`, is copied, owns nothing and holds no loan. A `&T` or a `*mut T` is taken where a `*T` is, and a `&mut T` where either is. What one points to is read and written only in an `unsafe` block, and through a `*T` it is only read. The library's `p.add(n)` and `p.sub(n)` are `unsafe fn`s that move a pointer by `n` values, within what it points into or to the place past its end; `p.cast()` makes it a pointer to another type. `p.read()` takes the value it points to and `p.write(x)` puts one there, neither of which ends what the place held: a container built on them says itself when a value ends, with `p.drop_in_place()`. `p.size_of_value()` and `p.align_of_value()` measure what a `*mut T` points to where its type states no size. `slice.from_parts(p, n)` is the slice of `n` values from `p` on. `size_of<T>()` and `align_of<T>()` give a type's size and alignment. Refused: a `*mut T` moved as a `&mut T` is, which no check holds past the first method that returns one.
- **A raw pointer to a value in no place is not kept past the statement the value ends with.** `take(&make())` gives a call one, and `let p: *Info = &make()`, `Block(info: &INFO)` as a function's result, where `INFO` is [of a type that is not `Copy`](#data-known-at-compile-time), and `block.info = &INFO` are errors that say where the value ends: it was a pointer into a stack that is gone, which a system read a second later. It is followed through names, structs, variants and arrays, and not through a call, so of `make().as_ptr()` and `same(&INFO)` nothing is said, and `unsafe` code sees to those. Refused: a warning, as rustc's [`dangling_pointers_from_temporaries`](https://doc.rust-lang.org/rustc/lints/listing/warn-by-default.html#dangling-pointers-from-temporaries), which tells of what some methods give and [not of `&make() as *const _`](https://doc.rust-lang.org/nightly/nightly-rustc/src/rustc_lint/dangling.rs.html), as no program wants such a pointer; the same of a variable, which a program may take out of a list before the variable ends; a constant that lasts by [what its type holds](https://doc.rust-lang.org/reference/destructors.html#constant-promotion), by which a field added deep in it changes whether a pointer is good.
- **What has no byte is at no place of its own**: a `&` to a field or a local of such a type is an address that it could be at, and no pointer made of it reaches what is around it. Rust [says the same](https://doc.rust-lang.org/std/ptr/index.html#safety) of an access of no byte. `&*p` is `p` for each type, so a handle of C may be a pointer to a struct of no field.
- **A raw pointer is never null, and one that may be missing is an `Option<*T>`**, which is one word with 0 for `None`, as [Zig](https://ziglang.org/documentation/master/#Optional-Pointers) has it. `ptr.from_address(n)` gives an `Option`, `None` of 0, and `ptr.dangling()` a pointer to no value, as an empty list has. Refused: a second type that is never null, as Rust's [`NonNull`](https://doc.rust-lang.org/std/ptr/struct.NonNull.html), by which each container has to choose; null in every raw pointer, by which an `Option<Box<T>>` takes a word more. Cost: a C function that may give null has to be declared so, and one that is not and does is undefined.
- **Behind a `&` nothing changes but what a `Mutex`, an `Atomic` or a `Once` holds**, each in a `Shared<T>` of `core`, which the compiler knows and no other package names, and a write there by `unsafe` code is undefined, through `p.cast_mut()` too, as it is in [Rust](https://doc.rust-lang.org/reference/behavior-considered-undefined.html) outside an `UnsafeCell`. A type that changes what it owns while it is lent by `&` keeps a `*mut` to memory of its own, as `Arena` does. Refused: any such write, which gives up for good what a compiler may take from a `&`; a type for such a field that any package may use, as `UnsafeCell`, until one needs it, as it can be added later. Cost: that memory is allocated, and no check finds a write that breaks the rule.
- Memory that two threads reach, and one of them writes, is read and written by the atomic operations or under a lock. An ordinary read may be done once for several, and an ordinary write left out where nothing in its thread reads it, as in [C and C++](https://en.cppreference.com/w/c/language/memory_model). Safe code cannot do otherwise, as `Sync` has it.
- A function of a library is one, and is written `unsafe extern fn`: a call needs an `unsafe` block exactly where the declaration says `unsafe`. Refused: `extern` that implies `unsafe`, two cases in the rule for which call needs a block.
- The library reaches Linux through `syscall`, a function of its own that the compiler supplies, callable only in `unsafe` code, whether or not the program loads a library. The executable holds no outside code. Refused: the C library's calls in a program that loads it, a second way to the same end; the kernel's own code in the program's memory, the vDSO, by which it tells the time in 11 ns: a system call takes 91.
- An `unsafe extern fn` names a function of a C library. On macOS and on Windows it is one of the system's library, `libSystem` and `kernel32.dll`, which the loader binds, and this is how the library reaches both. On Linux a call of one that names no library is an error at `hype build`, as no one library is the system's there. Refused: `libc.so.6` for it. Cost: a function of both C libraries is declared once for macOS and once for Linux. A `syscall` is such an error on macOS and on Windows.
- `unsafe extern "ws2_32.dll" fn WSAGetLastError() -> i32` names another library, by the whole name of its file, as [Zig's `extern "ws2_32" fn`](https://ziglang.org/documentation/master/#Functions) does. The program loads it only where it reaches a function of it. The name is what the system's loader takes: on Linux a file's name, `libsqlite3.so.0`, or a path, `$ORIGIN/libfoo.so` for one beside the executable; on macOS a path, `/usr/lib/libsqlite3.dylib` or `@executable_path/libfoo.dylib`, as nothing looks a bare name up there. `hype build` does not ask whether the library is there, as it builds for other machines: the loader says what is missing. Refused: a marker, `@library("...")`, as a marker does not change the code it is on; one name for all the functions of a file, where a declaration no longer says whose it is; a list of libraries a name is looked up in, where a misspelled name is found only there.
- A program for Linux that calls a function of a library is started by a C library's loader: glibc's, and musl's with `--target x86_64-linux-musl` or `aarch64-linux-musl`. Nothing else differs, `target.os` is `Linux`, and `libc.so.6` stays the name to write, as [musl answers to it](research/2026-12-24-c-musl-paths-case-bench.md#musl). A program that calls no library is the same file and runs on every Linux. With no `--target` it is for musl where musl's loader is on this machine and glibc's is not, so `hype run` and `hype test` work on Alpine, as [Zig](https://github.com/ziglang/zig/blob/0.14.1/lib/std/zig/system.zig) looks too. Refused: glibc always, by which a program that calls C never starts there; a `--target` for `run` and `test`, typed each time. Cost: one command names another loader on another machine. musl looks for a library beside the executable, `$ORIGIN/libfoo.so`, by the name of its file, after the folders of `LD_LIBRARY_PATH`, so two libraries of one file's name are an error there at `hype build`. A function that only glibc has is found missing by the loader. The loader looks a name up in every library of the program, so one name from two libraries is an error at `hype build`. A name has no version, so it is glibc's oldest. Cost: on x86-64 a few functions behave as in 2002.
- A program that calls C ends as a program of C does: the libraries' own ends run after `main`, and what `printf` holds is written. A panic ends it at once, as C's `abort`, and what C holds is lost. Refused: the libraries' ends after a panic too, while other threads still use them.
- **An `extern fn` with a body is a function that C calls**, and `extern fn(A, B) -> R` is its type, a pointer of 8 bytes. It takes and returns what a function of a library may, and has no type parameters and no `...`. A name of one, as an argument for `qsort`, is such a value, which is copied and is `Send` and `Sync`; a function of a library is one too, and no `comptime` value holds one. Refused: a closure in its place, which is two words where C has room for one: what it would hold goes through the pointer that C hands back, as its libraries have one for that.
- **It is written `unsafe extern fn` where it trusts what it is given**, as an order for `qsort` does, and `extern fn` where any call is right. Both are values of the one type, and to call such a value is `unsafe`, as C may have given it. One that may be missing is an `Option<extern fn(...)>`, whose `None` is C's null.
- **No effect is in force in it but by a `with` of its own**, as C hands it no implementation, so `Out.print` by name is an error there. One that asks an effect through a reference it is handed names it in braces, and who names it as a value has that effect in force, as if calling it: the type has no effects. Refused: the implementation in force where it is named, which C has no place to keep. Else C is a way around effects.
- **A panic in it ends the program, as everywhere**, so nothing unwinds through C. C that jumps over it, by `longjmp` or an exception of C++, is undefined, as what it holds never ends. It may run on a thread that C started, as nothing of the language's is kept by thread. Cost: a full stack is not told of on such a thread.
- **`unsafe extern "libc.so.6" let stdout: *mut u8` names a variable of a library**, and `mut` in the place of `let` one that the program writes. Its name is the place that a `*T` or a `*mut T` points to, so it is used only in an `unsafe` block, and what the library changes is seen as through any pointer. It is of a type that a field of a `@layout(c)` struct may be, and is named by the rules of a library's function. The program reads its address from the loader's table, so nothing of the library is copied into the executable. Refused: a function that gives its address, by which the loader is asked at run time. Cost: a variable that a library has for each thread, as `errno`, cannot be named, and one that is gives a wrong address with no error: it is reached by C's function, `__errno_location` on Linux, `__error` on macOS, `_errno` on Windows.
- `target.os` and `target.arch` of `core`'s module `target` are what the program is built for, two `comptime` bindings: `comptime match target.os { .Linux => ..., .Macos => ..., .Windows => ... }`, where a system the language gains later is an error until it has an arm. Code for each system is a module like any other, checked on every machine. Refused: an attribute on an item, as Rust's `#[cfg]`, or a file's name, as Go's `_linux.go`: a machine then checks no system's code but its own; `target()`, a call that gives a struct, as nothing is computed; `Target.os`, a constant that belongs to a type, a feature of the language for one use.
- An external function takes and returns only what C has too: numbers, `bool`, raw pointers, an `extern fn(...)`, an `Option` of a pointer or of an `extern fn(...)`, whose `None` is C's null, and a struct marked `@layout(c)`. It may return nothing, or `Never`.
- A function of a library whose last parameter is `...` takes more arguments, as C's `open(path, flags, ...)`: each an `i32`, `u32`, `i64`, `u64`, `isize`, `usize`, `f64`, a raw pointer, an `extern fn(...)` or an `Option` of either. It is called by its name alone.
- **A struct marked `@layout(c)` is passed by value as each system's C passes one**, to a function of a library, to one that C calls, and back. Refused: by a pointer alone, by which a library that takes structs, as raylib's, needs a wrapper in C. Not past a `...`, until a program needs it, nor a union, which by a pointer is an array of its size. Cost: C's rule differs from system to system, so the compiler has one for each.
- `unsafe` code may rely on a struct's layout only where the struct is marked `@layout(c)`: its fields lie in the order written, as C lays them out, and are numbers, `bool`, raw pointers, `extern fn(...)`, an `Option` of either, arrays of them and structs so marked. The layout of any other type is the compiler's. Refused: the order promised for every struct, as Go does, after which the compiler can never move a field.

```
unsafe extern fn write{Out}(fd: i32, buf: *u8, len: usize) -> isize

unsafe {
    let p: *mut u8 = raw_alloc(64)      // raw pointers
    *p = 1
    write(1, p, 64)                     // a call of a library's function
}
```

## Basics

### Syntax

- A source file and a manifest are UTF-8, and `hype fmt` ends each with one line end. A character nobody sees is an error, in a comment and a text too, as by it a file reads as another than it is: one that turns the direction of text, U+202A to U+202E and U+2066 to U+2069, as [Rust denies](https://doc.rust-lang.org/rustc/lints/listing/deny-by-default.html#text-direction-codepoint-in-comment) them for [CVE-2021-42574](https://nvd.nist.gov/vuln/detail/CVE-2021-42574); a control character but a tab and a line end, a carriage return alone among them; and a byte order mark. A text writes one by its escape, `\u{202E}`. `hype fmt` takes a mark at the start away, and leaves the others, which may be part of what a text says. Cost: a comment in Arabic or Hebrew does without them. Refused: passing over a mark at the start, as Go, Rust and Zig do, by which two forms of a file are right.
- There are no semicolons: a statement ends at the end of a line whose last token can end one: a name, a literal, `)`, `]`, `}`, `?`, `break`, `continue` or `return`. A line that ends with anything else continues: an operator, a comma, `=`, `=>`, `->`, `:` or an open bracket.
- A line that starts with `.`, `)`, `]` or `>` continues the line before it, the last as it closes a list of types on a line of its own. An `else` starts no line: it follows its `}`. Refused: [Go's rule](https://go.dev/ref/spec#Semicolons) alone, where the last argument of a call closed on its own line needs a comma.
- A comment runs from `//` to the end of its line. Lines of exactly three slashes, `///`, document the item, field or variant that follows them, and `//!` lines at the top of a file document the module; their text is Markdown. Each stands on a line of its own, and a `///` stands above the attributes of what it documents. A `///` with nothing to document is an error. There is no other form. Refused: `/* */`, where a missing end hides the rest of the file; the comment above an item as its documentation, as Go, where one that lost its item is not seen.
- Operators and their precedence are Rust's, without `as`. Comparisons and ranges do not chain: `a < b < c` and `a..b..c` are errors. Refused: Go's five levels, where `a + b << c` groups unlike C; mixes that need parentheses, as Carbon, a table of pairs in place of one order.
- An assignment gives no value: it is a statement, or all that an arm, a closure or a `defer` does. `a = b = c`, `if a = b { }` and `f(a = b)` are errors. Refused: an expression of type `()`, which no place takes to a purpose.
- **What reads in two ways is an error that shows the parentheses.** `!a == b` and `!a is P`, by Rust's order `(!a) == b`; `x else a || b`, as the fallback goes to the end; `let Shape(size:) = x else { return }`, whose pattern takes every value, so the `else` is of an `Option`, `let Shape(size:) = (x else { return })`; and an operator, a `.`, a `?` or a call after the `}` of an `if`, a `match`, a `catch`, a loop or a block, which a reader takes for the start of the next thing: `(match k { … }).len()`, or a `let`. An `unsafe { … }` goes on, as it is written around the smallest part. Refused: the order alone, which each reader has to know.
- **What says nothing is an error**, so a thing has one spelling: parentheses around the whole of a condition, a pattern or a type, or around others; `--x` and `!!x`; `-> ()`; `use a.{b}`; `while true`, which is `loop`; `let mut`, which is `mut`. A head in parentheses that ends with a block or holds an `else` or a `catch` keeps them. **A block of one expression is written in one way too**: bare after `=>`, `.Red => return None`, an assignment among it; after the `else` of an `Option` a value bare, `else 0`, and what leaves in braces, `else { return None }`; after `catch` in braces, `catch _ { 0 }`. The branches of an `if` have braces always. The user's choice. Refused: warnings, or a formatter that takes them out, by which both forms are right to a reader, as `gofmt -s` and Clippy have it. Cost: a program that writes programs has to leave them out too.
- The last expression of a block is its value.
- What is written first runs first: the operands of an operator, the arguments of a call and the fields of a struct value are evaluated left to right. `a += b` reads `a` before `b` runs, as `a = a + b` does. An index is checked against what stands there once all of the place is evaluated: in `xs[0][{ xs = &short 2 }]` the position 0 is checked again in the new `xs`. Refused: Rust's order of an assignment, the right side before the place, a second order for one operator.
- A value cannot be lost silently: an unused result is a compile error. It is discarded only explicitly, with `.drop()` or `let _ =`. **A `&mut` that a call gives may be left**, as it is lent and nothing is lost with it, so a builder that changes itself is written `if wide { b.size(800, 600) }`, of a `fn size(self: &mut Self, …) -> &mut Self`, as Rust's [guidelines](https://rust-lang.github.io/api-guidelines/type-safety.html) prefer them. Refused: the error there too. Cost: nobody tells of a `&mut` that was to be written to. A statement's value must be `()`, and so must the last expression of a block whose own value is dropped: a function that returns nothing, a loop's body, an `if` without `else`.
- **A name of a `Result` that nothing reads is a warning**, as an error in it is lost with no word: that of a `let` or a `mut`, which a later one of its name may hide, of a pattern or a loop. To be assigned to is not to be read. `let _ = save()`, `save().drop()` and `catch _` lose it on purpose. A parameter is no such name, as the caller chose what it holds. Refused: an error, as what is half written has many; a warning at every name nothing reads, as Rust, which is told too of what is kept for its end alone.
- Names are always accessed with a dot.
- **A name is ASCII letters, digits and `_`, and starts with no digit**, so no two that look alike differ, as a Latin `a` and a Cyrillic one do. A text, a character and a comment hold any character. Refused: letters of every script, as [Rust](https://doc.rust-lang.org/reference/identifiers.html) and Go, with rules of what is one name and lints for look-alikes. Cost: nobody names a thing in a language of their own that writes with others.
- **Code nests 256 levels deep at most**, brackets, blocks and types alike, and a file with more is an error, so no file makes a compiler run out of stack. A type nests 512 deep at most with what its names stand for, and is written with 65,536 types, and a trait builds on 1,024 traits, counted with their arguments. A chain of one operator or of calls, `a + b + c`, is as long as it likes, up to 16,384 links in one another, past which what walks it could run out of stack too.
- A fallback in a condition takes parentheses, `if (flag else false) { }`, as the `{` after it is read as the body's.
- **Each bracket has one job**: `( )` holds values, `{ }` a body or a set of names, as `use net.{Net, Address}` has it, `< >` types and what else a generic takes, `[ ]` the elements of an array and a place in one. So `x[i]` is always a place, and what an array in a field holds is called as `table.each[1](4)`.
  Parameterized types are declared only as generics. Refused: types in `[ ]` too, as Go and Scala write them, by which a reader and each stage of a compiler sort out what a bracket holds. Cost: a `<` may be "less than".
- **A `<` after a name opens a list of types where a `>` closes one that is followed by a `(`, a `.`, a `{`, or by what no operand starts with**: a `)`, a `]`, a `}`, a `,` or the end of the line. Anything else is "less than". [C#](https://github.com/dotnet/csharpstandard/blob/draft-v8/standard/lexical-structure.md#625-grammar-ambiguities) decides by the token after the `>` too, by much the same list.
  Comparisons do not chain, so only a comma makes a text that both could be: `g(a < b, c > (d))` is a call of `a`, and an error that says to put the comparison in parentheses. Refused: a mark before the list, as Rust's `::<`, a second way to write arguments; the space before the `<`, by which `i<n` is an error.
- **A comparison or a shift among type arguments takes parentheses**, `Array<u8, (N >> 1)>`, so a `>` always closes the list, and `Vec<Vec<u8>>` two.
- The last type parameters of a struct or an enum may have a default, `struct Vec<T, A = Heap>`. A type written with fewer arguments takes it, as `Vec<String>`; in an expression an omitted argument is found [within the statement](#bindings): `Vec.new(&arena)` is on that arena, and what it holds is said by the type of the place it is given to. The impl of a trait's function called on the type states it too, as `Vec<u8>.made(heap)` where `Made` is implemented for `Vec<T>`; where several impls may be of the type and differ in the argument, it is written. Refused: a default taken in expressions too, where `Vec<i32>.new(&arena)` is a mismatch and `Vec.new(&arena)` is not.
- The type of a field writes out an argument whose default gives or takes another parameter through a `fn`: `Deferred<i32, &fn() -> i32>` of `struct Deferred<T, F = &fn() -> T>`. Refused: the default there, as which lifetimes the `T` brings into the `fn` is not known while the fields are read.
- A fixed-size array is an ordinary generic, `Array<T, N>`. A slice is written `[u8]`, a literal `[1, 2, 3]`. A reference to an array is taken where one to a slice is expected: `total(&buf)`, `sum(&[1, 2, 3])`. Refused: `&buf[..]` at each call, as Go's `a[:]`.
- **So is a `&Vec<T>` taken where a `&[T]` is stated, a `&mut Vec<T>` where a `&mut [T]` is, and a `&String` where a `&Str` is**, at an argument, a field, a result and an annotation, whose type is written. Any type may have it, by the library's trait `View`, which has an `@unsized type Of` and a `fn view(self: &Self) -> &Self.Of`, and by `ViewMut`. It is done once, not through a second such type, and never finds a method, a field or an operand of `==`, before which `.as_str()` and `.as_slice()` are written. As at Rust's [coercion sites](https://doc.rust-lang.org/reference/type-coercions.html#coercion-sites). The user's choice. Refused: `.as_slice()` at each place, where an array has none; the operands of `==` too, a rule for comparisons alone. Cost: a call that no line shows.
- A `{` after an expression always opens a block: a struct value is written with parentheses, `Point(x: 0, y: 0)`. Refused: `Point { x: 0 }`, which needs parentheses in a condition, as in Rust; `Point(x, y)`, which reads as a call.
- A list between brackets may end with a comma, whatever it lists. One value in parentheses is no list: `(42,)` is an error, as a value, a type and a pattern. Refused: the comma passed over, as in [Swift](https://github.com/swiftlang/swift-evolution/blob/main/proposals/0439-trailing-comma-lists.md), where a reader of Rust or Python takes it for a tuple.
- The brackets after a name hold something: `A<>`, `f<>()`, `struct B<> { }` and `a[]` are errors, as in [Go](https://github.com/golang/go/blob/master/src/cmd/compile/internal/syntax/parser.go). An array literal may be empty, `[]`. Refused: empty ones that say nothing, as Rust's `A<>`, a second spelling of every name.
- Functions are not overloaded: a module, an `impl` or a trait declares one function of a name, so a search for the name finds what a call runs, and the name alone is a value, as in `items.each(check)`. Refused: a function for each number of arguments, as Swift and Java have, by which a reader counts them to know which one runs, and an import, an error and a value of a `fn` type each speak of a set.
- The words before `fn` stand in one order, `pub async unsafe extern fn`, and a closure's as `async move ||`.

```
let total = price
    .scale(2)
    .round()

let ok = check(
    first,
    second
)

fn area(w: i32, h: i32) -> i32 { w * h }

names.replace(name.move(), 1).drop()     // the old value is not needed
save(&item).drop()                       // the error is ignored, and that is visible

Vec.new(alloc)
Os.Linux
std.fs.read(path)

struct Pair<T> { a: T, b: T }
let v = Vec<i32>.new(alloc)
let buf: Array<u8, 64> = Array.filled(0)
let more = Array<u8, 64>.filled(0)
struct Grid { cells: Array<Array<u8, 8>, 8> }
```

### Formatting

A program has one formatted text, which `hype fmt` writes and no option changes: four spaces a level, 100 columns a line, and a list on one line where it fits, else an item a line with a comma after the last. The rest of the style is in [`fmt`](../compiler/hype/fmt/AGENTS.md#the-style).

### Bindings

`mut` is the only word for mutability: before a name, before the brackets that names stand in, or after `&`.

```
let x = 5_i32            // immutable
mut y = 5_i32            // mutable
comptime N = 64_usize    // computed at compile time, immutable

fn count(mut n: i32) -> i32

let (a:, b:) = pair                     // neither changes
mut (a:, b:) = pair                     // both do
(mut a:, let b:) = pair                 // each name says so itself
(a: mut sum, b: let count) = pair       // under other names
```

- **One word says of each new name whether it changes**, `let` or `mut`, before the name or before the brackets around it, in a pattern of any struct, variant or tuple: `mut Symbols(table:, names:) = …`, `Goal(let trait_ref:, mut args:) = …`. A name with none, or with a second, is an error, and so is `mut` inside `let (…)`, which says that nothing changes and then that something does. Refused: a word before the brackets alone, as [Swift](https://github.com/swiftlang/swift-book/blob/main/TSPL.docc/ReferenceManual/Patterns.md#value-binding-pattern) declares from a tuple, where one name of several that changes makes all of them change, or takes a line more; `mut` inside `let (…)`, as `var` in [Carbon](https://docs.carbon-lang.dev/docs/design/pattern_matching.html); a bare name as a new one that does not change, `(line:, start: mut start) = …`, which reads as an assignment to `line`, as [Zig](https://ziggit.dev/t/new-destructuring-syntax/1757) and [C#](https://learn.microsoft.com/en-us/dotnet/csharp/deconstruct) have it: `(line:, start:) = …` stays an error, free to mean that. Cost: a statement may start with a `(` or a type's name, and is told from a call by the word in its brackets.
- **The type of a name is known where it is declared, and no later line has a say**: `mut names: Vec<String> = Vec.new(heap)`, `mut found: Option<i32> = None`, `mut n = 0_usize`. What the statement holds may settle it from any side of it, `let first = &names[0]`, and where it does not, that is an error, which shows the type if a later line tells it. The user's choice. Refused: a type taken from what later lines do, as Rust's, by which a reader looks below for what a name holds, and an error stands far from its cause; that for a `Vec` and not for a number. Cost: `Vec.new` has its type written beside it.
- A pattern of a `match`, an `is`, a `for` or a closure binds names that do not change, and a `mut` before one is of that one alone. `let` has no place there.
- A binding may take a name that is already visible: another binding's, a parameter's, an item's. It hides the earlier one from the next statement on, so `let n = clamp(n)` reads the old `n`. The hidden value lives to the end of its own block. Refused: an error, as in Zig, where a value refined in steps takes a name a step.

### Conditions and loops

`if` and `match` are expressions. There is no ternary operator.

```
let size = if n > 10 { "big" } else { "small" }

for p in &players { ... }
for i in 0..10_usize { ... }
while queue.len() > 0 { ... }
loop {
    let msg = next()
    if msg.empty { continue }
    if msg.done { break }
}
```

- No parentheses around the condition; braces are required.
- A choice between two values is an `if`, and `bool` has no method for it. Refused: `b.select(x, y)`, which computes both, so `(at < len).select(xs[at], 0)` panics; one that takes two closures, longer than the `if`, where `?` and `return` leave the closure alone. Clippy asks for the `if` too, over Rust's [`then_some(x).unwrap_or(y)`](https://rust.googlesource.com/rust-clippy/+/refs/heads/beta/clippy_lints/src/methods/obfuscated_if_else.rs).
- `loop` does not return a value, nor do `while` and an `if` without `else`: each has the type `()`, and a `loop` with no `break` the type `Never`. The branches of an `if` with `else` have one type, which is the `if`'s.
- `break` leaves the innermost loop and `continue` goes to its next turn.
- **`a..b` is the library's `Range`, from `a` and before `b`, and `a..=b` its `RangeInclusive`, whose end is in it**, a type of its own with a start and an end, as Rust is [moving to](https://rust-lang.github.io/rfcs/3550-new-range.html): `0..=255_u8` counts to its end, as a `for` asks whether a value is the end before it adds one. In an index an end may be left out, `xs[1..]`, `xs[..n]` or `xs[..=n]`, as in Rust: a type of the program is asked for an `Index` of a `RangeFrom` where the end is, and of a range from the `usize` 0 where the start is. Refused: `a..b + 1` for a range with its end, which overflows at the last value of a type; one type with a mark for both, which each reader of its end has to ask; `xs[..]`, as `&xs` is the whole; an open range outside an index, until somebody needs one.
- `for` counts through a range of integers, lends each value of an array or a slice it is given a `&` or a `&mut` of, and calls `next` of a value whose type implements `Iterator` until it gives `None`, or of what `into_iter` gives for one that implements `IntoIterator`. The value is given as any other: `for n in it.move()`. Its pattern matches every value.
- **An iterator is an `IntoIterator` by itself**, whose `into_iter` gives the iterator, so a loop and an explicit call agree on every type, a parameter bounded by `Iterator` among them; an impl of `IntoIterator` that fits one is an error. Refused: the library's `impl<I: Iterator> IntoIterator for I`, as [Rust's](https://doc.rust-lang.org/std/iter/trait.IntoIterator.html#impl-IntoIterator-for-I) is, which no module may write, as each impl stands with its trait or its type; both with the loop choosing one, which lets `for x in v.move()` and `v.move().into_iter()` differ.
- Loops have no labels. Nested loops are exited through a function with `return`.

### Modules

A package is a folder with a manifest, `package.hon`, and a `src/` folder. A file is a module. It does not need to be declared anywhere: the path in `use` matches the path to the file. A program starts at `fn main` in `src/main.hype`. `main` returns nothing, a `u8` that is the program's status, or a `Result` of either: an error is printed on standard error after `error: ` and the status is 1. A program ends with a status only by returning from `main`. Refused: an `exit` beside it, which leaves a must-close value unclosed with no panic.

```text
package.hon
src/
  main.hype
  player.hype          // module player
  world/
    map.hype           // module world.map
```

The manifest is one value of Hype, a `Package`, in the format [`.hon`](HON.md). `dependencies` has a field for each package that this one uses, the field's name the one `use` paths start with. [`core` and `std`](#packages) are listed nowhere, as every package has them.

```
Package(
    name: "mona.game",
    version: "0.3.0",
    allow_unsafe: ["mona.sqlite"],
    dependencies: (
        sqlite: Path("../sqlite"),
        json: Git(url: "https://example.org/mona/json", name: "mona.json", at: Tag("v1.4.0"), hash: "h2:..."),
    ),
)
```

- **Data that people write has one format, a value as it stands in Hype, and its files end with `.hon`**: the two manifests, and what a program reads and writes by `hype.serial`. A `.hype` file is code and nothing else. So who reads Hype reads a manifest, and `hype fmt` and an editor need no second grammar, as Zig parts [`.zig` and `.zon`](https://ziglang.org/documentation/0.17.1/#import). The user's choice. Refused: TOML and JSON, a second syntax, and JSON has no comment; [RON](https://github.com/ron-rs/ron/blob/master/docs/grammar.md), the same idea with Rust's syntax and extensions that a file turns on; lines of `name = value`, shorter by a step to the right, and a second format; a manifest that is a program, as Swift's `Package.swift` and Zig's `build.zig`, by which to look at a package is to run its code, and `hype add` cannot change what was computed.
- **A file names the type of its value**, `Package(...)` or `Workspace(...)`, so it says what it is, and one in the wrong place is an error. Refused: no name, as in Zig's ZON.
- **What a manifest holds is a struct that the compiler reads it by**, field by field, and an editor completes the fields from there. A field that a file leaves out has its default, and one that must be there is told of at the type's name. The options that a build gives to others have a field of their own, `set_options`, beside `dependencies`, so an entry says where a package is and nothing else, and a pin that sets some cannot be written.
- **All that is wrong in a manifest is told at once**, but where it has an error of syntax, which alone is told then. What hangs on several fields is asked only where each of them is right.
- **`package.hype` and `workspace.hype` are no files of the language.** While one is there and no `.hon`, the error says what it is called now.

```
use player.Player      // a single name: written as Player from here on
use world.map          // a module: written as map.load(...) from here on
use world.map.{Tile, load}    // two items of one module

export struct Player { export name: String, pub seed: u64, hp: i32 }    // name: every package; hp: this module
pub fn spawn(heap: Heap) -> Player { ... }                              // this package
local fn load_row(at: usize) { ... }                                    // the module above and all under it
fn pick_name() -> &Str { ... }                                          // this module

comptime MAX_PLAYERS = 10_usize    // allowed
mut counter = 0_i32                // error outside a function
```

- Every `.hype` file under `src/` is a module and is checked, used or not. A file or a folder there is named as a name is written, and no keyword: `my-file.hype` is an error. A module and an item of its parent module cannot share a name. Refused: reading only what is named, as Rust, where a file drops out of the build without a word.
- A file or a folder under `src/` whose name starts with a `.` is no module and is passed over, before it is asked what it is, as [Go](https://pkg.go.dev/cmd/go#hdr-Package_lists_and_patterns) does: Emacs keeps a link to nothing beside a file being changed, and macOS leaves `._` files on other disks. Refused: links to nothing alone, by which what is a module depends on where a link leads; an error, which stops each command while somebody types. Cost: a module named so by mistake is left out without a word.
- **A file that git ignores is a module like any other.** One that is to stand aside gets a `.` before its name. Refused: the rules of `.gitignore`, as [Cargo](https://doc.rust-lang.org/cargo/reference/manifest.html#the-exclude-and-include-fields) goes by where it publishes, which take in those of each person's own git, so a module would be there on one machine and not on another. Cost: a module that is used and ignored builds here, and is missing for who fetches the package.
- A module or a folder under `src/`, and `src/` itself, is an error where it is a link, so a file has one path, the one an editor opens it by, and is one module. The folder of a package may be behind one. Refused: links passed over, as Go does [where it lists packages](https://github.com/golang/go/issues/17451), by which a file drops out of the build without a word; links followed, as Rust does, by which an editor asks of a file by a path that no module has. Cost: who shares a file by a link makes a package of it.
- A `..` in a path of a manifest leads to the folder above what the name before it leads to, also where that is a link, on every system, as [POSIX](https://pubs.opengroup.org/onlinepubs/9799919799/basedefs/V1_chap04.html#tag_04_16) resolves a path. Refused: what the system does, as Windows [takes both names away](https://learn.microsoft.com/en-us/dotnet/standard/io/file-path-formats#path-normalization) before it looks, so one manifest names two packages. Cost: on Windows a file past such a link is named by its whole path, as no shorter one opens it.
- There are no glob imports (`use world.map.*`), no renaming on import and no re-exports. Every name has one place of declaration and one spelling, so a plain search for the name finds it.
- A `use` names a module, or one item of a module, by its path from the package's `src/`. The last name of the path is the one it declares in the file. Of three modules `east.log`, `west.log` and `north.log` one file names one so, and takes the items it needs of the others, `use west.log.write`, or a module between that calls them.
- `use tokens.{Tokens, token_text}` is a `use` of each name in the braces, as [Rust](https://doc.rust-lang.org/reference/items/use-declarations.html), Scala and Gleam write it. The braces stand last and hold names alone, so a path is read on one line, and a module itself has a `use` of its own: `use command` beside `use command.{Command, Dump}`. Refused: paths and braces inside the braces, and `self` for the module, as Rust's; `use tokens.(…)`, which reads as a call; `use tokens.[…]`, whose brackets are generic arguments; `use tokens: Tokens, token_text`, which no mark ends and whose colon is a type's.
- **A name that a `use` brings in and that nothing in its file reads is a warning**, ``nothing in this file reads `swap` ``, in the package being built: such a line is what an edit leaves behind. rustc [warns of it too](https://doc.rust-lang.org/rustc/lints/listing/warn-by-default.html#unused-imports). What a condition leaves out and a `test` read a name as the rest does, since another target or `hype test` has it, and a trait is read by a call of a method that has the name of one of its own. Refused: an error, as [Go's](https://go.dev/doc/faq#unused_variables_and_imports), which stops a program that is being written; silence. Cost: a name that a field or a binding has too is taken for read.
- Without `use`, a file sees what the language names, the number types, `bool`, `char`, `Str`, `Fmt`, `Never`, `Array`, `Option`, `Result`, `Some`, `None`, `Ok` and `Err`, **and 17 names of the library**: `Vec`, `String`, `Map`, `Set`, `Box`, `Heap`, `Copy`, `Eq`, `Ord`, `Hash`, `Show`, `Writer`, `Iterator`, `From`, `assert`, `panic` and `unreachable`. No package adds to the list, no effect is on it, and a `use` of one says nothing and is an error. Any other name takes a `use`, `Out` among them, and an error for one that is missing shows the line that brings it. As [Rust's prelude](https://doc.rust-lang.org/std/prelude/index.html). The user's choice. Refused: a `use` for each, 28% of all such lines; a list without what holds memory, a line between two groups to learn; one that packages mark, names from nowhere. Cost: the top of a file does not show all it takes from the library.
- A name the language declares is declared by nothing else: no item, field, parameter, binding or `use` is named `bool`, `u2` or `Option`. One of the 17 may be, as a program has a `Map` or a `Box` of its own, and then stands for that in its file.
- A file declares a name once: two items, or an item and a `use`, cannot share one. Nor can an item have the name of a module under its own: `world.map` is the item `map` of `src/world.hype` or the module `src/world/map.hype`, never both.
- Everything is private to its module by default. `pub` lets its package see it, and `export` every package. An item, a field, a method, an operation of an effect and a `comptime` binding take the same words, a variant is seen as its enum is, and a struct is built only where each of its fields is seen. A forgotten `export` is an error at the first use, where a forgotten `pub(package)` would be told to nobody. Refused: `pub(package)` beside a `pub` for everyone, as Rust, whose own [RFC](https://rust-lang.github.io/rfcs/2126-path-clarity.html) says that people leave the longer word out; the package as the default and a word for private, as [Swift](https://docs.swift.org/swift-book/documentation/the-swift-programming-language/accesscontrol/), by which nothing in a file says what others use; a folder `internal`, as [Go](https://go.dev/doc/go1.4#internalpackages). Cost: `pub` means less than it does in Rust and Zig.
- **`local` lets the module above see it and all under that one**: of `src/world/map.hype`, `world`, `world.map` and every `world.*`. In a module at the top of `src/` it is an error, as there it would be `pub`. The words for who sees an item are one each, `local`, `pub` and `export`. The user's choice. Refused: `pub(parent)`, which this was, long for what stands before some 1,700 items; `pub(in world.map)`, a path to keep right when a file moves; `near`, which does not say how near; `family`, as long as `export`; `kin`, a rare word; `up`, which leaves out the modules beside; `pub` in its place, by which a whole package sees what is meant for one folder, 408 `unsafe fn` among it. Cost: `local` may be read as "this module alone", which is what no word says.
- **`local` is a word before a declaration alone**, on the line where that starts, as `type` is, and a name anywhere else: `local: LocalId` is a field of that name, and `local seed: u64` a field `seed`. Refused: a keyword, by which the compiler alone would rename some 550 names.
- What a declaration names is seen at least as widely as what it declares: `export fn spawn() -> Player` is an error where `Player` is `pub`, and `pub fn open() -> Secret` where `Secret` is private. A field and a method are seen no further than their type, so `export` on one of a `pub struct` names `pub` types. Refused: a type in the signature that the caller does not see, as Go allows, a value to hold and write in no signature of one's own. What its module alone sees names whatever the module does. Refused: the rule there too, by which a private item could not name what its own `use` brought in.
- **An impl states an associated type through another as `Self.Other`**, in any order: `type Item = Option<Self.Other>`. One that needs itself is an error.
- **An associated type that an impl states is seen by whoever sees the trait and every type of the impl's header**, as each type of a signature is: `type IntoIter = Members<T>` of an `export` type is one that is `export`, its fields private. As Rust, which made [most checks of this kind](https://rust-lang.github.io/rfcs/2145-type-privacy.html) lints and kept this one [an error](https://doc.rust-lang.org/error_codes/E0446.html). Refused: allowed, by which a caller holds a type it cannot write.
- No word lets the members of a workspace alone see an item, as Swift's [`package`](https://github.com/swiftlang/swift-evolution/blob/main/proposals/0386-package-access-modifier.md): they are packages so that each has an edge.
- At module level the only allowed binding is `comptime`. This is what guarantees the absence of global state.

### Packages

- A package is the name it declares in its manifest, `name: "hype.std"`: an owner, then the package. Each is a lowercase letter, then lowercase letters, digits and `_`, 32 bytes at most, so no two names differ by their letters' case alone, and none of the names that Windows keeps for devices, as `aux`, since files are named by it. A dependency's entry says where to get it, and two entries that lead to one name are one package, so a build holds one copy of each. Two folders of one build that declare one name are an error, and so are two contents of one name and version.
- **`core` holds what can be written without the system, and `std` the rest**: `Option`, the traits of the operators and the text of a value are in `core`, and `Vec` and `Map` too, while files, the clock, threads and the memory behind the heap are in `std`. Refused: only what the language names in `core`, by which `Map` is in one package and `Vec` in another.
- **Every package sees `core` and `std` by those names, and no manifest names them.** A dependency or a module at the top of `src/` named so is an error, and their `unsafe` code and their effects need no grant, as the compiler needs none. Their text is in the compiler, as Go has [its library in the toolchain](https://go.dev/doc/toolchain), so all of it always fits. The user's choice. Refused: an entry in each manifest, whose version can miss the compiler's; a package fetched at the compiler's version, by which the first build needs a network and each new compiler a change of every manifest. Cost: a fix in `Vec` or in `File` comes with a compiler, which holds 1.2 MB of text more for `std`.
- **A name of the library has one home**, `core.vec.Vec`, and `std` exports none of `core` again. Refused: `std.vec.Vec` beside it, as in [Rust](https://doc.rust-lang.org/core/), two spellings that a linter then [tells apart](https://rust-lang.github.io/rust-clippy/master/index.html#std_instead_of_core).
- **A package named `hype.core` or `hype.std` in the workspace of what is built takes the place of the compiler's**, so each is changed and tested with no compiler built in between, and another package can stand in for `std`. Nowhere else is one replaced.
- Every manifest states its `name`. A `version` is asked only of a package fetched at a tag; every other field has a default.
- `version: "1.4.0"` states what the package is. Where a package is fetched at a tag, the tag names the same version, as `v1.4.0`, or it is an error.
- `executable: "hype"` names the package's executable, as [Cargo's `[[bin]]`](https://doc.rust-lang.org/cargo/reference/cargo-targets.html#the-name-field) does; without it, that is the package's part of `name`. It is written as such a part is, so it holds no `.` and no path. In a package with no `fn main` it is an error, as it names nothing. Refused: no word of it, where `main.hype` is misspelled.
- **`windowed: true` says that a package opens windows, and holds for every program that it is in**, so `hype.window` says it once and no program does. Such a program is given no [console](https://learn.microsoft.com/en-us/windows/console/console-allocation-policy) by Windows where it is started from none, as by a click, and in a terminal it writes there as any other. Elsewhere it changes nothing. Refused: a key of the program, as Rust's [`windows_subsystem`](https://doc.rust-lang.org/reference/runtime.html#the-windows_subsystem-attribute), which each program with a window has to know of, and by which its errors are seen nowhere. Cost: before Windows 11 24H2 the console opens still.
- **`macos: 26` says the first macOS that a package runs on**, and a program needs the latest that a package of it says. Without one it runs from macOS 12 on. The executable states it as [the system and the SDK it is for](https://developer.apple.com/documentation/xcode/build-settings-reference#macOS-Deployment-Target), so an earlier system says at the start that it is too old, and AppKit behaves as that version does. Refused: a key of the program, which has to know what its packages call; the system the program is built on, by which one source gives two programs.
- A dependency's entry names a package, a minimum version and the hash of its content: `Git(url: "https://example.org/mona/json", name: "mona.json", at: Tag("v1.4.0"), hash: "h2:...")`. The name is the one the package declares, or it is an error, so a folder or a pin takes the place of a package with nothing fetched, also of one whose repository is gone. Refused: an entry without it, as [Go's `replace`](https://go.dev/ref/mod#go-mod-file-replace) needs none where the address is the name. Of the versions a build's manifests ask of one package it uses the highest, never a newer one, so the manifests alone say what is built and there is no lock file.
- **No version promises anything, of Hype, its library or any package.** A later one may break whatever an earlier one had, and its number says only which is the later. Hype is a hobby project and is changed as soon as a better way is found. Refused: a version that only adds, as Go asks of [a module from `v1` on](https://go.dev/ref/mod#major-version-suffixes), by which a mistake stays; a break told by the number, as [SemVer](https://semver.org/) has it, one more rule for packages. Cost: a package may be built with a later version of another than it was tried with, and break; a pin names the version that works.
- A version is three numbers, `1.4.0`, each of 32 bits with no zero before it. Refused: `-beta` and `+build` as [SemVer](https://semver.org/#spec-item-9) has them, an order of their own to learn; what is not released is named by its commit.
- One tag is the version of every package in its repository, and an entry's `folder` is the package's from the repository's root, the root itself where there is none. Refused: a tag for each package, as [Go's](https://go.dev/ref/mod#vcs-version) `library/std/v1.4.0`, by which neighbours name each other twice, by folder and by version; one package a repository, as Swift's. Cost: a package gets a new version where only its neighbour changed.
- A fetched package reaches its neighbours by `Path`, in its own repository at the same commit, and a path that leaves the repository is an error. Where it says `Workspace`, the repository's `workspace.hon` is read for its `members` and its `dependencies`, never for its pins.
- One name comes from one place in a build: a repository's address as it is written, with a folder in it, or a local folder. Two are an error, whichever has the higher version, until a pin names one. Refused: the higher version from either, by which who takes a name for another repository is built.
- A package in a folder that what is built names, by a `Path` of its own or through other folders, takes the place of a fetched one of its name with no pin, as Go's [main modules](https://go.dev/ref/mod#workspaces) do. A version it states below one asked for is an error, as the build would lack what somebody needs. Refused: a pin for that too, by which work on a library beside a program that fetches it starts with one. Cost: a fetched package is replaced by the local one without a word.
- The hash covers the repository's `.hype` and `.hon` files, each one's path and SHA-256 in the order of the paths, as [Go's `h1:`](https://pkg.go.dev/golang.org/x/mod/sumdb/dirhash). The form's name stands first, `h2:`, so another can follow. A link and a submodule are no files, nor is one with a name in its path that starts with a `.`, and a name that some system does not hold, or takes for another's, is an error. Refused: git's own ids, SHA-1 in most repositories; every file, by which a changed picture is another package.
- An entry may name a commit in place of a tag, `at: Commit("9f9f693...")`. It is a minimum too, compared by history: a build takes the commit or tag whose history holds all the others asked of that package, and fails where none does.
- A pin replaces a package for the whole build by an exact version, a commit or a folder: `pins: (json: Path("../json"))`, a named tuple as `dependencies` is, a field's name a label alone. Pins are read only in the manifest of the package being built, never in a dependency's.
- When a package is missing, `hype` runs the machine's `git`, checks the content against the entry's hash and keeps it in a cache of the user's, once. It uses the credentials already set up for `git` and refuses content that differs. The [C compiler](#implementation) requires local sources.
- The newest version is found by a command alone, which writes it into the manifest. `hype add https://example.org/mona/http` adds an entry at the newest tag, or at the one `--at` names. In a workspace's folder that is the workspace's entry; in a member's it is its own, or `Workspace` where the workspace has the package. `hype update` moves every entry with a tag to the newest, in every manifest of the workspace, or the entries it is given the names of. An entry with a commit, and a pin, stay, which it says. A tag that is no version counts for nothing. Both say which repository each package they write comes from, and grant nothing: they show [the lines](#unsafe-code) that do, and a person puts them in. Refused: `add` that picks one of several packages in a repository, as a name that is guessed is a name nobody chose.
- There is no registry, for good: a package comes from a git address or a folder. The hash refuses other content, and a pin replaces a package that is lost. Cost: a repository deleted breaks a build where no cache holds it, and two packages may claim one name. Refused: a service that gives out names and keeps copies, as SwiftPM's [registry](https://github.com/swiftlang/swift-evolution/blob/main/proposals/0292-package-registry-service.md); a mirror with a log of hashes, as [Go's](https://proxy.golang.org/).

### Workspaces

A workspace is a folder with a file `workspace.hon`, a value as the manifest is, which names the packages kept together in it and what they share.

```
Workspace(
    members: (game: "game", audio: "engine/audio", pack: "tools/pack"),
    allow_unsafe: ["mona.sqlite"],
    dependencies: (
        sqlite: Git(url: "https://example.org/mona/sqlite", name: "mona.sqlite", at: Tag("v1.4.0"), hash: "h2:..."),
    ),
)
```

```
Package(
    name: "mona.game",
    dependencies: (sqlite: Workspace, audio: Workspace, json: Path("../../json")),
)
```

- Its fields are `members`, `dependencies`, `set_options`, `pins`, `allow_unsafe` and `allow_effects`, and no other. Refused: these in a `package.hon`, as [Cargo's root](https://doc.rust-lang.org/cargo/reference/workspaces.html), where a root that is no package has a manifest without a `name`.
- **`members` gives each package a name, and the others take it by that name**, as they do what stands in `dependencies`, which is left to what comes from elsewhere: `audio: "engine/audio"`, a folder from the workspace's, with `/` between names. The name is a label, as a dependency's is, and nothing of the package's own. A name in both lists is an error, and so is a folder that is named twice. A fetched package reaches its neighbours by these names too, and `set_options` takes a name of either list, or `std`, which stands in none. The user's choice. Refused: the last part of the package's name as the label, by which to find `audio` the manifest of each member is read, in a fetched repository too, and two members may share one; a list of folders alone, with those that others take written again in `dependencies`. Cost: a member that nobody takes has a name as well.
- Every package is listed. Refused: globs, which take in packages that are wrong on purpose, as a test's are; members found through the paths of others, as Cargo's, where half of the list is written and half is not.
- A member takes what the workspace has of a name by `Workspace` in place of its entry, as Cargo's `workspace = true`, so a version and its hash are written once. A path in the workspace's file starts at its own folder. A name the workspace has, of a member or a dependency, is taken from it: a member that gives that name an entry of its own is an error. Refused: the member's entry before the workspace's, where one name means two things in one repository.
- A package finds its workspace upwards: the nearest `workspace.hon`, in its folder or one above, governs it if it lists it. A package not listed stands alone, and `Workspace` in its manifest is an error. A member that lies in a workspace nearer to it, or behind a link, is an error, as the package itself would find another workspace.
- A folder may hold both files, as a library with its examples beside it: the folder of that member is then `"."`.
- The pins of a member are its workspace's, and so are its lists of what packages may do: `pins`, `set_options`, `allow_unsafe` or `allow_effects` in its own manifest is an error. Versions are chosen over all members, whichever is built, as Go's [workspaces](https://go.dev/ref/mod#workspaces) do, so a member is the same alone and among the others.
- A command given a workspace's folder takes every member: `check`, `fmt`, `test` and `bench` all of them, `build` those with a `main`. `hype run` takes the one with a `main`, the package of the workspace's own folder before the others, and names them where there are several. In a folder with both files a command takes the workspace.
- An executable goes to the workspace's `build`, whichever folder a command names, and is the same bytes whether its package is built alone or with the others: one place to look in and to ignore, as Cargo's [`target`](https://doc.rust-lang.org/cargo/reference/workspaces.html). The program of a package's tests has the package's whole name there, `mona.app.test`. Two members with a program whose executables have one name are an error, where one of them alone is built too, and `executable` in a manifest gives one another. Refused: each package's own `build`, a folder of outputs for each member; the owner in the path of every executable, for the two that meet.
- An error names a file by its path from the folder the command was given, the shortest that leads there, however many manifests lie between. A test in a workspace is named with its package, as `mona.audio/mixer: adds two`, and one summary counts all of them; a panic in such a run names its file so too, `mona.audio/src/mixer.hype`.

### Options

```
Package(
    name: "mona.mixer",
    options: (audio: false, tracks_max: 8_usize),
    dependencies: (json: Path("../json")),
    set_options: (json: (comments: true)),
)
```

```
use json.options.comments
use options

@when(options.audio)
fn play(track: &Track) { ... }

fn enter(map: &Map) {
    play(&map.track)                                // an error, whichever way the option is set
    comptime if options.audio { play(&map.track) }  // allowed
}
```

- **A package declares its options in its manifest, each with its default**: `true`, `false` or a number, whose type it has. Refused: texts and lists, until a package needs one.
- **They are the package's module `options`, whose file is the manifest**: each is a `comptime` value that every package may read, `options.audio`, or `json.options.comments` of a dependency. A package that declares none has no such module, and one that does has no file `src/options.hype`. Refused: a word of the language, which takes a name from every program; a call that gives a struct of another shape in each package.
- **What is built sets the options of the others, and no one else does**: a package that no workspace lists by the `set_options` of its own manifest, and a member by those of its workspace alone, for the whole build. In a dependency's manifest it is an error, and so are an option set twice and one that the package does not declare. Refused: the union of what each user asks for, as [Cargo's](https://doc.rust-lang.org/cargo/reference/features.html#feature-unification), by which an option may only add, and what a package is hangs on who else is in the build. Cost: a library cannot turn on what it needs of another: it says so to its users, or has that part under `@when(json.options.comments)`.
- **A workspace's setting holds wherever its package is in the build**, whether or not a member takes it, so a member is the same alone and among the others. Cost: a workspace has one value of each, so tests with another are a package outside of it.
- **A pin sets none**, as it says where a package is: the options hold for what is pinned in its place.
- **No option is set on the command line**, so the manifests alone say what is built. Refused: a flag as Cargo's `--features`, by which one source gives two programs.
- **A dependency is fetched and checked whatever the options are.** Refused: a dependency under a condition, whose users could not be checked. Cost: who never uses it fetches it, though none of it is in their program.

## Values and memory

### References

Without `&` it is a value, with `&` it is a reference. Either many `&` or one `&mut`.

```
let p = &players[i]        // &Player, read
let q = &mut players[i]    // &mut Player, write
q.hp -= 10

fn length(v: &Vec2) -> f32
fn normalize(v: &mut Vec2)
fn store(p: Player)        // takes ownership

normalize(&mut a)
for p in &mut players { p.hp = 100 }

mut v = Vec.from(alloc, [1_i32, 2, 3])
let first = &v[0]
v.push(4)                  // error: v is borrowed by first
Out.print(first)
```

### Ownership

Ownership and borrowing work as in Rust. The model is proven and familiar to both people and agents.

Moving and copying are written explicitly wherever a variable is given away by value: in assignments, arguments and struct fields. A bare variable name means a copy and is allowed only for copyable types, or the loan of a `&mut`.

```
let n = count              // copy: a number
let b = a.move()           // move; a is no longer available
let c = b.clone()          // copy that allocates; b stays
let r = &b                 // borrow
let d = b                  // error: Player is not copyable

players.push(c.move())
let app = window.move().open()   // a method that takes its value
big_table.drop()           // free memory before the end of the block
```

- `.drop()` destroys a value immediately. The variable is unavailable afterwards, whatever its type: a number's too.
- **A place is given away only where `.move()` stands**, a variable or a field, to a method too: `b.move().open()`, and `b.open()` is an error that shows it. The place is unavailable afterwards, a copyable one's too. A chain has the word once at most, at its head and where that is a place, and a receiver that is copied takes none, `n.abs()`. A call of a closure by its name, `job()`, has no receiver and takes none. The user's choice. Refused: no word on a receiver, as [Rust](https://doc.rust-lang.org/book/ch05-03-method-syntax.html) and [Swift](https://github.com/swiftlang/swift-evolution/blob/main/proposals/0377-parameter-ownership-modifiers.md), where `b.open()` reads as `b.len()` does; a dot of its own, `b.>open()`, a second way to say it; `b^` for every `.move()`, as [Mojo's](https://mojolang.org/docs/manual/values/ownership), which is xor here. A bare name is the way to copy a value and keep it. Refused: a copyable variable left usable after `.move()`, as in Rust, by which a word means two things and `@derive(Copy)` changes what it does.
- An element of an array or of a list is never moved out, so each holds a value always: `replace(&mut slots[i], other)` of the library gives it for another in its place, and a container's own method, as `pop`, closes the gap. A copyable element is copied by its bare place, `let n = xs[0]`. Refused: an element moved out as a field is, where which one is gone is known only as the program runs.
- `.move()` and `.drop()` are language operations and cannot be overridden: `move`, `drop` and `await` are keywords, so nothing is named so. Refused: `drop` as a word after a dot alone, by which a field and a function have the name and a method has not. `.clone()` is an ordinary method the type implements itself.
- Copied automatically: numbers, `bool`, characters, `&T` references, raw pointers, and tuples and arrays of those. A struct or an enum is copied where it implements `Copy`, which each of its fields has to: `@derive(Copy)` is short for `impl Copy for Vec2 { }`. `&mut T` is never copied.
- A bare name of a `&mut T` lends it: `normalize(v)` passes `v` on, and `v` is usable again once what it was lent to is done with it. Where a `&T` is expected it is lent as shared, and so is a `&mut T` that is no name, as a call's result. `v.move()` gives it away. Refused: `&mut *w` at each pass, noise on the commonest call of code that works through a `&mut`.
- `.move()` is not needed on a variable that a function ends in or returns, `cfg`, and is in `Ok(cfg.move())`, where it is an argument as any. On a value in no place, as a call's result, it is an error: `store(make())`. A field of a temporary is a place: `make().name.move()`.
- A temporary value lives to the end of the statement it is written in, one in the head of a `for`, a `match` or a `with` as long as what follows it, what `is` tests as long as what it binds, and those of a block's last expression, and of an arm's, end before the `defer` calls and the variables of that block or arm. Any other of a condition ends before the branch or the loop's body runs, and one on a side of `&&` or `||` before the next side does, as in Rust: a lock taken to ask is not held by what the answer leads to. `let r = &make()` is an error: the value is bound first. Refused: Rust's [extension](https://doc.rust-lang.org/reference/destructors.html#temporary-lifetime-extension) to the block, a list of cases by syntax, none of which can be taken back.

```
@derive(Copy)
struct Vec2 { x: f32, y: f32 }

store(make_player())             // temporary value

fn build(heap: Heap) -> Config {
    mut cfg = Config.new(heap)
    cfg                          // return
}
```

### Lifetimes

A lifetime has no name. The compiler infers what a result depends on by these rules, and `from` after its type says otherwise:

- `-> &V from map` names the parameters the result depends on, and no other does: `map.get(key)` leaves `key` free. One name stands alone and several in parentheses, `from (a, b)`, as [Mojo](https://mojolang.org/docs/manual/values/lifetimes) lists them in `ref[a, b]`. A reference it names is borrowed itself, and a parameter by value gives what it refers to, a `T` too: `fn named<T: Named>(of: T) -> &Str from of { of.move().into_name() }`, where a `T` may be a reference. A body that gives back anything else is an error, and so is a `from` that says what the rules below do, as a second way to write one thing. `from` is a word there alone, so `i32.from(x)` stays a call. Refused: lifetime names, as Rust's, where the parameter has a name already; `from a, b`, as a comma ends a parameter where the type is a `fn`; `a | b`, which a `|` ends in a closure's parameters.
- A method of a trait has its `from` in the impl too, and an operation of an effect names any parameter but `self`. A `fn` type gives a name to each parameter `from` names and to no other, `&fn(map: &Map, &Str) -> &V from map`: a function or a closure whose result depends on less is taken as one, one `from static` too. Refused: names on every parameter, which say nothing of the type; positions, `from 0`, which a parameter put before them changes.
- `from Fs` names the implementation the caller passes for an effect, among the parameters or alone, in a function that uses it and in a `fn` type: `fn open{Fs}(path: &Str) -> File from Fs`. What it returns lives no longer than the `with` that put the implementation in force. Refused: an effect counted among the parameters with no word, by which a `&Str` returned by a function that prints is held to its `Out`.
- `from` speaks of the result alone. Refused: a clause by which a function stores one reference parameter in another, which returns a new value instead.
- **A function's result depends on its one parameter that holds a reference, and where several do, `from` says which**: with none it is an error that shows each. An operation of an effect goes by its parameters but `self`, and a `fn` type by the same rule: `&fn(a: &A, b: &B) -> &C from (a, b)`. As in [Rust](https://doc.rust-lang.org/reference/lifetime-elision.html). Refused: all of them, which holds a caller to what the body never gives back, with nothing in the text to show it; what the body gives back, by which an edit of a body fails a caller; no default, a `from` on each signature that could name one thing.
- **What may refer to something by the type as it is written counts**: a struct with a reference given by value as a `&` does, and a `&fn` or a `Box<dyn Shape>`, as each lends what it hides. A `T` alone does not: it may be a reference, but no body can tell, and one that gives back what it holds is an error that names it. What a result depends on is settled there, where the function, the `fn` type or the operation is declared, and is the same whatever is put in for a `T`; an impl whose trait writes `T` for a result needs no word for the `&A` it puts in. Refused: `T` counted, a word on each generic function that takes a value beside a reference; the rule applied to the type a call ends up with, by which the body and its caller read two contracts.
- **A signature that hides a reference, or holds more than its body gives back, needs no word and has no warning**: `fn new(text: &Str) -> Parser` is held to `text`, and a wide one leaves the body free to change. Refused: a mark, as the `<'_>` [rustc asks for](https://doc.rust-lang.org/rustc/lints/listing/warn-by-default.html#mismatched-lifetime-syntaxes) where another lifetime beside it shows, as Hype writes none.
- **`from static` says that the result refers to nothing the caller lent**, and lives as long as the program: a literal, a `comptime` text, a text of the environment. `fn name(self: &Self) -> &Str from static` of a trait leaves the value free while its name is used, and a type that keeps its name in a field cannot implement it: the trait's author chooses. It stands alone, as a result that depends on `a` may be a constant already, and only where something else could be meant. It is `from`'s and no part of a type, so `&Str` stays one type. As Rust's `'static` and [Mojo's `ImmStaticOrigin`](https://mojolang.org/docs/manual/values/lifetimes). `static` is a keyword, as a parameter of that name could not be told from it. Refused: `&static Str`, a second type of reference that a field and a type argument could state too, with a conversion between the two in every generic call; `from comptime`, false of a text of the environment; `from ()`, which leaves the reader to work out what the result does refer to.
- **A `&` to a `comptime` value, or to a constant in place, refers to nothing lent**, where its type is `Copy`: [data known at compile time](#data-known-at-compile-time) lives as long as the program, so `fn weekend() -> &[Day] { &[Day.Sat, Day.Sun] }` has nothing to be `from`.
- **A method's result depends on `self`**, whatever its struct holds and whatever trait the method is of, as in [Rust](https://doc.rust-lang.org/reference/lifetime-elision.html). One that takes `self` by value gives what `self` refers to. Refused: a struct of `&` references alone that lends what it refers to with no word, by which a private field added to a struct, or a method moved into a trait, changes what a caller holds.
- **`from inner(self)` names what `self` refers to instead, and `inner(p)` what any parameter given as a reference does**, by its references and in the values of its type arguments, and the borrow of `self` ends with the call: `fn word(self: &mut Self) -> &Str from inner(self)` gives a second word while the first is held, and so does `fn skip_word(p: &mut Parser) -> &Str from inner(p)`, written outside the parser's module. Never a field that `self` owns, or what it reaches through a `&mut`. `inner` is a word there alone. It is an error of a parameter by value, whose name says the same, of one that holds no reference, beside its own name, and of an effect, which is no parameter. The impl of a trait's method states it as the trait does. Refused: a lifetime for each type argument apart, which no word of the signature tells from the struct's own. Cost: a word on a parser's methods.
- Struct with references: one shared lifetime for all the references its declaration writes.
- A type parameter's argument keeps its own lifetimes: `v.pop()` of a `Vec<&T>` gives what `v` held, which outlives `v`, and `v.push(x)` holds `x` to what `v` may hold. An associated type has those of the type that implements the trait and of the trait's arguments: what `next` gives of an `Iter<T>` depends on what the `Iter` refers to, not on the borrow `next` takes. Where a bound of it holds it to one of those, as `type Out: Put<T>` does, a call by an `impl` whose header writes several takes them for one. Where the header of the `impl` writes no reference, one that the type writes is to the program's constant data: with `type Item = &Str` in an `impl Iterator for Digits`, an `I.Item` handed to a function is a literal or a constant's, as Rust asks for a [`&'static str`](https://doc.rust-lang.org/reference/lifetime-elision.html#const-and-static-elision) to be written there.
- **An impl's function is held to the trait's own signature**, as a caller goes by that: of `trait Pick<T> { fn pick(self: &Self, a: T, b: T) -> T }`, the `&Str` that `impl Pick<&Str> for First` gives comes from `a` or `b` and never from `self`, with no `from` to write. So is what it stores: of `trait Sink<T> { fn put(self: &mut Self, x: T) }`, an `impl<T: Shape> Sink<T> for Shelf` may not keep `x` in a `Box<dyn Shape>` of the `Shelf`, as `Sink` does not say that `self` keeps it. As in [Rust](https://doc.rust-lang.org/reference/items/implementations.html#trait-implementations), where the impl's reference is one lifetime of its header.
- **A type parameter that an impl's header has twice is one type, lifetimes included**, wherever a call goes by the impl: by `impl<X> Put<X> for Slot<X>`, `slot.put(&x)` holds `x` to what `slot` refers to, through a bound `P: Put<T>`, a `&mut dyn` and an effect too. As in [Rust](https://rustc-dev-guide.rust-lang.org/variance.html), where a trait's arguments are invariant. Refused: such a header an error, as a map's own key looks for itself by one. Cost: a key that is a reference and lives shorter than those of a `Map<&Str, V>` is given as `map.get(word)`, not as `map.get(&word)`.
- **A reference that a bound writes stands for any**: a function with `P: Put<&u8>` may put a reference to its own local, so a `Slot<&u8>`, which keeps one lifetime, is refused for `P`, and a type that keeps none is taken. As Rust's [`for<'a>`](https://doc.rust-lang.org/reference/trait-bounds.html#higher-ranked-trait-bounds), which is the one meaning here, with no word. So does one that a trait writes of a trait it builds on: with `trait Numbers: Put<&u8>`, a `Slot<&u8>` is refused for a `P: Numbers`, and as a `dyn Numbers`. And so does one in a bound of an associated type, `type Out: Put<&u8>`: an `impl` that gives `type Out = Slot<&u8>` is an error at that line, whatever calls go by it. Refused: an error at each `&` in a bound, which leaves such a function no way to be written; one lifetime of the caller's, which the body could give no reference of its own.
- The result of a closure that is a type parameter holds nothing that a call lends it by a written `&`: for `f: &fn(&A) -> B`, `|x| x` is an error. It may hold what the closure captures by reference, and what it is given for a type parameter: for `f: fn(A) -> B`, `|x| x` gives a `B` that is an `A`, as in `items.first().map(|item| item.name)`. A closure that gives back what it is lent is a `&fn(&A) -> &B`: of `B = &i64`, the first is another type than a `&fn(&A) -> &i64` as written, and neither is taken for the other. As in Rust, where such a lifetime [stands outside the closure's type](https://github.com/rust-lang/rust/issues/34162). Cost: a sort by a key borrowed from the item is refused. Refused: a check of a closure where it is written alone, which misses a function's name and an `f` passed on; the result taken as lent by the argument, where a function that lends a closure a value of its own could give back no result.
- **What a `fn` takes for a type parameter it may keep, and what it takes by a written `&` it may not**: a `Box<fn(T)>` of `T = &i64` may hold a closure that stores its argument, so each call gives it a reference that outlives the box, and a `fn(&i64)` takes one that ends with the call. The second is taken where the first is, and never the first for the second. As in Rust, where a `dyn Fn(T)` is [invariant](https://doc.rust-lang.org/reference/subtyping.html#variance) in `T` and a `dyn Fn(&i64)` is [for any lifetime](https://doc.rust-lang.org/nomicon/hrtb.html). Refused: every `&` of a parameter one that ends with the call, by which a closure that stores a `T` keeps what ended.
- **A type parameter that no field uses is exact**: an `Id<&A>` of `struct Id<T> { index: u32 }` is taken for an `Id<&B>` only where the two lifetimes are one, with nothing to write. No field says how the type uses its `T`, and exact is the one answer right for each, as [Rust's RFC 738](https://rust-lang.github.io/rfcs/0738-variance.html) has it. So is a `T` that a trait alone takes, in a `dyn Put<T>`. Refused: one that may be taken to live shorter, by which a struct that keeps its `T` behind a `*mut u8` keeps what ended; an error and a field to say it, as Rust's [`PhantomData`](https://doc.rust-lang.org/nomicon/phantom-data.html), whose argument is a riddle and which each value sets.
- **A reference written in the arguments of a `dyn`'s trait is one lifetime, as in a struct's**: a function given a `sink: &mut dyn Put<&u8>` puts in it no reference to a local of its own, as what the `dyn` hides may be a `Slot<&u8>`, which keeps it, and the `dyn` is made of a `Slot` only where the two lifetimes are one. As in [Rust](https://doc.rust-lang.org/reference/lifetime-elision.html), whose `dyn Put<&u8>` is so. A `&mut fn(&u8)` takes any. Refused: any reference, as in a bound, by which `dyn Put<T>` of `T = &u8` and `dyn Put<&u8>` as written are two types.
- **A type parameter that a bound of its type names is exact**: of `struct Late<T: Copy, P: Put<T>> { from: T, sink: P }`, the bound holds for the lifetimes a value is made with, and the value keeps them wherever it is moved, as its destructor goes by the bound. Refused: a bound that holds only where the value is made, as in Rust, by which a shorter reference is put in `from` later and stored where a longer one stood; exact only where the bound has an argument, as an `impl<X> Run for Two<X, X>` makes two lifetimes one with none.
- **`@exact` before a type parameter says the same of one that a field does use**, `struct State<@exact T> { value: T, waiters: Waiters<Erased> }`, for a type whose fields hide, behind a pointer to bytes, what takes or gives a `T`, as these waiters do closures given a `&mut T`. It is an error where the fields say so already: a `T` behind a `*mut` or a `&mut`, one that a `fn` takes, one that a bound names, one that no field uses. Refused: a word for each variance, as Kotlin's [`in` and `out`](https://kotlinlang.org/docs/generics.html#declaration-site-variance), where the fields tell the rest; a field that is there for its type alone. Cost: a type that hides a `T` so and has no `@exact` is wrong, and nothing says so.
- A `dyn` or a `fn` has one lifetime for all that the value or the closure it hides refers to: `Box<dyn Shape>` made of a `View` does not outlive what the `View` refers to.
- What a method of a trait takes out of a `T`, by `from inner(self)` or by a `self` given by value, goes nowhere but into a result that depends on a parameter with a `T` in it, or behind a `dyn` or a `fn`: a function's signature shows a caller no other way. So an impl never gives it back as an associated type or for a parameter of its trait.
- A generic function that is lent a `&T` alone keeps no `T` hidden in what another parameter reaches: that is an error in its body, so `shape.draw(canvas)` holds nothing to the canvas. One that is given a `T`, or a `&mut T`, may keep it, and its caller holds the two together: after `add(&mut shapes, view)`, `shapes` does not outlive what `view` refers to.

```
fn trimmed(text: &Str, count: usize) -> &Str            // from text
fn pick(a: &Str, b: &Str) -> &Str from (a, b)           // from either
fn after(text: &Str, mark: &Str) -> &Str from text      // from text alone
fn kind(self: &Shape) -> &Str from static               // from nothing lent
fn name(self: &Player) -> &Str             // from self
fn first(self: &Vec<T, A>) -> &T           // from self: Vec owns its buffer, even on an arena

struct Parser { input: &Str, pos: usize }
fn next(self: &mut Parser) -> &Str from inner(self)     // from input
fn at(self: &Parser) -> &usize             // from self: the parser owns its position

let a = p.next()
let b = p.next()                           // allowed: a is tied to input, not to p
```

A function cannot store one reference parameter in what another parameter reaches: no signature could show it. It returns a new value instead. Refused: relations inferred from the body, which a signature then does not show.

A closure may, as it has no signature of its own: `run(|| names.push(text))` and `lock(|names| names.push(text))` are held to the function they are written in, by what their bodies store, as in [Rust](https://rustc-dev-guide.rust-lang.org/borrow-check/region-inference/closure-constraints.html). So `text` outlives `names` there, or that function is the one in error. What a `fn` writes with a `&` ends with the call, and is stored nowhere. Refused: a closure held to its `fn` type alone, by which a list of references behind a `Mutex` is never added to.

Nor does a result give a way to store one: where a caller could write through the result into what a borrowed parameter holds, as `fn first(self: &mut Self) -> &mut &Str` of a `struct Names { first: &Str }` gives, the function is an error, as its signature does not say that the two lifetimes are one. A parameter given by value has no such limit: `fn more(words: Vec<&Str>) -> Vec<&Str>` gives back what it was given, and the two are one. In Rust the signature says it, `&'a mut &'b str`, or the body is refused.

```
fn set_input(self: &mut Parser, s: &Str) { self.input = s }    // error
fn with_input(s: &Str) -> Parser                               // allowed: the result depends on s
```

## Types

### Structs and methods

Struct fields are always named: there is no `struct Meters(f32)` form. A value is written as the type's name before a named tuple, which sets every field once, in any order, but for one with a default; there is no positional form. A struct cannot hold itself by value, directly or through the fields of other structs. Methods are declared in an `impl` block. The `self` parameter is written with an explicit type, like any other. Type parameters are declared once per block. A trait is implemented the same way.

```
struct Player { name: String, hp: i32 }

let p = Player(name: name.move(), hp: 100)

impl Player {
    fn new(heap: Heap, name: &Str) -> Player { ... }     // no self: Player.new(...)
    fn name(self: &Self) -> &Str { &self.name }
    fn heal(self: &mut Self, amount: i32) { self.hp += amount }
    fn retire(self: Self) { ... }                        // takes the value
}

impl<T, A> Vec<T, A> {
    fn first(self: &Self) -> &T { ... }
}

impl Shape for Circle {
    fn area(self: &Self) -> f32 { 3.14 * self.r * self.r }
}
```

- A type's methods are written in the module that declares it, in `impl` blocks with no trait, for a struct or an enum. A built-in type takes a method through a trait alone, `impl Double for i32`; the methods the built-in types have are the library's, in blocks marked `@lang`, which are an error outside of `hype.core`. A tuple takes none. Refused: any module of the package, as in Rust and Go, where no one file shows what a type does; any package, as Swift's extensions, where two add one name and [no program can have both](https://doc.rust-lang.org/error_codes/E0390.html).
- **An `impl` block of functions may be for some arguments of its type alone**: `impl Grid<u8> { ... }`, `impl<T> Matrix<T, 3, 3> { ... }`, `impl<T> Pair<T, T> { ... }`. Each parameter of the block stands in its header, or nothing says what it is, as in [Rust](https://doc.rust-lang.org/error_codes/E0207.html). A name is declared once for the type, whatever the headers: the function is found by its name, and the value is then held to the header as an argument is to a parameter's type, so `Grid(cell: 1).sum()` makes the `1` a `u8`, and a `Grid<i32>` there is an error that shows the header. Refused: a name for each header, as in Rust, by which two headers that overlap have to be found; no such block, as in [Go](https://go.dev/ref/spec#Method_declarations), whose receiver names parameters alone. Cost: whether `g.sum()` is there depends on what `g` holds.
- **A `comptime` binding in an `impl` block of functions is named after its type**: `pub comptime HP_MAX = 100_i32` in `impl Player` is `Player.HP_MAX`, `Self.HP_MAX` in the block, and an effect's likewise. It is all that a module's is, `&Player.TABLE` and an argument of a type among it, but no name for a type. As in [Rust](https://doc.rust-lang.org/reference/items/associated-items.html#associated-constants) and [Swift](https://docs.swift.org/swift-book/documentation/the-swift-programming-language/properties/)'s `static let`. Its name is that of no function and no variant of the type, nor one that `Self.fields` and its like read. Refused: one in a trait, for each impl to state, until a program needs it, as a trait's function with no `self` does it. Cost: a second way to say what `fn hp_max() -> i32 { 100 }` says.
- **In a block with parameters it is computed for each list of arguments the program uses**, `Grid<T>.CELLS`, and its body is checked once, as a function's is; one that asks what a parameter is, `T.name`, is checked for each and states its type. It is then no argument of a type, `Array<T, Self.CELLS>`, until a program needs it: whether two such types are one would have to be told before either is computed, which [Rust](https://doc.rust-lang.org/reference/items/generics.html#const-generics) refuses too.
- **A struct's field may have a default, a value known at compile time**: `struct Command { program: &Str, folder: Option<&Str> = None }`, and `Command(program:)` leaves it out. A pattern for any struct of another package ends in `..`, so a struct that gains a field with a default breaks no other package. As [Zig](https://ziglang.org/documentation/0.17.1/#Default-Field-Values) has, and [Rust plans](https://github.com/rust-lang/rfcs/blob/master/text/3681-default-field-values.md). Refused: every field set always, by which a struct whose fields are all exported breaks whoever builds it with each one it gains; the `..` asked for only where a struct has a default, as its first one then breaks the patterns before it. Cost: a field left out by mistake is no error where it has a default, and another package is not told of one added.
- **A default is a `comptime` value of the field's type**, each value of the struct with its own: two that leave out a `Mutex<i32> = Mutex.new(4)` share nothing. It sees the names of the struct's module, `Self` and the struct's parameters, and no other field. It is computed where it is declared, used or not, so its author is told of a wrong one, and in a struct with parameters for each list of arguments a value leaves it out with. Refused: an expression computed at each value, as [Kotlin's](https://kotlinlang.org/docs/functions.html), by which a value runs code that nobody sees in it; one computed [only where it is left out](https://github.com/rust-lang/rfcs/blob/master/text/3681-default-field-values.md), as Rust plans.
- **A default gives no right and no type**: a struct is built only where each of its fields is seen, so a private one with a default is an error to leave out elsewhere, which Rust [leaves open](https://github.com/rust-lang/rfcs/blob/master/text/3681-default-field-values.md#privacy-building-structs-with-private-defaulted-fields), and `G(n: 1)` of `struct G<T> { first: Option<T> = None, n: i32 }` states its `T` as any call does. Fields that hold to each other, as a least and a most, should have none, as [Zig warns](https://ziglang.org/documentation/0.17.1/#Faulty-Default-Field-Values): nothing checks it.
- **A variant's field has no default**, until a program needs one, and neither has a field of a struct whose fields a `comptime` block writes.
- **A function's parameter has no default**, so a call shows every argument, and a function with many options takes a struct of them, as [Google's guide for Go](https://google.github.io/styleguide/go/best-practices.html) has it. Refused: a default as in [Kotlin](https://kotlinlang.org/docs/functions.html), a second way to pass options, by which a call hides one; a message for `assert` alone, a rule for one function. Cost: a comment above an `assert` says why, and an `if` with a `panic` prints more values.
- `hp:` is short for `hp: hp`, in a value and in a pattern, of a struct, a variant or a tuple, as in [Gleam](https://gleam.run/news/supercharged-labels/), and in a pattern `mut hp:` is short for `hp: mut hp`. A value and its pattern are then one text. Refused: `Player(name, hp)` for both, where a value reads as a call; for a pattern alone, which reads as positions and is none.
- A method is a function of its type: `p.heal(5)` is short for `Player.heal(&mut p, 5)`, which may be written too.
- An `impl` block holds no `extern` function.

### Enums

```
enum Shape {
    Circle(r: f32),
    Rect(w: f32, h: f32),
    Empty,
}

let shape = Shape.Circle(2.0)

let area = match shape {
    .Circle(r) => 3.14 * r * r,
    .Rect(w:, h:) => w * h,
    .Empty => 0.0,
}
```

- A variant is declared in parentheses, `Circle(r: f32)`, as it is built and matched, and as Swift [declares a case](https://docs.swift.org/swift-book/documentation/the-swift-programming-language/enumerations/). A struct keeps its braces, as an item with members. Refused: `struct Vec2(x: f32, y: f32)`, where a long struct with `pub`, text and attributes a field reads worse; braces for both, two shapes for each variant.
- A variant's fields are always named: there is no `Circle(f32)`. One with none has no parentheses, `Empty`, where it is declared, built and matched. Refused: `Empty()`, as Rust has beside it, a second spelling.
- An enum has a variant at least. `Never` is the type with no value, and `struct Tag { }` a type that only tells two others apart, as in `Id<Tag>`. Refused: `enum Nothing { }`, as in [Rust](https://doc.rust-lang.org/reference/items/enumerations.html#zero-variant-enums) and [Swift](https://github.com/swiftlang/swift-evolution/blob/main/proposals/0102-noreturn-bottom-type.md), a second type with no value, which is not taken where any type is.
- A variant of one field is written without its name, `Shape.Circle(2.0)`, in a value and in a pattern, and in no other way, so `Some(x)`, `Ok(x)` and `Err(e)` are no exception. A `comptime for` in its value names the fields still, as how many there are is not known where it is written. Refused: structs too, which are read by their fields' names; both forms. Cost: a variant that gains a field is written another way.
- `match` must cover every variant; otherwise it is a compile error. An arm that no value reaches is one too, as a `_` after every variant. Arms are separated by commas. The second is an error and no warning, as in Zig: a `_` that runs for no value would take a variant added later without a word.
- A pattern binds fields by name, as a tuple's does: `w:` binds `w`, `w: wide` binds `wide`. A name it binds starts with no capital letter, so `Red =>`, which would take every value, is told from the variant `.Red`; a `let` of one name alone may. It may also be `_`, which matches anything; a number, `bool`, character or string literal; a pattern inside a pattern, `Some(.Circle(r))`; or `A | B`, whose sides bind the same names. There are no ranges, until somebody needs them.
- A name in a pattern is a new one, so it cannot be that of a constant seen there, a `comptime` binding of a value or a value parameter: `Some(LIMIT)` is an error that shows where `LIMIT` is declared, and `Some(n) if n == LIMIT` or `x is Some(n) && n == LIMIT` compares with it. A `let` or a parameter that is a name alone declares it, and may hide one. Refused: the constant's value matched, as in [Rust](https://doc.rust-lang.org/reference/patterns.html#identifier-patterns), where an import added changes what a pattern means; the name bound, which reads as a test and matches anything. Cost: an arm that tests a constant has a guard, and does not count toward covering every case.
- **A variant is named by `.Circle` where the place states its enum, in a pattern and in a value**, and by `Shape.Circle` anywhere: `kind == .Comma`, `open(path, .Read)`, `fail .NotFound`. A value's place states it where its type is written, and of `==` by the left side; `fail` goes by the error of the function, and by no `From`. `let k = .Comma` is an error, as nothing says [its type](#bindings). No statement starts with one, as a line that starts with `.` continues the one before, so a block that ends in a variant alone names its enum. `hype fmt` leaves either as written, as shortening one may leave a `use` that nothing reads. As [Swift](https://docs.swift.org/swift-book/documentation/the-swift-programming-language/enumerations/) and [Zig](https://ziglang.org/documentation/master/#Enum-Literals). The user's choice. Refused: the short form in patterns alone; the long one an error where the short one stands; the type always. Cost: two spellings, and a search for `Shape.Circle` misses the short ones.
- `match a, b { .Int(x), .Int(y) => x == y, _, _ => false }` matches several values, a pattern for each in every arm, as Gleam's [multiple subjects](https://tour.gleam.run/flow-control/multiple-subjects/). They are evaluated in order, and one written later may not change one before it, nor a reference that one is reached through. An `|` is of one value's pattern. Refused: a tuple made to be matched, whose names nobody reads; one `_` for all of them, which reads as a pattern left out; an `|` between whole rows, as Gleam's, where a comma binds tighter than in a pattern. Cost: a comma parts patterns in an arm, and arms.
- An arm may have a guard, `Some(n) if n > 0 => ...`, after its patterns and on the line of the last. Such an arm does not count toward covering every case, as in Rust and [Kotlin](https://kotlinlang.org/docs/control-flow.html#guard-conditions-in-when-expressions). Refused: `is` with `&&` alone, where a `match` with one arm under a condition writes its fallback twice.
- A guard reads what its arm binds and takes or changes none of it, and what is matched stays as it is until the guard is answered, as in [Rust](https://doc.rust-lang.org/reference/expressions/match-expr.html#match-guards). Nor does it change a reference that what is matched is reached through: of `match r.kind`, a guard assigns neither `r.kind` nor `r`, and it may change another field of `*r`. It is a condition as an `if`'s: what an `is` in it binds holds in the arm. It is asked once, of the first side of an `|` that matches, as [Python's](https://peps.python.org/pep-0634/#guards). Refused: asking again for each further side that matches, as Rust, by which an effect in a guard may happen twice.
- `@non_exhaustive` marks an `export enum` that may gain variants: a `match` or a `let` in another package covers those by `_`, which is no arm that nothing reaches, and its own package names every variant. As Rust's [attribute](https://doc.rust-lang.org/reference/attributes/type_system.html#the-non_exhaustive-attribute) and Swift's [`@nonexhaustive`](https://github.com/swiftlang/swift-evolution/blob/main/proposals/0487-extensible-enums.md). A `comptime for` over the variants covers them all, as it is unrolled where the enum is known. Refused: every `export enum` so, where callers lose the check on most; none so, by which each new `IoError` breaks every `match` on one; a struct marked so, until one needs it. Cost: an author has to think of it early, as the marker breaks each `match` with no `_`.
- **A pattern in a `let` that may not match has an `else`, which leaves**: `let .Trait(at) = parent else { return None }`, and what it binds holds from there on. A pattern that matches every value has none. `Some` and `Ok` stand in no such `let`, as [`else` and `catch`](#errors) open them. As Rust's [`let` with `else`](https://doc.rust-lang.org/reference/statements.html#let-statements). The user's choice. Refused: a `match` whose other arm only leaves, by which the rest of a function stands in the first. Cost: a second use of `else`, told by the pattern.
- `x is pattern` is a `bool`, and what the pattern binds holds after an `&&` and in what an `if` or a `while` guards: `if world.find(id) is Some(p) && p.hp > 0 { ... }`. It binds as a comparison does, above `&&` and below `|`, so `x is A | B` is one test, and takes what it tests as a `match` does. Any pattern may stand there, but for one that every value matches. As C#'s [`is`](https://learn.microsoft.com/en-us/dotnet/csharp/language-reference/operators/is) and Rust's [let chains](https://doc.rust-lang.org/edition-guide/rust-2024/let-chains.html). Refused: `if let p = find(id)`, which tests for one variant and says nothing of it; a test that binds nothing, where most variants take a `match` to open; `!is`, as `!(x is None)` says it.
- A name that `is` binds where nothing can read it, under `!` or `||` or last in a value, is an error, and `_` or `..` stands there. Refused: a name that holds after an `if` that returns, as C#'s, which a reader has to work out from the branches.
- What `is` tests ends with what it binds: after the branch where the test holds, and before the `else` where it does not, as Rust's [2024 edition](https://doc.rust-lang.org/edition-guide/rust-2024/temporary-if-let-scope.html) has it. A must-close value ends where the test does not hold if no variant left holds one.
- `==` compares a value where its type has `Eq`, a variant with no field too, and `is` opens one or names several. The compiler takes `os is Os.Linux` as well. Refused: an error for it, as a type with no `Eq` has no other test.
- Which variant an `Option` or a `Result` is, `is` asks as of any enum: `x is Some(_)`, `x is None`, `r is Ok(_)`, `r is Err(_)`, and what is tested is whole after it. A must-close value is given to a test as to a `match`, `file.move() is Some(f)`, and `(&file) is None` looks at one. Refused: `is_some()` and the like beside it, as in [Rust](https://doc.rust-lang.org/std/option/enum.Option.html#method.is_some), a second spelling for two enums alone. Cost: a call after the test takes parentheses, `(x is Some(_)).then(...)`.
- A struct, variant or tuple pattern names each field once, and `..` at its end stands for those it leaves out, whatever their number, as in Rust. It stands for no field private to another module, so what a module keeps to itself is not left out unseen. Refused: no `..`, where a pattern names every field to use none. Cost: a field added is not seen where a `..` stands.
- A pattern reads the value it matches and copies the parts it binds. A part that is not copied is taken from a value given with `.move()`, `match msg.move() { ... }`, and what the pattern does not bind of that value ends where the arm begins.
- A pattern matched against a reference binds references: against a `&T` each name is a `&` to its part, against a `&mut T` a `&mut`, and past a `&` on the way every name is a `&`. A literal is compared with what the reference refers to. It holds wherever a pattern stands, inside another one too, and a name alone is the reference itself. `match *m` copies and `match m.move()` takes, so what is matched says what is bound. As Rust's [binding modes](https://rust-lang.github.io/rfcs/2005-match-ergonomics.html); `mut` on a name there is an error, as in its [2024 edition](https://doc.rust-lang.org/edition-guide/rust-2024/match-ergonomics.html). Refused: parts copied where they can be and lent where not, by which a `Copy` added to a type changes what a name elsewhere is; a `&` before a name, new syntax on most arms.

```
fn grow(shape: &mut Shape) {
    match shape {
        .Circle(r) => *r += 1.0,
        .Rect(w:, h:) => *w *= 2.0,
        .Empty => (),
    }
}
```

### Tuples

A tuple is a struct without a name. Fields are always named. Destructuring goes by name; order does not matter.

```
fn range(xs: &[i32]) -> (min: i32, max: i32)

let r = range(&xs)
Out.print(r.min)
let size = (w: 800_i32, h: 600_i32)

let (min:, max:) = range(&xs)
let (min: lo, max: hi) = range(&xs)      // under different names
for (key:, value:) in &scores { ... }
```

- There are no unnamed tuples and no access by index (`.0`).
- Methods and traits cannot be added to a tuple with fields: use a struct for that, as in [Swift](https://github.com/swiftlang/swift-evolution/blob/main/proposals/0283-tuples-are-equatable-comparable-hashable.md). `()` has no methods of its own, and may have a trait. Refused: one's own traits for a tuple, by which it has methods, a struct's job. Cost: a tuple goes nowhere a trait is asked for, unless the language gives it that trait.
- Two tuples are the same type if their names and types match, in any order: `(h: 600, w: 800)` is a `(w: i32, h: i32)`.
- What its fields do in turn goes by their names, as two tuples of one type may be written in two orders: `(z: 1, a: 2)` evaluates `1` first, as it is written, and `a` is destroyed and reflected before `z`. The fields of a struct go in the order declared. Refused: the order written, by which one type does two things.
- The empty `()` means "no value".

### Traits

As in Rust, without the complex parts.

- Included: methods, default implementations, bounds on parameters, associated types, operator overloading, `dyn`.
- Not included: specialization, generic associated types, `impl Trait` in arguments.
- **A trait says what its associated type may be, as it does of a parameter**: `type IntoIter: Iterator` holds each impl to the bound where the impl is written, and code generic over the trait uses it; `@unsized type Output` lets it be of no size of its own, as [Rust's `type Output: ?Sized`](https://doc.rust-lang.org/std/ops/trait.Index.html#associatedtype.Output). With no mark it has one, and it is never a must-close type. An impl states the type alone. Refused: an impl checked where a generic use of it fails, far from what is wrong.
- **`&list[a..b]` is a slice of a `Vec`**, by the library's `Index` of each kind of range, whose `Output` is `[T]`: a type of the program is indexed as an array is, and a slice stands behind a `&` or a `&mut` there too. The list, the start and the end are evaluated once, in that order. Refused: a method for it, `list.slice(a, b)`, a second spelling of what an array and a slice have.
- **A call that a method of the type itself and one of a trait both fit is an error**, where the module has both in scope: `Point.score(&p)` names the first and `Count.score(&p)` the second. One private to another module does not fit, and a call on a type parameter goes by its bounds. Refused: the type's own first, as in Rust, [Kotlin](https://kotlinlang.org/docs/extensions.html) and [C#](https://learn.microsoft.com/en-us/dotnet/csharp/programming-guide/classes-and-structs/extension-methods), by which a method added to a dependency takes over a call without a word. Cost: such an addition may stop a program that uses the package until its call names one.
- An impl of a trait is written in the module that declares the trait, or the type it is for, or a type given to the trait: `impl Mul<Vec2> for f32` stands in `Vec2`'s module. Such a type is written itself, with no bare type parameter before it, and a `&T` stands for its `T`. An effect's impl is placed the same way. No two impls of one trait fit one type. Refused: anywhere in either package, [Rust's own width](https://doc.rust-lang.org/reference/items/implementations.html#orphan-rules), where an impl is found by a search of two packages.
- An operator on a type of the program is the method of a trait. A comparison borrows both operands, so `a == b` leaves them. Any other operator takes its operands as arguments: `a.move() + b.move()`, or `&a + &b` where the operator is implemented for `&Matrix`. `a += b` is a trait of its own, whose method takes `a` by `&mut`: a type with `+` alone has no `+=`. Refused: every operator borrowing, where none can hand its buffer to the result; `a += b` made of `+`, which takes `a` out of a place behind a `&mut`, a move no program can write.
- A function that the compiler calls for the program is neither `unsafe` nor `async`, an operator's as any other that `@lang` marks: no call is written where the word could stand.
- A number and a `bool` have the trait of each operator they take, given by the language and not by an impl, so `largest[T: Ord]` takes any integer: `Eq` for a number and a `bool`, `Ord` for an integer, `Neg` for a float and an integer with a sign, `Rem` and those of the bits, `BitAnd`, `BitOr`, `BitXor`, `Shl` and `Shr`, for an integer, `Not` for one and for a `bool`, and the other arithmetic traits and their assign forms for every number, of two operands of one type. It gives `Show` and `Parse` the same way. And `Hash` for an integer of any width, a `bool` and a `char`, by which numbers that are equal hash alike in every width; a float has none, as a NaN is not equal to itself. An impl that fits one of these is an error. A float has no `Ord`, as in Rust: a NaN stands nowhere in an order, and a sort that took one would be wrong with no error.
- `Eq` is the operator alone: a value is not promised to equal itself, as a NaN does not, so generic code takes no `x == x` for true. A type that is the key of a `Map` promises more, by its `Hash`: its values equal themselves, two equal to a third are equal, and equal ones hash alike. A float has no `Hash`. As [Rust parts the two](https://doc.rust-lang.org/std/cmp/trait.Eq.html). Refused: a trait beside `Eq` for the promise, which only a key needs.
- A type gives `a[i]` by two traits: `Index`, whose method takes `&Self` and returns a `&`, where the place is read or borrowed, and `IndexMut`, over `&mut`, where it is assigned or borrowed to change. A type that is only read implements the first. Refused: one trait with both, where a view that is only read has no `a[i]`; values through `get` and `set`, which leave `&v[0]` nothing to borrow.
- `index_mut` is called last: after the parts of the place, the right side of an assignment and the other arguments of a method. So `items[a].x = items[b].x`, `items[a].hit(items[b].x)` and `items[a][items[a].len() - 1] = 0` compile where `items` is a `Vec` or a type of a package, as of a slice, and so does what a `Box` holds. `a += b` reads `a` before `b` runs: where `b` uses what `a` is indexed from, `index` is called before it and `index_mut` after, and else `index_mut` alone, before it. What the program lends itself, as in `f(&mut v[0], v[1].x)`, is lent where it stands. Refused: the right side first, as in Rust, a second order for one operator; a loan while the right side runs, by which each of these takes a `let`. Cost: a second search where `b` uses the same, and an error there where the index is no copy, as a range; an index that is not there panics after the right side has run.
- A parameter takes several traits joined by `+`, `T: Eq + Show`, and a trait bounds `Self` the same way: `trait Ord: Eq` is implemented only for a type that implements `Eq`, and may use what `Eq` declares.
- **A struct or an enum bounds its parameters as a function does, and each signature, `impl` and field that names it states the bound too**: `struct Peek<I: Iterator> { iter: I, held: Option<I.Item> }` holds what `I` gives, and `fn first<I>(p: &Peek<I>)` is an error at `Peek<I>`, as [in Rust](https://doc.rust-lang.org/reference/items/generics.html). A bound that only a method needs belongs to its `impl`, as Rust's [guidelines](https://rust-lang.github.io/api-guidelines/future-proofing.html#data-structures-do-not-duplicate-derived-trait-bounds-c-struct-bounds) advise. What a `comptime for` gives a member is held to the bound in each type of the struct, where it is known. Refused: the bound implied wherever the type is named, as [Go](https://go.dev/ref/spec#Method_declarations) has it of a method's receiver, by which a signature does not say all it asks. Cost: the bound is written again at each.
- **A type that holds itself by what an `impl` gives is an error at the field that names the associated type**: with `type Item = Peek<Chain>` in the `Iterator` of `Chain`, a `Peek<Chain>` has no end.
- A `&dyn Shape` or a `&mut dyn Shape` is taken from a reference to any type that implements `Shape`, of the same mutability, and calls `Shape`'s methods, and those of the traits it builds on, through a table of them. As in Rust, a trait has a `dyn` only if each of its functions takes `self` and has no parameters of its own, and names `Self` nowhere past its `self` but in an associated type, `Self.Item`; one that takes `self` by value is no obstacle, and is not called through the `dyn`. The same holds of each trait it builds on. None of them states a bound that is given `Self` as an argument.
- **A `dyn` states each associated type of its trait, and of those that one builds on**, after the trait's arguments and in any order: `&mut dyn Iterator<Item = i32>`. A value goes behind it only where its own are the same, and a function that names `Self.Item` is called through it. As [Rust](https://doc.rust-lang.org/reference/types/trait-object.html) has it. One that is missing is an error where the `dyn` is written, as a caller would not know what `next` gives. Refused: `type Item = i32` in the brackets, a longer way to say it.
- **A bound states them alike**, `fn total<I: Iterator<Item = i32>>(it: &mut I)`, as in [Rust](https://doc.rust-lang.org/reference/paths.html#grammar-GenericArgsBinding): in its scope `I.Item` is `i32`, a call is held to it, and a type parameter stated there is found from what the type gives, `T` of `[T, I: Iterator<Item = T>]`. What a trait states of one it builds on, `trait Numbers: Iterator<Item = i32>`, is so for whoever has the trait, and a `dyn Numbers` leaves it out. A bound states no type that holds a reference or a `dyn`, as nothing there says which value's the lifetime is: a type parameter stands for it, whose lifetimes are those of what the type gives. Whether two impls overlap goes by their headers alone. Refused: an associated type with the lifetimes of whichever type is given, which a body could let out for any.
- **No impl gives a `dyn` a trait that it has from what is behind it**, as [Rust](https://doc.rust-lang.org/error_codes/E0371.html) has it, nor does one for an `@unsized T` where the trait has an associated type: `T` may be the `dyn`, and one of its types would be what the impl gives and what the `dyn` states. Refused: the second allowed, which lets [safe Rust read a value as one of another type](https://github.com/rust-lang/rust/issues/57893).
- A `dyn` is taken as one of a trait its own builds on, through any number of traits: with `trait Solid: Shape`, a `&dyn Solid` where a `&dyn Shape` is asked for, a `&mut dyn Solid` as a `&mut dyn Shape`, and a `Box<dyn Solid>` as a `Box<dyn Shape>` of the same allocator. Never the other way, as a `dyn Shape` does not say what it was made of. As in Rust since [1.86](https://blog.rust-lang.org/2025/04/03/Rust-1.86.0/).
- A method is looked for in its type's own `impl` blocks and in the traits the file declares or names with `use` that the type implements, or for a type parameter in its bounds. Two traits that give one name are an error: `Eq.eq(&a, &b)` names the trait, and `T.eq(&a, &b)` or `Point.eq(&a, &b)` the type.
- An associated type after a type parameter, `T.Item`, is looked for in the parameter's bounds and the traits these build on, and two that each have one are an error, as [in Rust](https://doc.rust-lang.org/error_codes/E0221.html). Refused: the first or the last bound's, by which the order of a list says what a type is; and a form that names the trait, until a program needs it. In an impl, `Self.Item` is the one it states and `I.Item` the one of `I`'s bound, in `impl<I: Iterator> Pair for I` too.
- **Where a type is known, what its associated type stands for is written itself**: `Counter.Item`, and `Self.Item` in an `impl` of no trait, are errors. Refused: the type looked up in the one impl that has it, a second way to write it.
- **The header of an `impl` names no associated type, and neither does a bound**: `impl<I: Iterator> Holds<I.Item> for Held<I>` and `fn put<I: Iterator, T: Put<I.Item>>` are errors, as the bounds that give one are read after them, and whether two impls overlap is told from the headers alone. An argument left out there is written where its default is one: `Peek<I>`, of a `struct Peek<I: Iterator, V = I.Item>`. **Nor do they name a `comptime` value**: `impl Show for Grid<u8, WIDE>` is an error that asks for the number, as to compute one may call what an impl holds. Refused: the value computed as the header is read, as Rust does, where one that calls a function of a trait waits on the impls it is there to find.
- **A parameter's associated type is open where its bound gives the trait, and known where only an impl does**: with `impl<I: Iterator> Pair for I { type Out = i32 … }`, what a call through `Pair` gives of an `I: Iterator` is an `i32`, and of a `P: Pair` a `P.Out`, as a caller may be of any type that has the trait. Refused: the impl's in both, by which the trait's own default body could return an `i32` for `Self.Out`.

```
trait Shape { fn area(self: &Self) -> f32 }
fn total<T: Shape>(xs: &[T]) -> f32
```

### Numbers

An integer that overflows is always a panic, as there is one kind of build. There are no implicit conversions: the two operands of an operator have one type.

```
let a: u8 = x + 10              // panic if the result does not fit
let b = x.wrapping_add(10)      // wrapping only explicitly
let c = i64.from(n)             // conversion only explicitly
```

- An integer has any width from 1 to 64 bits: `i1` to `i64` and `u1` to `u64`, beside `isize` and `usize`. Floats are `f16`, `f32` and `f64`. A value is stored in 1, 2, 4 or 8 bytes. `i` or `u` before a number from 1 to 64 names a type and nothing else, so a program cannot declare `u2`. Refused: widths past 64, arithmetic on several words in the interpreter and every backend; 8, 16, 32 and 64 alone, as Rust, Go and Swift, by which a type does not tell its range.
- **`f16` is IEEE 754's binary16, a number like the others**: half the memory of an `f32`, for weights of a model, vertices, colors and samples. A program stores in it and computes in `f32`, `f32.from(x)`, as its [documentation](../library/core/src/half.hype) says: the largest is 65,504, and ones added up in `f16` stop at 2,048. Refused: a type to store alone, whose results differ from a GPU's; one of the library, as [.NET's `Half`](https://learn.microsoft.com/dotnet/api/system.half), with no literals; none, as [Go](https://github.com/golang/go/issues/32022), for want of processors that compute on it; `bf16`, which no instruction of the x86-64 floor rounds to and a `u16` holds, until a program needs it.
- **Each operation on it rounds to `f16`**, so processors with its arithmetic and those without, x86-64's here, [give one result](research/2026-12-25-f16.md#is-it-rounded-once). Refused: `f32` kept through an expression, as [GCC does unless told](https://gcc.gnu.org/onlinedocs/gcc/Half-Precision.html), by which `a + b + c` differs between them; x86-64's AVX512-FP16 where a processor has it, as what is tested is what runs. Cost: on x86-64 a sum in `f16`, each waiting for the last, takes 2.9 ns a step for `f32`'s 0.4.
- A number literal has no default type. It takes the type its place states: an annotation, a parameter, a field, the return type, or the operand, branch or element beside it. Beside a value of a type of the program it is what the `impl` of the operator takes, and where there are several, what the one does that takes what the operand could be: `v * 2.0` is of the `Mul<f32>` of a vector that has a `Mul<Vec3>` too, `m * Vec3(x: 1.0, y: 0.0, z: 0.0)` of a matrix' `Mul<Vec3<f32>>`, as in Rust, and with a `Mul<f64>` beside it an error that asks for a suffix. Elsewhere it carries a suffix, always after an underscore: `5_i32`, never `5i32`. Refused: Rust's fallback to `i32`; Go's untyped constants, a literal that takes a type per use.
- Numbers are written as in Rust: decimal, `0x`, `0o`, `0b`, with `_` between digits. A float has a digit on both sides of the point, so `5.drop()` is a method call. A decimal number starts with no `0` before its digits, `007`, which C reads in base 8, and an exponent is `1e5` or `1e-5`, with no `E` and no `+`.
- A literal with no point and no exponent is an integer: `let x: f32 = 5` is an error.
- A literal's type is settled inside its own statement, [as every type is](#bindings): `mut n = 0` is an error whatever is assigned to `n` below it.
- A `-` written before a number is part of the literal, so `-128_i8` fits its type. Where a method, a call or an index follows the number, `-2.5.floor()` is an error, and parentheses say which is meant, `(-2.5).floor()` or `-(2.5.floor())`, as JavaScript asks for them in [`-2 ** 2`](https://developer.mozilla.org/en-US/docs/Web/JavaScript/Reference/Operators/Exponentiation). Refused: Rust's rule, by which `-2.5.floor()` is `-2.0` and nothing tells of it; the `-` as part of the number there too, where `-x.floor()` differs from the same with the number put in.
- `T.from(x)` converts between any two number types and panics if the value does not fit, as an operator does. `T.wrapping_from(x)` keeps the low bits of an integer as an integer's, and `T.checked_from(x)` gives an `Option<T>`, `None` where `from` panics: `i32.checked_from(2.9)` is `Some(2)`, as it drops a fraction and rounds as `from` does. These are the numbers' own and no impl of the `From` trait, which holds the conversions that cannot fail, so `?` never narrows a number. A float to an integer drops its fraction, toward zero, and panics on a NaN; a number to a float rounds to the nearest, and a finite one that would round to infinity does not fit, as of an `f16` any from 65,520 on, an integer too. Refused: infinity for it, as Rust's `as` gives, where `f32.parse` of the same number is an error. As Swift's [integers](https://developer.apple.com/documentation/swift/binaryinteger). Refused: `from` only where every value fits, as Rust, an `else` at each narrowing in a program whose `+` panics with none.
- An integer has `x.count_ones()`, `x.leading_zeros()` and `x.trailing_zeros()`, each a `u32` and of the bits its type has: of zero, the last two are the type's width.
- `x.pow(n)` of an integer takes a `u32` and panics where it does not fit, as `*` does; `x.abs()` panics for the smallest number of a type, as `-x` does, and an unsigned type has none.
- `a.mul_wide(b)` of two `u64` is their product in 128 bits, a `(high:, low:)`, as the curves of cryptography are made of it. It is an operation of the language, as one instruction gives both halves on x86-64. Refused: four products of 32 bits, twice the time.
- A float has `x.sqrt()`, `x.floor()`, `x.ceil()`, `x.trunc()` and `x.mul_add(y, z)`, `x * y + z`. Each is the exact result rounded once, as [IEEE 754](https://en.wikipedia.org/wiki/IEEE_754) asks of a processor, so every target and the compiler's own arithmetic give the same number; the bits of a NaN are the processor's, as those of `+`. One that is computed as the program is compiled is the positive quiet NaN with no payload, WebAssembly's [canonical one](https://webassembly.github.io/spec/core/syntax/values.html#floating-point), so one source is one program on whatever host compiles it. Refused: the NaN of the target's processor, a table of the payload rules of each; an error, by which `0.0 / 0.0` could not be written. Cost: the same expression may give other bits as the program runs. `x * y + z` is rounded twice, always. Refused: the compiler joining the two by itself, as Go does where [the language allows it](https://go.dev/ref/spec#Floating_point_operators), by which a sum changes with what stands around it and with the processor.
- `exp`, `ln`, `log2`, `log10`, `pow`, `sin`, `cos`, `tan`, `asin`, `acos`, `atan` and `atan2` of a float are the exact result rounded once too, so a program computes one number on every system, however it is worked out. An angle is in radians, `y.atan2(x)` is that of the point `(x, y)`, and `x.pow(y)` takes a float. What has no result is a NaN, `(-1.0).ln()` as `(-8.0).pow(0.5)`, and what is special is as [IEEE 754](https://en.wikipedia.org/wiki/IEEE_754) and C have it: `x.pow(0.0)` is 1 for a NaN too. Refused: the system's own, which differ in the last digit, as [Rust's](https://doc.rust-lang.org/std/primitive.f64.html#method.sin) may "by platform, Rust version, and can even differ within the same execution". Cost: [5 to 16 ns for an `f32` and 13 to 65 for an `f64`](research/2026-12-27-core-measured.md#elementary-functions).
- `x.abs()` of a float clears its sign, and `x.round()` is the nearest whole number, of two as near the one further from zero, as in C and [Rust](https://doc.rust-lang.org/std/primitive.f64.html#method.round). Refused: the even one, as [Python's](https://docs.python.org/3/library/functions.html#round), by which `2.5` gives 2.
- `i32.parse(text)` reads a number, of the library's trait `Parse`, which every number has and a type of a program implements with an `Error` of its own. The whole text is the number, with no white space and no `_`: for an integer a sign, `+` too, and digits, and an unsigned type takes no `-`. A float takes digits, then a point with digits after it, an exponent, both or neither, `1`, `1.5`, `1e2` and `1.5e2`, and `inf` and `NaN`, as `Show` writes them. It is the nearest float there is, of two as near the even one, so what `Show` writes reads back as itself; one past the largest is `OutOfRange`, and one nearer to zero than the smallest is zero. The error is `Empty`, `NotANumber` with the byte that cannot stand where it does, or `OutOfRange`. Refused: a function with no trait, which generic code cannot call; one that gives an `i64`, which each caller narrows; `5.` and `.5`, which no literal is.
- `/` rounds toward zero, and `%` has the sign of its left side. Dividing an integer by zero is a panic, with either. The smallest number of a signed type divided by `-1` does not fit and is a panic; its remainder is `0`. Refused: Rust's panic on that remainder, an overflow of a division nobody wrote.
- A shift by a count below zero, or not below the width of its type, is a panic. `<<` drops the bits it moves out, and `>>` keeps the sign.
- A float follows IEEE 754: no operator on one panics, `1.0 / 0.0` is `inf`, and a comparison with a NaN is false, `!=` aside. A conversion of one is checked, as any is.
- `+ - * /` and `< <= > >=` take numbers. `%` and `& | ^ << >>` take integers: a float's remainder is a function of the library, `x.remainder(y)`, exact and with the sign of `x`, as C's [`fmod`](https://en.cppreference.com/w/c/numeric/math/fmod). Refused: `%` for it, which looks like the one of an integer and takes the longer the further apart the two are. A shift takes integers, a shift's two operands of one type like any other's. `==` and `!=` take numbers, `bool` and `char`, and `< <= > >=` take `char` too. `&&` and `||` take `bool`, and `!` a `bool` or an integer, whose bits it flips. `-x` takes a float or an integer with a sign.

```
let n = 5_i32
let big = 1_000_000_u64
let mask = 0xff_u8
let half = 0.5_f32
let tiny = 2.5e-3_f64
let x: f32 = 5.0
let flags: u3 = 0b101
```

### Several numbers at once

`core.simd.Simd<T, N>` is `N` numbers of the type `T` in one value, worked on together by the processor. What others chose, and what it is worth, is [here](research/2026-12-24-simd.md).

```
use core.simd.Simd

fn count_lines(text: &[u8]) -> usize {
    let newline = Simd<u8, 32>.filled(10)
    mut count = 0_usize
    mut at = 0_usize
    while text.len() - at >= 32 {
        count += Simd<u8, 32>.load(&text[at..]).eq_each(newline).count()
        at += 32
    }
    count + count_one_by_one(&text[at..])
}
```

- It is a type of the library for every target, typed by its parts, as Rust's [`Simd<T, N>`](https://doc.rust-lang.org/std/simd/struct.Simd.html), and a program written once with it gives the same numbers on each. Refused: one type of 128 bits with the parts in each operation's name, as WebAssembly's, by which a mix of kinds compiles; the processor's own types, as Go's [`archsimd`](https://pkg.go.dev/simd/archsimd), written once for each.
- `N` is 2, 4, 8, 16, 32 or 64, whatever the processor has, and a value larger than a register is several of them. Refused: 128 bits at most, half the speed where registers have 256; the number of parts the machine has, as Go's and Highway's, by which a sum of floats depends on the machine. Cost: where registers are of 512 bits a program does not use them.
- `T` is `u8` to `u64`, `i8` to `i64`, `usize`, `isize`, `f16`, `f32` or `f64`. Another is an error where the type is written, and another `N` where a value of it is made. What a processor has no instruction for, as a product of `u64`, takes several, and the documentation says so.
- It is an ordinary value, copyable, with no `unsafe` and no question to the processor, and computed at compile time too. It lies in memory as `Array<T, N>` does, aligned as it, and `Simd.of` and `to_array` go between them. Refused: `from` for `of`, by which `Simd.from([1_u8, 2])` does not know its type; a type that a function of C takes.
- `load` takes the first `N` numbers of a slice, at any address, and `store` writes them. A shorter slice is a panic.
- `+`, `-` and `*` of integers panic where a part does not fit, as a number's, and `wrapping_add` and its like and `saturating_add` stand beside them. So `+` means one thing, and generic code over `Add` takes a vector, as in [Zig's](https://ziglang.org/documentation/master/#Vectors) safe builds. In C a checked sum of `i32` [took](research/2026-12-24-simd.md#a-checked-sum) 1.8 times as long as one that wraps. Refused: a `+` that wraps, as Rust's, one operator with two meanings; none for integers, as Swift's. Division is a float's.
- `==` gives one `bool`, as of any value. `a.eq_each(b)` and `a.lt_each(b)` give a `Mask<T, N>`, with `any`, `all`, `count`, `to_bits`, `select(yes, no)` and the operators of bits. It is its own type, as a processor holds it in different ways; in memory it is integers of the parts' width, all ones or zeros.
- Where processors differ there is one answer. `a.min(b)` and `a.max(b)` give a NaN where either is one, as WebAssembly's, and `-0.0` is less than `0.0`. `table.lookup(places)` has a table of 16 bytes and any number of places, and one past the table gives 0. `a.mul_add(b, c)` is rounded once. `a.sum()` of floats adds the second half to the first, then the halves of that. The bits of a NaN are the processor's, as a number's.
- A shift has one count, a `u32`, for all parts, and one not below the width is a panic. A count for each part waits for a program.
- `from_each` converts each part as a number's `from` does and panics as it does, several at once between `f16` and `f32`, and `wrapping_from_each` keeps the low bits. `Simd<u64, 2>.from_bits(a)` reads the same bytes as other parts, the lowest first, and a size that differs is an error. Refused: `a.cast<u64, 2>()`, as a call of a method states no argument of its own.
- Parts are put in another order by `rotated<1>(a)`, which moves each one place along and the last around, by `a.reversed()`, and by `lookup` for any other of bytes. Refused: the order in square brackets, as Rust's `simd_swizzle!`, for which arrays would have to be parameters of generic code. Cost: an odd order of larger parts is written as places of bytes.
- `a.aes_round(key)` is x86-64's round, the key added last, and `a.aes_last_round(key)` the one that mixes nothing. `a.mul_carryless(b)` takes the first part of each. The rounds that undo wait for a program.
- No operation branches on its parts or makes an address of them, a check that panics aside, so cryptography may use them.
- Loops are not made into vectors by the compiler, as is [decided](../compiler/hype/codegen/AGENTS.md). Who wants one writes it.

### Strings

`Str` is built into the language: UTF-8 of no size of its own, held behind a reference. A string literal is a `&Str`, which owns nothing. The owning `String` lives in the library and needs an allocator. What a `&Str` refers to is written `*text`, a place as what a slice refers to is: it is compared, measured and lent, `*a == *b`, `(*a).len()`, `&*a`, and it is no value, so `let t = *a` is an error.

A literal with `${...}` is not a string but a recipe of the built-in type `Fmt`. It allocates nothing: the function it is passed to decides what to do with the text. Refused: `{x}`, by which every brace of a text is doubled.

```
let s: &Str = "hello"
mut t = String.new(alloc)

Out.print("${p.name}: ${p.hp} hp")                      // straight to output, no memory needed
let line = String.from(heap, "${p.name}: ${p.hp} hp")   // build a string on the heap
log.append("${p.name} died at ${pos.x}, ${pos.y}")      // append to an existing string

Out.print("${items.len()} ${m.get("x")}")   // any expression on one line, with a text in it too
Out.print("${price:.2} ${id:x} ${n:5}")     // precision, hex, width
Out.print("{ and } cost $5")                // a brace and a dollar alone are text
Out.print("\${name}")                       // the text ${name}

let usage = "
    Usage: ${name} "file"
      -h   help
"
```

- A `"` that ends its line opens a text of several lines, and a `"` closes it as a `}` does, at the start of a line as far in as the one that opened it. The lines between stand deeper, and the white space they share is taken off, as in [Nix](https://nix.dev/manual/nix/2.28/language/string-literals) and [Julia](https://docs.julialang.org/en/v1/manual/strings/). A `"` between needs no escape; escapes and `${name}` are those of every string. The text has the line ends between its lines, one byte each whichever the file has, and none at its end. A line that starts with other white space than the first, a tab against spaces, is an error. So is a line that is no deeper and closes nothing, which is told at the opening quote. Lines that all start with white space of their own write the first as `\x20`. Refused: `"""`, a second kind of string with rules of its own; a string that runs to the next `"` on any line, as Rust's, where each quote in it is escaped and a missing one takes the rest of the file; a mark at the start of each line, as Zig's `\\`, by which no text is pasted as it is.
- Any other string closes on the line it opens on. The escapes are Rust's, `\n`, `\r`, `\t`, `\\`, `\"`, `\'`, `\0`, `\xNN` and `\u{...}`, and `\$`, which keeps a `${` text.
- `&text[a..b]` is a part of a text, by its bytes, as a slice's is by its values. A place inside a character is a panic, as in Rust, so a `Str` is UTF-8 always. A single byte is `text.as_bytes()[i]`. Refused: a method, a second spelling; a position of a type of its own, as Swift's [`String.Index`](https://developer.apple.com/documentation/swift/string/index), where a lexer keeps numbers.
- A character is written `'a'`, with the same escapes. Its type is `char`: one Unicode scalar value, stored in four bytes, compared as its number is, and turned into a `u32` only by `u32.from(c)`. `char.from(n)` takes any integer and panics on one that is no character's number, where `char.checked_from(n)` is `None`.
- Any expression stands in a substitution, one with a text in it too, whose own substitutions may hold more, as in [Python](https://peps.python.org/pep-0701/) since 3.12. It ends on its line, so it holds no text of several. Refused: no text inside, by which the value takes a `let` of its own; one across lines, as Python's, where a missing `}` takes the rest of the file. Cost: a quote that is missing is told less exactly.
- Substitutions are checked at compile time. After a `:` stands how the value is written: the fewest characters it takes, `.` and the digits after a float's point, or `x` for an integer in base 16, as `${price:8.2}` and `${id:4x}`, each number at most 65535. A number stands at the right of its width, anything else at the left. A `0` before the width of a number writes zeros in place of the spaces, after the sign: `${n:05}` of -7 is `-0007`, and an infinity and a NaN have spaces still. A width of `0` is an error, as it says nothing. A width is for the language's own types; a type of the program is written by its `Show` alone.
- A value is turned into text by the `Show` trait, which can be derived. The numbers, `bool`, `char` and `Str` have it, and a reference shows what it refers to. A float is written by the fewest digits that read back as it, always with a point, `2.0`, or with an exponent where it is below `1e-5` or from `1e16` on; `.2` rounds what the float is exactly, and a half to the even digit. An integer in base 16 below zero is written by its bits.
- **A text and a `char` inside another value stand in quotes**, with the escapes of a literal: `${tags}` is `["a, b"]`, one text, and `Some("a")` and the fields of a derived `Show` do as much, as in [Swift](https://developer.apple.com/documentation/swift/array/description). A text alone stays as it is, in `${name}`. A `Show` written by hand picks, `out.show(&value)` for a value inside its own and `out.write("${value}")` for a text of its own. Refused: no quotes, by which `[a, b]` is one text or two; quotes where a test prints a value alone, two spellings of one value. Cost: a list of texts for people is joined by the program.
- `Out.print`, `String.from` and `append` take any value with `Show`, a literal with substitutions among them. `Out.print` ends the line, and panics where the standard output takes no more; `Out.write` gives that error back instead. A pipe nobody reads is no other case, on any system: the signal `SIGPIPE`, by which Linux and macOS end a program there, is ignored, as in [Rust](https://doc.rust-lang.org/beta/unstable-book/compiler-flags/on-broken-pipe.html) and [Python](https://docs.python.org/3/library/signal.html#note-on-sigpipe). Refused: to end by it where the pipe is a standard stream, as [Go](https://pkg.go.dev/os/signal#hdr-SIGPIPE), by which `Out.write` never gives its error. Cost: `program | head` ends with a panic's line.
- Substitutions are evaluated at once, left to right. Their effects belong to the function the literal is written in.
- `Fmt` holds references to the substituted values and lives as long as the statement it is written in: it is an argument, not a `let`, and is the type of no field. Build a `String` to keep the text. A literal with no substitution is a `Fmt` where one is expected.

```
@unsized
trait Show {
    fn show(self: &Self, out: &mut Writer)
}

@derive(Show)
struct Vec2 { x: f32, y: f32 }

impl Show for Player {
    fn show(self: &Self, out: &mut Writer) { out.write("${self.name} at ${self.pos}") }
}
```

### Closures

Rust syntax. Capture is by reference; `move` captures by value.

A closure type is written like a function signature. How the closure is passed says what the callee may do with it, as for any value.

```
fn each(self: &Vec<T>, f: &fn(&T))             // called many times; captures are only read
fn for_each(self: &Vec<T>, f: &mut fn(&T))     // called many times; captures may be changed
fn run(f: fn())                                // takes the closure and calls it at most once

let bonus = 10_i32
players.each(|p| Out.print(p.hp + bonus))

mut total = 0_i32
players.for_each(|p| total += p.hp)
players.each(|p| total += p.hp)                // error: the closure changes total, each takes &fn

run(move || store(name.move()))
players.each(print_player)                     // a plain function fits too
```

A closure written as an argument has no `&`, as the parameter says how it is passed. One that a name holds is lent or given, as any value:

```
let add_bonus = |x: i32| x + bonus             // a value of a type of its own
apply(&add_bonus)
add_bonus(1)

mut grow = |x: i32| total += x                 // changes what it captured
values.for_each(&mut grow)

let double: &fn(i32) -> i32 = |x| x * 2        // captures nothing: a constant in place
apply(if is_fast { add } else { slow_add })
```

- **A closure is a value of a type of its own**, a struct of what it captured, as in [Rust](https://doc.rust-lang.org/reference/types/closure.html). So a `T` may be one, two closures are never of one type, and a place that takes several states `&fn`. A name that a `let` gives a closure or a function holds one: `let f = |x: i32| x + n`, `let g = add`. Its parameters state their types, [as every name's is known where it is declared](#bindings), and what it returns is what its body gives, so `?` and `fail` are errors in it, where nothing says what they leave with.
- **What its body does with what it captured says how it is passed**: as a `&fn` where it reads, as a `&mut fn` where it changes, and by `.move()` alone, once, where it gives a capture away. A call by its name does the same. Any of them is given as a `fn`: `run(f.move())`.
- **A closure is not copied**, as a struct with no `@derive(Copy)` is not. Refused: a copy where each capture is one, as in Rust, by which a new capture ends the copies of code elsewhere.
- **A closure that captures something is bound before a `let` lends it**: `let f: &fn() = || Out.print(n)` is an error that says so, as `let r = &make()` is. Refused: such a `let` that holds the closure to the end of the block, an exception to how long a value in no place lives.
- **A `fn` type takes and gives no closure of its own type**, as `&fn() -> T` with a `T` that is one: a `Box<fn>` is what a function gives.
- **An `async` closure is written where an `async fn` is taken**, and no `let` holds it by a type of its own, until a program needs it: its run lies in what holds it.
- **A `fn` held by value is not lent**: `each(&f)` of an `f: fn()` is an error, as it is called at most once and a `&fn` any number of times.
- **What a `fn` held by value captured ends with it**, where nothing called it, as any value a function is given does.
- **A closure's parameter is a pattern that matches every value**, as a `let`'s is, `pairs.each(|(key:, value:)| …)` and `|mut n| …`, and the argument is given to it whole. As in [Rust](https://doc.rust-lang.org/reference/expressions/closure-expr.html). A function's parameter is a name, as its type stands beside it.
- **A function is given as a `fn` by its name**, and the `fn` type says its arguments: `apply(same)` of `fn same<T>(x: T) -> T`. `apply(same<i32>)` states them, as in [Go](https://go.dev/ref/spec#Instantiations), C# and Rust.

- **`return`, `?` and `fail` leave the innermost function or closure**, as in [Rust](https://doc.rust-lang.org/reference/expressions/return-expr.html), and what a closure ends in is `Ok(x)` and no `Err(e)`, as what a function does: `apply(|| Ok(parse(text)? + 1)) catch _ { 0 }` handles the error in the function around it. Refused: a closure that runs to its last expression, by which each `?` of a task or a thread needs a function; a `return` that leaves the function around it, as in [Kotlin's inline functions](https://kotlinlang.org/docs/inline-functions.html#returns), which a stored closure cannot do. Cost: the `return` in `players.each(|p| ...)` ends one call, not the function a reader sees around it.
- Where the function called states no type for what a closure returns, as `fn lock<T>(f: fn(&mut S) -> T) -> T`, a closure with one of the three takes it from the place of the call: `let n: Result<i32, Error> = state.lock(|s| Ok(parse(s)? + 1))`. With no such place it is an error, and so is a `?` or a `fail` where the error alone is not stated, as `let r = run(|| { a()?` and then `Ok(()) })` with `fn run<E>(f: fn() -> Result<(), E>) -> Result<(), E>`. Refused: the type of the first exit, by which the order of two lines decides it. [Rust](https://doc.rust-lang.org/error_codes/E0282.html) refuses it too.
- **A closure takes no must-close value for its own**, as a `fn` is called at most once and may never be, which would leave the value open. It borrows the value, or has it as an argument of the call, where it is really handed over.

A closure is stored in a field or returned in one of two ways: borrowed as `&fn`, or owned as `Box<fn>`, which needs an allocator and is called as a `&fn` is. **A field is called in parentheses, `(button.on_click)()`, and `button.on_click()` is a method alone**, as in [Rust](https://doc.rust-lang.org/book/ch13-01-closures.html), so a method added later changes no call. Refused: the field where the type has no method of that name, by which a library's new method or one more `use` changes what a call runs. Types after the name of a method are its generic arguments, `x.size<u64>()`, as those after a function's are, and `Conv<i32>.of(x, 4)` has the trait's own. A `fn` type with no effects holds a closure whatever effects it uses, in a field as in a parameter: such a closure carries its effects and stays inside the function that wrote it. One that outlives its writer names its effects in its type, and whoever calls it supplies them. Refused: a `fn` type that is pure beside a longer one that takes effects, as Scala's `->` and `=>`, the longer written by nearly every function that takes a closure.

```
struct Rule { check: &fn(&Player) -> bool }             // borrowed: cannot outlive the closure
struct Button { label: String, on_click: Box<fn{dyn Out}()> }

fn make_adder(heap: Heap, n: i32) -> Box<fn(i32) -> i32> {
    Box.new(heap, move |x| x + n)
}

fn press{Out}(b: &Button) {
    (b.on_click){Out}()          // as the type of the field says
}
```

- A `fn` type or a `dyn Trait` ends with `+ Send`, `+ Sync` or both where its value crosses to another thread: `&fn(&mut T) + Sync`, `Box<dyn Shape + Send>`. After a result they are the function's, whatever that result is: in `fn() -> &dyn Shape + Send` the function is `Send`, and a `dyn` with its own stands in parentheses, `fn() -> &(dyn Shape + Send)`. Refused: the `dyn`'s, by which a type put in for a parameter changes whose they are; an error that asks for parentheses, as [Rust](https://doc.rust-lang.org/error_codes/E0178.html) has for `fn() -> Foo + 'a`, for what has one meaning. See Threads and async.

## Errors

`Option<T>` and `Result<T, E>` are ordinary generics with no special notation. **A value is wrapped by hand, `Some(x)`, `Ok(x)` and `Ok(())`**, an absent one is written `None`, and an error is returned with `fail`. So a line that returns shows what it returns, in a function and in a closure, and a bare value there is an error that shows it wrapped. A whole `Result` is handed on as it is. As [Rust](https://doc.rust-lang.org/std/result/index.html). The user's choice. Refused: a value that is wrapped by itself, as in [Kotlin](https://kotlinlang.org/docs/null-safety.html) and [C#](https://learn.microsoft.com/en-us/dotnet/csharp/language-reference/builtin-types/nullable-value-types#conversion-from-a-nullable-value-type-to-an-underlying-type), by which the signature alone tells; both, two ways to return one thing. Cost: a function that gives nothing and may fail ends in `Ok(())`.

```
fn find(id: u32) -> Option<Player>

fn parse(s: &Str) -> Result<i32, Error> {
    if s.is_empty() { fail Error.Empty }
    Ok(42)
}
```

`?` after an expression propagates the error or the absence upward. On an `Option` it works only in a function that returns `Option`. An error of a different type is converted by `?` automatically if the conversion is declared through `From`.

```
let dmg = world.find(id)?.weapon()?.damage

impl From<ParseError> for Error {
    fn from(e: ParseError) -> Error { Error.Parse(e.move()) }
}
let n = i32.parse(text)?         // ParseError becomes Error
```

`else` after an `Option` gives a default value or an exit. `catch` does the same for a `Result`, and names the error, or drops it as `_`. Both bind loosest, above assignment alone.

```
let w = player.weapon() else default_weapon()
let p = world.find(id) else { fail Error.NotFound }

let cfg = load(path) catch e {
    Out.print(&e)
    return
}
let cfg = load(path) catch _ { default_config() }

if world.find(id) is Some(p) { Out.print(p.hp) }
```

- `else` takes no `Result` and `catch` no `Option`, as [Zig](https://ziglang.org/documentation/master/#catch) has `orelse` and `catch`, so a default for what failed is never taken for one of what is not there. An error is dropped by `catch _`, by `.drop()` or by `let _ =`, [each on purpose](#syntax), which is the user's choice. Refused: `else` for both, where a file with a mistake in it reads as a file that is not there; `catch _` as the one way to drop an error, by which one search finds each that a program ignores; `catch e` for each, where nothing tells an error that is dropped from one forgotten. An error that is must-close is not dropped so. Cost: a default for a `Result` is longer.
- `Option` and `Result` have no `unwrap_or`, as `else` and `catch` do it and make the default only where it is needed. Cost: in a chain of calls it takes parentheses, `(name.strip_suffix(end) else name).len()`, and a reference to a value written in the default, `else &0`, ends with it.
- An error is returned by `fail e` alone: an `Err(e)` written as what the function or the closure returns is an error. The `v(…)` of a [loop over the variants](#reflection) is none, as one `return` is written for them all. A whole `Result` is handed on as it is, and an `Err(e)` is a value anywhere else. Refused: both, two ways to leave with an error.

A panic ends the program immediately, in whichever thread it is, without stack unwinding; this simplifies the backend. Where several threads panic, the first alone prints. A signature does not show that a function may panic, nor what a closure it calls or the end of a value does, which are effects of [the function that wrote them](#destructors). At compile time a panic becomes a compile error.

- A panic prints `path:line:col: panic: message` on standard error and the program exits with status 101, the same when interpreted. The path starts at the package's folder, `src/main.hype`, and a dependency's with the name it declares, `hype.std/src/vec.hype`, with `/` on every system. What the interpreter alone finds wrong in a run is placed the same way. Refused: `SIGABRT`, as C's `abort`, which Windows has not; the path as an error of the compiler prints it, by which the folder `hype` runs in changes the program's bytes; a dependency's by its folder's name, which two of them may share.
- **A program that runs out of stack panics with `panic: out of stack`**, and names no place, as none is known. A thread has 8 MiB, and so has the first where the system gives it as much. The system tells of it as the last page is touched, and `std` answers, so it costs nothing until then. Refused: the end the system gives, which says nothing or `Segmentation fault`; a check at the start of each function, which would know the place, for some instructions in every call. A fault by unsafe code or by a C library still ends the program as the system has it.
- A program panics by calling the library's `panic("index ${i} out of range")`, which the compiler supplies. The built-in checks print fixed text: `integer overflow`, `division by zero`, `index out of bounds`. `assert(condition)` panics where the condition is false, in every build, and prints the sides of a comparison written in it. Refused: a message for `assert`, made from values evaluated where the condition holds too.
- `panic` returns `Never`: the built-in type with no value, taken wherever any type is expected. It is also the type of `return`, `break`, `continue`, `fail` and a `loop` with no `break`. A function that never returns declares it: `fn fatal(message: &Str) -> Never`. Refused: a `panic` keyword and no such type, where a function that always panics cannot say so. What is written after a call that returns `Never` is not reached: a value moved before the call is still there where the branch did not run.
- **A `Never` states no type parameter**: `f(n)` and `f(|| n)` of a `Never` leave the `T` of `f` open, and where nothing else states it the caller writes it. Refused: `T` as `Never` where nothing else states it, as [Rust falls back](https://doc.rust-lang.org/edition-guide/rust-2024/never-type-fallback.html) since its edition of 2024, a type that the reader does not see, which that change had to repair; it can be taken later with no program broken.
- **A pattern of a `Never` value is held to no type**, as no such value is made, and each name it binds is a `Never`: `let (a:, b:) = panic("later")`. Of the sides of a `|`, the first that has a value says of which type a name is, in any order: `Err(x) | Ok(x)` of a `Result<i32, Never>`. What it names, a type and its fields, is still to be there.
- `unreachable()` and `not_implemented()` of the library panic at the line that calls them, with the fixed texts `reached unreachable code` and `not implemented`, and return `Never`. `unreachable()` is for where the lines around it show that no run comes to it; `panic("a field's node is its declaration")` says why where they do not. It is checked in every build. Refused: a text for either, a second way to write a `panic` with a reason; [Zig](https://ziglang.org/documentation/master/#unreachable)'s, which a fast build takes as never reached, so a wrong one does anything at all with no `unsafe`; Rust's two names for code not written, [`todo!`](https://doc.rust-lang.org/std/macro.todo.html) and `unimplemented!`, which differ in what they promise; a marker by which any function reports its caller, a hidden argument for the sake of these two.
- Each call of `not_implemented()` is a warning, told by the rules of [a deprecated use](#attributes), so a program is run while it is half written and no call is forgotten: ``warning: `not_implemented` is called: a run that comes here ends``. Refused: an error in `hype build`.

## Comptime

`comptime` appears in only four positions: a binding, `if`, `for` and `match`. A `comptime` value can be used in types; a `let` value cannot.

- **The type of a field names any `comptime` value**, as that of a parameter does: `cells: Array<u8, WIDE>`, and `size_of<Header>()` as well as a number. One that needs the size of the struct it is a field of is an error, as it needs its own value. Refused: only a value that names no function and no type, by which a constant works and the same constant computed by a call does not.

```
comptime MAX = 64_usize
comptime table = build_table()

comptime if MAX > 32 { ... }       // the branch is chosen at compile time
comptime for f in fields { ... }   // the loop is unrolled at compile time
comptime match target.os { ... }   // the arm is chosen at compile time

fn fill(buf: &mut Array<u8, MAX>)

mut t = table                      // a mutable variable with a compile-time initial value

impl<T, N: usize> Array<T, N> { ... }                // N is a comptime value inside
struct Matrix<T, R: usize, C: usize> { ... }
```

- **A parameter in `< >` with a type after its colon is a value, and one with a trait a type**, `struct Matrix<T: Copy, R: usize>`, with no word, as all in `< >` is known as the program is compiled. The user's choice. Refused: `comptime R: usize`, as Rust's `const R: usize`, a word that says it again.
- **`comptime _ = assert(size_of<Node>() == 32)` checks as the program is compiled, and names nothing.** Refused: a name that nobody reads.
- **A value parameter is of an integer type, or, of a function, a text**, `fn embed_text<PATH: &Str>()`. Two texts are one argument where their bytes are. Refused, until something needs it: a text as the parameter of a type; a parameter of any type that is compared, as Zig has it.
- **What is known as the program is compiled stands in `< >`, and what is not in `( )`**, for each function, those of [reflection](#reflection) too: `p.field<"hp">()`, `f.attr<Range>()`. So a call shows which of its arguments are which, and a variable among the first is an error of one rule. Refused: `p.field("hp")`, where a rule that nothing shows refuses a variable; a parameter in `( )` with a mark, as [Zig](https://ziglang.org/documentation/0.17.1/#Compile-Time-Parameters) has it, a second way beside `< >`, which a call does not show. Cost: `()` with nothing in them.

One function runs as the program is compiled or as it runs, by where it is called, as in [Zig](https://ziglang.org/documentation/0.17.1/#Compile-Time-Expressions). Refused: a mark on each function that may be called so, as Rust's `const fn`, which repeats what the call says: a signature shows effects, so one with none may, but for `unsafe` code that asks the system, and a binding beside the function, `comptime CHECKED = table()`, holds it to that. Refused too, until a function needs it: a mark on one that runs in no program, as C++'s [`consteval`](https://en.cppreference.com/w/cpp/language/consteval).

Comptime code ends: one value takes 100,000,000 steps, 10,000 calls inside one another, 8 MiB of their locals and 1 GiB of the heap at most, and 128 others at most wait on it, whose trees and its own nest 16,384 levels together. More is an error at the value, the same on every machine. Refused: no bound, by which a loop that never ends hangs the compiler; a time, by which a fast machine alone compiles a program.

Comptime code has no effects: calling a function that has any is a compile error, inside a `with` too. The same source gives the same program, and compiling a package touches nothing on the machine but the cache a missing package is fetched into. Refused: effects that run as the program is compiled, where every dependency's build must be audited.

A `comptime` binding is given the heap by a function's body, and its value is what the function returns:

```
comptime WORD_COUNT = fn(heap: Heap) -> usize {
    mut seen: Map<&Str, ()> = Map.new(heap)
    for word in &WORDS { seen.insert(*word, ()) }
    seen.len()
}
```

- **It takes `heap: Heap` and nothing else, and has no effects**, in a module and in a body alike. The body tells it from the name of a type, `comptime Count = fn(heap: Heap) -> usize`. Refused: a heap that comptime code finds by a name, `comptime.heap`, a value from nowhere in a language with no global; one that each function which takes a `Heap` is given where it is called at compile time, by which one call has two forms; an allocator of a type of its own, with which no function that names `Heap` works. One with no parameter is an error, as a block says that.
- **It states its result, and no type stands after the binding's name**, as `comptime A: T = fn(heap: Heap) -> T` would say one thing twice. Nor has it a `from`: what it gives can refer to nothing but the program's data.
- **What it allocates ends with it**, but for what its result refers to: `found.move().into_box().leak()` is the program's data, each block written there once, however many refer to it. That is what `leak` says as a program runs too, so one function serves both. Refused: a function for compile time beside it, as Rust's [`const_make_global`](https://doc.rust-lang.org/std/vec/struct.Vec.html); a function that runs at compile time alone, as C++'s `consteval`, [a color](https://www.open-std.org/jtc1/sc22/wg21/docs/papers/2022/p2564r3.html) that spreads to its callers; an array of a stated length alone, which takes a second run to learn how many there are.
- **A result holds no `Vec`, `Map` or `Box`**, whose destructor would free, as the program runs, what no allocator gave. What it refers to in the heap is of types that are `Copy`, or texts, as [all such data](#data-known-at-compile-time): an `Atomic` there would be changed in memory that is only read.
- **The limits of the steps and of the memory of comptime code hold.**
- **Any other `comptime` value has no function around it**, so `return`, `fail` and `?` in one are errors, as `break` outside a loop is: one that needs an early way out is written as such a function. Refused: a `return x` that gives the binding its value, a second way for a block to give one.

### Data known at compile time

```
comptime PRIMES: Array<u32, 4> = [2, 3, 5, 7]
comptime NAMES = ["red", "green", "blue"]

fn primes() -> &[u32] { &PRIMES }
fn weekend() -> &[Day] { &[Day.Sat, Day.Sun] }  // a constant in place
fn name(color: usize) -> &Str { NAMES[color] }

sort(&mut PRIMES)                               // an error: `PRIMES` never changes
```

- **`&NAME` of a `comptime` binding refers to the binding's own data**, and so do `NAME[i]`, `NAME.len()` and `for x in &NAME`, which copy nothing more than they read. Refused: a copy lent, by which a function gives a table through a closure, or builds it on the heap.
- **Only where its type is `Copy`.** A value with a destructor would end once for each use, and an `Atomic` would be one place that every use changes, as [Rust](https://doc.rust-lang.org/reference/destructors.html#constant-promotion) has it of a value with neither a destructor nor interior mutability. A `&` to another is of a copy, which ends as any value does. Cost: a plain struct needs `@derive(Copy)` to be lent for good.
- **A constant in place is lent for good too**: `&[1, 2]`, `&5`, `&Point(x: 0, y: 0)`. It is a literal, one with a `-` before it, a `comptime` binding's name, a struct, a tuple, an array or a variant of constants, or a `&` to one, of a type that names no type parameter. So is a closure that captures nothing, and a function's name, which have nothing to copy or to end: `let f: &fn(i32) -> i32 = |x| x + 1`. One that uses an effect holds it as a capture, and one in a function with a type parameter is of a type that names it. Refused: `comptime` names alone. Cost: whether a value lasts is no longer said by a name.
- **An operator and a call make no constant**: `&(a + 1)`, `&(1 / 0)` and `&f()` are of a value that ends with its statement, whatever they hold, so nothing is computed where a reference is taken, and nothing can fail there. Rust took them in and [had to narrow it](https://rust-lang.github.io/rfcs/3027-infallible-promotion.html), as a division by zero in a branch that never runs stopped the build.
- **A `&` to a value parameter of a generic is of a copy**, as its data would be each instance's own.
- **`&mut NAME` is an error**, and so is a method that takes `NAME` by `&mut`: it would change a copy that nobody sees. So is a `&mut` of what `f.attr<X>()` or `T.attr<X>()` gives, as each is such data. `mut mine = NAME` makes a copy to change, and `&mut [1, 2]` is a new value. Refused: a warning, as Rust's [`const_item_mutation`](https://doc.rust-lang.org/rustc/lints/listing/warn-by-default.html#const-item-mutation), after which the change is still lost.
- **A `comptime` value may hold references** to texts, to other such data and to constants in place, and to a block of the heap that [a function computed](#comptime), and none to a `fn` or a `dyn`. One to a local of the run is an error that says what ended. Refused: a table of positions in one long text, which every program would write anew.
- **Whether two of them have one address is not said**, as of [Rust's constants](https://doc.rust-lang.org/reference/items/constant-items.html), so equal data may be written once.

### Code under a condition

```
@when(test)
fn sample(heap: Heap) -> Map { ... }            // there for the tests alone

@when(ROWS_MAX > 64)
fn spill(map: &Map) { ... }                     // by any `comptime` condition

fn enter(map: &Map) {
    spill(map)                                  // an error, whatever `ROWS_MAX` is
    comptime if ROWS_MAX > 64 { spill(map) }    // allowed
}
```

- **`@when(condition)` before an item says in which builds it is there, and all of it is checked in every build.** The condition is any `comptime` expression that is a `bool`. An item under one is named only where its condition is known to hold; anywhere else is an error, on every machine, as Swift has it of what a [system's version](https://docs.swift.org/swift-book/documentation/the-swift-programming-language/controlflow/#Checking-API-Availability) brings. So one check covers every combination, and none has to be tried. Refused: Rust's [`#[cfg]`](https://doc.rust-lang.org/reference/conditional-compilation.html), where what is off is not read, so an error in it waits for the build that turns it on.
- **A condition is known in the item that states it, in the file that does, and in the branch of a `comptime if` or the arm of a `comptime match` that asks for it**, an `else` knowing that it does not hold. What follows is told through `!`, `&&`, `||`, `is`, a module's `comptime` binding, an [option](#options), `test`, and `target.os` and `target.arch`, each of which is one at a time. Sixteen names that lead one to another are followed, `target.os` as one of them, and what is past them is asked by its name. So is a binding that is written out by more than 256 facts, one counted wherever it stands. Refused: no bound, by which names in a circle would lead nowhere, and a few lines whose names double each time would keep a compiler busy for ever. Any other expression holds where the same one is asked, name for name: `ROWS_MAX > 64` does not say `ROWS_MAX > 32`. Of two conditions at once 16 such expressions are told apart; past that, one is known under itself alone. Refused: a condition of flags alone, as Rust's, by which a number or a function of the program cannot ask; reasoning about numbers, whose limits nobody could tell from an error.
- **`test` in a condition is whether the tests are built**, true in the whole of what `hype test` builds, its dependencies among it, so an `export` item under `@when(test)` is for the tests of every package. A `comptime if test` may ask for it in a body too, as Rust's [`cfg!(test)`](https://doc.rust-lang.org/std/macro.cfg.html). Anywhere else it is a name like any other. Refused: `test fn` for what the tests share, which reads as a test. Cost: a test can pass on code that no user runs.
- **`bench` in a condition is whether the benches are built**, as `test` is for `hype test`. In a build one of the two holds at most, so what both share is under `@when(test || bench)`.
- **An `impl` is there where all that its header names is**, and an inherent one may state more. An `impl` of a trait states none, nor does an item of a trait, so a bound never holds in one build and not in another. Refused: a condition there, by which code that is checked once calls a function that is not there. Cost: an `impl` for one build alone needs a type or a trait under that condition.
- **What the language names, `main` among it, takes no condition**, and the `@default` of an effect is there wherever the effect is. A test or a bench may take one: where it does not hold, it is not run.
- **A name is still declared once.** Two items of one name are an error, whatever their conditions, and what differs from system to system is one function with a `comptime match`. Refused: a function for each system, as Kotlin's [`expect` and `actual`](https://kotlinlang.org/docs/multiplatform-expect-actual.html), by which a name has several places.
- **A whole file is under the condition of its first line, `@when(target.os == Os.Windows) module`**, after its doc comment. Refused: a file's name, as Go's [`_windows.go`](https://pkg.go.dev/cmd/go#hdr-Build_constraints), a second way to say it; a list in the manifest, by which nothing in the file says so.
- **No module stands inside a file.** Rust has `mod` in one to hold what a condition turns on, which here stands before each item. Refused, as a path in a `use` would no longer say which file.

### Names for types

A `comptime` binding of a module names a type as it names a value:

```
comptime TyId = Id<TyKind>
pub comptime Area = &fn(Size) -> i64
comptime Size = (width: i64, height: i64)

fn kind(program: &Program, ty: TyId) -> TyKind
let first = TyId(index: 0)
```

- It is the same type, not a new one: a `TyId` is taken wherever an `Id<TyKind>` is. A type told from another is a struct of one field. As in [Rust](https://doc.rust-lang.org/reference/items/type-aliases.html), [Kotlin](https://kotlinlang.org/docs/type-aliases.html) and [Go](https://go.dev/ref/spec#Type_declarations)'s `=`. Refused: `type TyId = …`, a second way to name what is known at compile time, and a word that says an associated type in a trait and its impls; [Zig](https://ziglang.org/documentation/master/) names every type by its `const`. Cost: a name keeps nothing apart that the type does not.
- Which binding is a type is told by names alone, before anything is computed: one that states no type and whose first name is a type's, under any `&`, `*`, `[ ]`, `( )`, `fn` and `dyn`. `&LIMIT` is a value and `&Player` a type, and `()` is a value. Refused: a type as a value that runs compute, as Zig's, by which a struct could not be read before the program is run.
- It stands wherever the type would: in a signature, a field, a generic argument, an `impl`. It makes a value, `TyId(index: 0)`, takes one apart, and stands before a dot, `TyId.first()`, `Tile.Wall`, with the arguments it holds, as `Self` does. One for what is no struct, no enum and no type with functions stands where a type does alone: a value of `comptime Pair = (x: i32, y: i32)` is written `(x: 1, y: 2)`. It is imported, seen and `@deprecated` as any item. Refused: as Rust, whose alias makes no value of a tuple struct.
- It has no parameters, `comptime Table<T> = Map<Id<T>, T>`, until a program needs one.
- It is declared in a module alone. In a body a name stands for a type [that is read of another](#reflection), known by its traits, so a type written out there is an error. Kotlin has none in a body either.
- An error says the type, `Id<TyKind>`, and not the name it was written by, which would have to be carried through every type that is inferred. What it names is checked where it is declared, used or not.

### Reflection

A type parameter carries information available at compile time: `T.name`, `T.fields` (each with `f.name` and `f.type`), `T.variants` (each with `v.name`, `v.index` and `v.fields`), `T.is_copy`, `T.is_enum`, `T.is_number`, `T.id`. A field is read by its name, `x.field<f.name>()`, of a value of any type that has one. Refused: `x.get<f>()` beside it, a second way to read one.

```
fn debug<T>{Out}(x: &T) {
    Out.print(T.name)
    comptime for f in T.fields {
        Out.print(f.name)
        debug(&x.field<f.name>())
    }
}

fn show<T>{Out}(x: &T) {
    comptime if T.is_number { print_number(x) } else { debug(x) }
}
```

- `comptime for` goes through the `fields` or the `variants` of a type alone. It is unrolled per type, and each iteration is checked with its own field type. No `break` or `continue` leaves it: which turns there are is settled before the program runs. The loops of one body take at most 10 000 turns, those of a loop inside another counted each time.
- **`T.variants` holds the variants of an enum, and of a struct or a tuple one**, with the type's name and its fields, so one body serves them all. It holds none for any other type. `T.fields` holds the fields of a struct or a tuple, for a body that is of those alone, and none for a type with no fields; asked of an enum it is an error, as its variant says which fields a value has. The user's choice. Refused: no variant of a struct, by which each derived function is written twice. Each reads the same in the body of a type with `Self`: `Self.fields`.
- `T.fields.len()`, `v.fields.len()` and `T.variants.len()` count them, and `v.index` is a variant's place among them, from 0 in the order declared, each a `usize`. An enum whose variants change places has other indices, so what is written to a file takes a number of its own. Refused: `v.has_one_field`, one question of the many a count answers; a search by `v.name`, which every reader of the place writes again.
- **`f.default` is an `Option` of what a struct has where it leaves the field out**, a `comptime` value of the field's type, with the arguments of the struct's put in, and `comptime if f.default is Some(value)` binds it. Refused: a `has_default` beside it, asked before. So what reads arguments or a file fills in what the struct's own value would. It is read of a private field too, as its name is.
- **`T.id` is a `u64` that two types share only where they are one**, as Rust's [`TypeId`](https://doc.rust-lang.org/std/any/struct.TypeId.html), so a body that goes through a type which holds itself knows where it was. Another build may give another, so none is written to a file. Refused: `T.name`, which types of two modules may share.
- `comptime F = f.type` names a type, and a type is written so wherever one is: `let y: F`, `F.default()`.
- `x.field<f.name>()` is the field itself, as `x.hp` is, and is lent, set or moved as one. A field's description shows what it is and opens nothing: `T.fields` gives each with its `name` and its `type` in any module, a private one among them, and `x.field<f.name>()` is there the error that `x.hp` is, as a paper for C++26 [parts private metadata from private data](https://isocpp.org/files/papers/P3587R0.html). Refused: a private field read and no more, by which a loan of what a `Mutex` guards is had with no lock; an error at `T.fields`, by which a library's `Columns<Player>` takes only a type whose fields are all `pub`; private fields left out, which changes an equality without a word; only what a lock guards kept, where a private field changed breaks another package. Cost: a generic function shows no private field of another module, whose type implements `Show` itself.
- Every branch of a `comptime if` is checked, its moves and its borrows among it, and the chosen one alone is compiled, as C++ does [outside templates](https://en.cppreference.com/w/cpp/language/if#Constexpr_if). So the code for each system is checked on every machine, and the branches give one type, as an `if`'s do. In a body that reflects and in a turn of a `comptime for` the chosen one alone is checked, as another may hold for no type but its own. Refused: checking the chosen one alone everywhere, as Zig, where what is wrong for one system is found on it; checking all but what a condition on a type stands before, which follows each constant to what it was made of. An `else if` after it is chosen as the program is compiled too, in a block and in a list alike, as Nim's [`elif`](https://nim-lang.org/docs/manual.html#statements-and-expressions-when-statement) of a `when`; an `if` of the running program is written in the `else`'s braces. Refused: `else comptime if`, as C++'s `else if constexpr`, where a word left out is an `if` of another time; an `if` of the running program in a block alone, one text with two meanings.
- `comptime match` compiles the value of the arm it chooses, and checks every other's as a `comptime if` does. Its patterns and guards are checked as any `match`'s, so every variant has an arm, whichever is chosen, as in Zig's [`switch`](https://ziglang.org/documentation/master/#switch) on a value known at compile time. An arm binds no name, no `comptime` stands among the arms, and it is an expression alone, in no list, until a program needs any of these. Refused: a chain of `comptime if`, whose last `else` takes a variant added later without a word; a plain `match` that leaves arms uncompiled where its value happens to be known, as Zig's, one text with two meanings.
- `comptime for` and `comptime if` stand in a list between commas too, where its items are named: the fields of a generic struct, the fields of a struct's or a variant's value, and the arms of a `match`. What they hold is more of the list, and the list is checked once they are unrolled: a value still sets every field once, and a `match` covers every variant. The items of a branch that is not chosen are checked one by one, and are none of the list. As Dart's [`if` and `for` in a literal](https://dart.dev/language/collections) are elements of it. A call's arguments and an array take neither, as their items have no names, nor does a tuple's value, which would make a new type. Refused: a value set field by field, as from Zig's [`undefined`](https://ziglang.org/documentation/master/#undefined), where a missed field is not found; one declared and then set, which needs rules for the drop and the move of a part of it; a `Default` for each field, which a `Vec` has not, as it takes an allocator.
- `v(a)` as the pattern of a loop's variant binds in `a` all the variant holds, read by `a.field<f.name>()` for each `f` of `v.fields`, and `v(...)` is a value of the variant, with every field named, one alone too, and empty parentheses where it has none:

```
trait Clone {
    fn clone(self: &Self) -> Self {
        match self {
            comptime for v in Self.variants {
                v(a) => v(comptime for f in v.fields { f.name: a.field<f.name>().clone() })
            }
        }
    }
}
```

- `v(a)` binds as the pattern that names every field does: what is copied, moved or lent by one is by the other. `a` alone is no value, and `a.field<f.name>()` is the field itself, through the reference where the pattern binds one. `v(_)` matches the variant whatever it holds. Arms are made for each variant as by Zig's [`inline else`](https://ziglang.org/documentation/0.14.1/#Inline-Switch-Prongs). Refused: `Eq` and `Show` of an enum written by the compiler, an exception to a derive being an ordinary trait; `a` as a tuple of the fields, which would copy or move them all where one is read, and is no value where the enum is behind a reference.
- After an arm of a loop's variant, or a whole loop, an arm no value reaches is no error: `_ => false` after `v(b) => ...` has nothing left in a struct or an enum of one variant and is needed in every other. In a `match` written out it stays one. Refused: an error for the instance, by which a derive works for neither.
- `T.is_enum` tells an enum of one variant from a struct, where the two are written in different ways, as in a file. Refused: `variants` telling them by how many there are.
- A function that uses reflection is checked when a type is substituted, not where it is declared. Ordinary generics with bounds are still checked at the declaration. It is one whose body asks something of a type parameter or computes something of one with `comptime`; its signature is checked where it is declared, as any function's. An error in its body names the types it was found with. A value of a parameter's type has the methods its bounds give before any of the type's own, and `T.checked_from(x)` is the number's where `T` is one.

### Derived types

A type cannot be changed after it is declared, and an attribute never changes a type. A new type is built from an existing one by a generic struct with `comptime for` and `comptime if` in its body. Inside such a loop the field name is an expression.

```
struct Columns<T> {
    comptime for f in T.fields {
        f.name: Vec<f.type>,     // hp: i32 becomes hp: Vec<i32>
    }
}

struct Networked<T> {
    net_id: u32,
    dirty: bool,
    comptime for f in T.fields { f.name: f.type, }
}

impl<T> Columns<T> {
    fn new(heap: Heap) -> Self {
        Self(comptime for f in T.fields { f.name: Vec.new(heap) })
    }
}

mut cols = Columns<Player>.new(heap)
cols.hp.push(100)
```

- Methods of the original type do not carry over to the new one.
- A value is written as the type is, with the loop in its place, as `new` above is. A `comptime` that starts an argument holds such fields, so a function takes a value picked by one in parentheses of its own: `f((comptime if DEBUG { 1 } else { 2 }))`.
- `Self` is one type with its arguments, in a value as where a type is written: inside `impl<T> Columns<T>`, `Self(...)` is a `Columns<T>` and of no other `T`.
- Which fields the type has is known once each of its arguments is: `Columns<Player>` has them wherever it is written, and a function over `Columns<T>` reaches them by reflection alone, `self.field<f.name>()`. A value that leaves the arguments out takes them from the type its place states. A field is named by a name or by the `name` of a field or a variant, and two of one name are an error.
- The members are checked for each type of the struct, and an error in one names the type. What a type may hold is told from the declaration: every field of a `Columns<T>` is taken to hold what a `T` holds, whichever `comptime if` picks.
- Only a generic struct has `comptime` in its body, and an enum has none.

### Attributes

There are no macros. Comptime and attributes replace them. An attribute is written with `@`. There are only two kinds, `@derive` and markers, and neither rewrites the code it is attached to; what the compiler's own markers ask is held of it. `@when`, which is written as they are, is neither: it says [where an item is there](#code-under-a-condition).

`@derive(Trait)` is short for an empty `impl Trait for T {}`: the type gets the trait's default methods, which use reflection. A custom derive is an ordinary trait. On a generic type the impl bounds each type parameter by the trait: `@derive(Eq) struct Pair<T>` is `impl<T: Eq> Eq for Pair<T> {}`, and has the type's own bounds beside, and a trait is given its arguments in both: `@derive(Has<i32>)` bounds `T` by `Has<i32>`. `Copy` is refused where a field is not copied. Refused: a bound on each field's type, as precise as can be, which changes with a private field.

```
trait SameFields {
    fn same(self: &Self, other: &Self) -> bool {
        comptime for f in Self.fields {
            if self.field<f.name>() != other.field<f.name>() { return false }
        }
        true
    }
}

@derive(SameFields)
struct Tower { level: u8, pos: Vec2 }
```

- An impl that takes a default which reflects is checked for its type where it is written, called or not: a field with no `Eq` makes `@derive(Eq)` an error. An impl over a type parameter is checked for each type it is used with. Refused: a check at the first call, as Zig's, which leaves a wrong derive unseen.
- The library's `Eq` and `Show` have such defaults: two structs are equal where each field is, and `${tower}` is `Tower(level: 1, pos: Vec2(x: 1.0, y: 2.0))`. Two values of an enum are equal where they are of one variant and each field is, and its text is the variant as it is written after its enum, `Rect(w: 1.0, h: 2.0)`, `Circle(2.0)` or `Empty`, as Rust's derived [`Debug`](https://doc.rust-lang.org/std/fmt/trait.Debug.html) writes them. Refused: `Shape.Circle(2.0)`, longer in each place it is nested. `Option` and `Result` have both this way, so an `assert` prints one. Refused: no `Show` of them, which leaves a test nothing to print. Cost: `None` is printed where an `else` was forgotten.
- A default's body sees the fields of `Self` as the module of the impl that takes it does: a derive written beside its type may build and change it, where in any other function of another module a private field is [an error](#reflection), read or written. It holds for the fields of `Self` alone: what the body names besides is resolved in the trait's module. Refused: a read alone, with which a `Clone` or a decoder derives only for a struct whose fields are all `pub`.

A marker is an ordinary struct value attached to a field, a type, a function, a variant or a variant's field. It does nothing by itself: reflection reads it with `f.attr<X>()`. A custom marker is an ordinary struct. It is written as a struct value, and a marker without fields is written without parentheses.

```
struct Skip {}
struct Range { min: i32, max: i32 }

trait Validate {
    fn valid(self: &Self) -> bool {
        comptime for f in Self.fields {
            comptime if f.attr<Range>() is Some(r) {
                let v = self.field<f.name>()
                if v < r.min || v > r.max { return false }
            }
        }
        true
    }
}

@derive(Validate)
struct Player {
    @Range(min: 0, max: 100) hp: i32,
    @Skip cache: Cache,
    name: String,
}
```

- A marker's value is a `comptime` value of the module it is written in, computed whether it is read or not. What it is attached to has one of a type at most.
- A marker names what its module names, and nothing of the block or the type it stands in: `Self` is an error there, and `Player.TOP` is written for `Self.TOP`. So one has one value, where a block of `List<T>` has a `Self` for each `T`. Refused: `Self` where a block has no parameters, by which a parameter added to a type breaks its markers; a value for each list of arguments, by which one function has many of one marker. C#'s attributes name [no open type](https://learn.microsoft.com/en-us/dotnet/csharp/language-reference/language-specification/attributes) either.
- `f.attr<X>()` is an `Option<X>` known as the program is compiled, `None` where there is no `X`. `v.attr<X>()` reads that of a variant, and its fields' are read as any field's. `T.attr<X>()` reads the marker of a type, unless a bound gives `T` a function of the name.

A marker the compiler knows is written in lower case, any other with a capital, and what it takes is a name, not fields: `@layout(c)`, `@derive(Eq)`. `@deprecated` takes a text and `@cases` a number. Some markers are understood by the compiler and tools: `@must_close`; `@non_exhaustive`, on an `export enum` that may gain variants; `@default`, on the implementation of an effect that `main` starts with; `@lang(name)`, which names a library item the compiler must find, such as `Option` or `Destroy`; `@unsized`, on a type parameter or a trait; `@exact`, on a type parameter of a struct or an enum; `@layout(c)`, on a struct whose layout `unsafe` code relies on; `@intrinsic`, on a function with no body, which the compiler supplies; `@inline` and `@cold`, hints of speed on a function with a body, that change nothing it does; `@cases(100)`, on a test; and `@deprecated("use `push`")`, on what a program should leave. The compiler knows no other, so a misspelled one is an error, and one it gains later has the name of no program's. One that says nothing of what it is written on is an error that says where it stands, and so is one written twice, two `@derive` aside: a second is left of an edit or a merge, and says nothing. Refused: one that is passed over, as rustc [warns of alone](https://doc.rust-lang.org/rustc/lints/listing/warn-by-default.html#unused-attributes). The two spellings say who defines a marker: a word of the language, or a struct, which has a capital as every type, as in [Swift](https://github.com/swiftlang/swift-book/blob/main/TSPL.docc/ReferenceManual/Attributes.md) `@inlinable` stands beside an attribute with the name of its type. Refused: a capital for all, as [Kotlin](https://kotlinlang.org/docs/annotations.html) and [C#](https://learn.microsoft.com/en-us/dotnet/csharp/advanced-topics/reflection-and-attributes/) have, where each is a class: here `@Derive(Eq)` would look like a struct's value and be none; lower case for all, where what `f.attr(range)` gives is of a type in lower case, or of a second kind of declaration beside `struct`. Those of `core` are what the language names. What starts a program, gives memory, locks and runs the tests are `@lang` items of `std`, so [a package in its place](#packages) has them too. A program has one of each, whichever packages they are in: a second is an error that names the first. Refused: the program's own in place of the library's, by which the library's files hold errors; the compiler finding library items by their path, as Zig finds `std.builtin`, which ties it to the library's files. An `@intrinsic` function is the compiler's in any package that declares it, and the compiler checks what the declaration says. Behaviour is added around a function not by an attribute but by an ordinary function that takes a closure, so the effects stay visible.

`@deprecated` stands on whatever has a name of its own: a function, a type, a trait, an effect, a `comptime` binding of a module or of an `impl` block, a field, a variant. A function in an impl of a trait has the trait's name, and is deprecated there. Its text is a literal with no `${}` and not empty, so a reader is told what to use.

- Each use in the package being built prints ``warning: `append` is deprecated: use `push` `` in an error's form, and the command goes on and ends as it would. Refused: an error, by which marking an item is no gentler than removing it.
- No use in a dependency is told, as Cargo caps the lints of what [is not its own](https://rust-lang.github.io/rfcs/1193-cap-lints.html); nor one inside what is deprecated itself, an `impl` block of a deprecated type among it; nor the path of a `use`, which each use after it repeats; nor a field that reflection reaches, which no one names.

A test is `test "a row is as wide as the map" { }`, an item of any module, beside the code it tests. Every command checks it, `hype test` alone runs it, and no program holds it. A test fails by a panic or an error, and the tests after it still run.

- What a test takes, returns and uses is written as a function's, after its name: `test "a file is moved" fn{Fs}(heap: Heap) -> Result<(), IoError> { ... }`. It may take what `main` may, `heap: Heap` and effects that have a `@default`, and values made by chance, and it returns nothing or a `Result` of nothing. It may be an `async fn`. One that needs none of it is its name and its body, short for `fn()`.
  - Refused: `test "a row is read"(heap: Heap)`, as [MoonBit](https://docs.moonbitlang.com/en/latest/language/tests.html), which reads as a call of a text and has no place for `async` but before `test`; no parameters, as [Zig](https://ziglang.org/documentation/master/#Zig-Test), by which a heap comes from nowhere.
- Its name is a sentence, as no code calls a test: a text of one line, not empty, with no `${}` and no `\`, one of a kind in its module, so what is written, what is printed and what `--only` takes are one text. It takes no name of the module's, so a function may have the same. In a path, as a debugger shows one, it stands in quotes, `world.map."a row is read"`.
  - Refused: a mark on a function, as Rust's, `@test fn a_row_is_as_wide_as_the_map()`, a sentence written as a name; a text beside the function's name, as [Swift Testing](https://developer.apple.com/documentation/testing)'s `@Test("…") func`, two names for one test; a name in backticks, as [Swift](https://github.com/swiftlang/swift-evolution/blob/main/proposals/0451-escaped-identifiers.md) and Kotlin have, a second spelling of every name for the sake of tests.
- It takes no marker but `@cases`, and stands in no other item. `test` is a word of the language only at the start of an item, before a text, and in a [condition](#code-under-a-condition), so a module `test` keeps its name.

- **`@cases(100)` runs it a hundred times, each with other values**, which are its parameters, `test "an order reads back" fn(heap: Heap, order: Order)`: a type is made by `Made` and shown by `Show`, which `@derive` gives. The number is `comptime`, from 1 on, and stands on every test that takes a value. It is an error on one that takes none and has no `{Random}`, as each run would be alike. One that fails is made smaller, and printed with each value by its name. As [jqwik](https://jqwik.net/docs/current/user-guide.html)'s `@Property(tries = n)`, and the parameters as Go's [`f.Fuzz`](https://go.dev/doc/security/fuzz/).
  - Refused: a function of the library over a closure, which could make nothing smaller, as a panic ends the process; many runs of each test that takes a value or uses `Random`, which nobody expects of an effect; a filter that throws values away, as `assume`, until few are left. A value that holds to a rule is a type that is made to, with an `impl Made` of its own. Cost: a line and a number for each.
- **`Random` in a test repeats, marked or not**, and the cases are the same in each run, on every system: their numbers follow from the test's name. So a failure always comes again. `hype test --seed <n>` takes others. Refused: the system's numbers, by which a test fails now and then, for whom did not cause it. Cost: a test that passes finds nothing new by itself, and one of the system's own numbers cannot ask `Random` for them.

```
test "two and two are four" { assert(add(2, 2) == 4) }

@cases(100)
test "a sum has no order" fn(a: i32, b: i32) { assert(add(a, b) == add(b, a)) }

fn timed<R>{Clock, Out}(name: &Str, f: fn() -> R) -> R {
    let start = Clock.now()
    let result = f()
    Out.print("${name}: ${Clock.now() - start}")
    result
}

fn update{Clock, Out}(w: &mut World) {
    timed("update", || {
        move_units(w)
        resolve_hits(w)
    })
}
```

`hype test` runs each test in a process of its own, with all its cases; how, and what it prints, is in [the driver](../compiler/hype/testing/AGENTS.md#hype-test). With `hype`, a test that passed, that uses no effect but `Random` and of whose code nothing has changed is not run again, and is told as `ok (cached)`; `--rerun` runs it.

A bench is `bench "a key is found" fn(bench: Bench) { }`, an item with the rules of a test: where it stands, its name, its effects, that every command checks it and no program holds it. `hype bench` alone runs it.

```
use std.bench.{Bench, hidden}

bench "a key is found" fn(heap: Heap, bench: Bench) {
    let map = filled(heap, 1000)
    bench.run(|| map.get(&hidden(7_u32)))
}

bench "a list is sorted" fn(heap: Heap, bench: Bench) {
    bench.run_on(|| shuffled(heap, 1000), |list| list.as_mut_slice().sort())
}
```

- **The body prepares, and what `bench.run(|| …)` is given is timed.** What the closure returns counts as used, so the work stays. As Rust's [`Bencher::iter`](https://doc.rust-lang.org/nightly/unstable-book/library-features/test.html), and [MoonBit](https://docs.moonbitlang.com/en/latest/language/benchmarks.html), which has a call beside it for what stays. Refused: the whole body, by which what is prepared is timed; a loop, as Go's [`b.Loop()`](https://pkg.go.dev/testing#B.Loop), for which the compiler needs a rule about that loop. Cost: a parameter in each bench.
- **`bench.run_on(make, job)` makes an input for each call, and gives it as a `&mut`.** Neither making nor ending one is timed. As [Divan](https://docs.rs/divan/latest/divan/struct.Bencher.html)'s. Refused: a clock that is stopped and started, as Go's, two readings a call; nothing, by which a list is sorted once and then found sorted. Cost: a second function, and memory for the inputs.
- **A bench takes one `Bench`, and `heap: Heap` where it needs it**, and no values made by chance, as one name would have the times of many inputs. `run` and `run_on` take the `Bench` itself, so a second call does not compile. Refused: a `&mut Bench`, which the closure could not use too.
- **What is timed does not wait**, as nothing waits in a plain closure. A bench may be an `async fn`, and wait as it prepares.
- **`hidden(x)` is `x`, of which the compiler knows nothing**, so a call with a constant is not computed beforehand. It serves benches alone: no safety may rest on it, as with Rust's [`black_box`](https://doc.rust-lang.org/std/hint/fn.black_box.html).
- **The tests and the benches of a module share their names**, so one name says one thing in a path. A bench takes no marker but `@when`, and `bench` is a word of the language where `test` is.

- **There is one `assert`, and it looks into the comparison written in it**: `assert(a == b)` that does not hold prints ``assertion `left == right` failed`` and both values, each evaluated once, and lent rather than given away. It does so for `!=`, `<`, `<=`, `>` and `>=` too, of whatever has the operator, a float among them. A type with no `Show` is compared as well, and the panic names the type in the value's place, as a function of any `T` does that asks for no `Show`. Any other condition, an `&&` of comparisons among them, panics with `assertion failed`. Swift Testing's [`#expect`](https://developer.apple.com/documentation/testing/expectations) and [pytest](https://docs.pytest.org/en/stable/how-to/assert.html) do so. Refused: `assert_eq` and five functions like it for the other comparisons, as Rust and [`more-asserts`](https://docs.rs/more-asserts) have, where the shortest name says least and is reached for first; an error for a type with no `Show`, which leaves it a comparison no `assert` takes. Cost: the compiler knows what an `assert` holds, and two texts that differ by a space at the end look alike.

## Not decided yet

Nothing.
