<p align="center"><img src="../assets/logo.svg" alt="Hype logo" width="196" height="196"></p>

# Hype

What is stated here is decided, built or not: what is not built is in the [roadmap](roadmap.md). Source files end in `.hype`, and a [value in a file](HON.md) in `.hon`.

A section opens with an example and its rules follow. Under a rule stands what was refused in its place, and what the rule costs. The examples leave out their `use` lines and what a reader can fill in.

What a function of the library does is no rule of the language, and is in the notes of [`core`](../library/core/AGENTS.md) and [`std`](../library/std/AGENTS.md).

## Goals

- Safe, strictly typed, compiled.
- Fast compilation. Runtime speed grows with backend optimizations.
- If it compiles, it works: as many checks as possible at compile time.
- Comptime metaprogramming: inspecting types, generating methods, building new types from existing ones.
- No global state.
- A signature shows everything its caller supplies that a function can affect.
- **An effect never comes unnoticed.** A function declares its effects, and a call into another package names them, so a version of a library that gains one [stops the build](#side-effects) at each call of it.
- **What allocates shows it in its declaration**, by the [allocator](#allocators) it takes or by a parameter that holds one. Whoever calls it, `main` or a test in the end, says which allocator that is.
- Consistent syntax.
- One set of rules for everyone: what the library can do, any package can do in the same way.
- All-in-one and very simple.

## Implementation

```text
hype build                            # build/x86_64-linux/pong, and pong.debug beside it
hype build --target aarch64-macos     # the same for another system
hype check                            # errors alone
src/main.hype:4:12: error: ...        # how an error starts; the source line follows, with carets
```

**The two compilers**

- **Two compilers, one language.** [`bootstrap-c`](../compiler/c/AGENTS.md) and [`hype`](../compiler/hype/AGENTS.md) each ship as one executable with a backend of its own and no LLVM. The C compiler also builds the first `hype` from source, so a small C toolchain is enough and no [compiler binary](https://ziglang.org/news/goodbye-cpp/) has to be trusted.
- **The C compiler has only `build` and `check`, and takes the whole language, for good.** Both compilers accept the same programs, local packages and workspaces on every target, tell the same errors word for word, and give programs that behave alike. So any version is built from C source, and each rule is checked twice.
  - Refused: C restricted to what `hype` uses, which left whole files unchecked; C frozen at the first release, as [Go's from 1.4](https://go.dev/doc/install/source), by which later features have one checker and a build from nothing gets longer with each release; errors alike in their first place alone, by which nobody sees a bad one that no test has.
  - The one exception is which values are told as needing themselves, where several circles of them share a wrong type. Both compilers refuse such a program, and each value they name is in a circle that is there, but they may name others: 4 of 60,000 random programs made of such circles differ. It stays so, as to end it both would keep a graph of what every value and type asked for through every check, for programs that nobody writes.
- **They share no stage, up to linking**, as a mistake in it would pass both checks. Shared behavior is changed in both and in their [shared tests](../tests/AGENTS.md). The syntax and interpreter tools in C belong to the tests alone.
- **Only `hype` has the other commands, [fetching](#packages) of packages and of their files, the caches, backend optimization and debug information.** The C compiler builds afresh from local sources, straight from MIR to machine code. This keeps an independent check on caching and optimization.
- **The compiler treats no name in its own way where a rule for all would do.** The library is written as anyone's package is, and who reads a call knows its rules from the signature. What seems to need a special case is, in this order:
  1. written in plain Hype;
  2. made possible by a rule that every package may use: a trait, a marker, a value parameter, an effect;
  3. only then known to the compiler, where no Hype can say it, as an instruction of the processor or the trait behind `+`. It is declared with a marker, `@intrinsic` or `@lang`, has an ordinary signature, and is called, passed on and refused as any other: only its body is special.
  - [Carbon](https://github.com/carbon-language/carbon-lang/blob/trunk/docs/project/principles/library_apis_only.md) holds its library to much the same.
  - Refused: a special case because it is shorter or quicker to build, which every user meets as an exception and nobody else can use.
- **What it knows by name is this list**, each open to any package but where it says otherwise:
  - `Option` and `Result`, by `?`, `else`, `catch`, `fail`, `Some` and `Ok`, so an error is handled in one way everywhere. Rust's trait for `?` on other types is [still unstable](https://doc.rust-lang.org/std/ops/trait.Try.html).
  - The traits behind syntax: an operator's, `Index`, `Iterator`, `Destroy`, `View`, `Show` for `${x}` and `From` for an error that `?` turns into another, and `Range` for `a..b`. The numbers have the operators' from the language, as the operation is an instruction.
  - `Copy`, `Send` and `Sync`, which follow from what a type holds, as no body can say, with [`UnsafeCell`](#unsafe-code), and the [traits of the numbers](#numbers).
  - `Fmt`, a text with `${ }`, which refers to the values of its literal, and `assert` and `test_assert`, which [look into the comparison](#tests-and-benches) written in them, as no other function does.
  - `.drop()`, `.move()` and `.await()`, forms of the language that look like methods, and what [reads a type](#reflection), as `T.fields`.
  - [`Box`](#destructors), which alone is reached through with nothing written. It is the clearest breach of the rule, and is revised once a second such type is wanted: by a marker on a struct that names the field it is reached through, which runs no code.
  - The `Heap`, the bench's timer and a test's cases, which `main`, `test` and `bench` are given, and what runs a program: the functions that start it, give memory and start threads.
  - `core` and `std` themselves, the [names a file sees with no `use`](#modules), and the `@intrinsic` functions that have a body too, which are `core`'s alone, as nothing elsewhere holds the body to what the instruction does.

**What a build does**

- **`hype` optimizes every build, with no option and no second mode**, so what is tested is what ships, as in [Go](https://go.dev/doc/gdb).
  - Refused: `--release`, as Cargo and Zig have, by which programs run several times slower until someone asks.
  - Cost: a debugger steps back and forth between lines.
- **What `hype` checked, built and saw pass is kept, and taken again where nothing it was made of has changed**, for all projects of a person in one folder. It changes no error, no warning and no byte of what is built. `hype cache` prints the folder and what it holds, `--limit 10GB` sets the most it holds, 5 GB by default and 0 for nothing, and `--clear` empties it. [The driver](../compiler/hype/driver/AGENTS.md#what-the-compiler-made) says how it is held.
- **The machine code of a dependency's functions is made in each build, for now**, and not kept as its checked bodies are. Which function goes into another is decided by a look at the whole program, so a dependency's code hangs on who uses it. Making it again takes 0.05 to 0.3 s of a build of 0.15 to 0.5.
  - Refused: that choice within each package alone, by which programs are [up to 64% larger](research/2026-12-26-compiler-cache.md#what-the-code-of-dependencies-would-save); every such choice kept with the code, where one left out gives a wrong program and no error.
  - To be revised once a build after an edit waits for code by seconds. The same keys then find the tests that an edit does not reach.
- **The library is [`core` and `std`](#packages)**, whose text is in the compiler: `core`, which every program has and which asks the system for nothing, and `std`, which asks it and which a package names where it uses it. The rest is packages fetched from a repository like any other: `crypto`, cryptography, `tls`, `http` and more, which most programs do not name. It is not compatible with Rust's libraries.
- **A command takes the folder of a package or a [workspace](#workspaces)**, the current one by default. Exceptions are `hype add` and `hype update`, which change what the current folder [depends on](#packages), and `hype lsp`, the language server an editor runs. `hype help` lists them all.
- **`hype build` builds for the machine it runs on, or for `--target <arch>-<os>`**, as `aarch64-linux`, and `hype check` takes the same option. The executable goes to `build/<target>/<name>` in the folder of the package, or of the [workspace](#workspaces) that lists it, or to the path that `--output` names, as it is written. For Windows it ends in `.exe`, without which Windows runs no file.
- **`hype run` builds for the machine it runs on, waits for the program and ends with its status.**
- **An error prints as `path:line:col: error: message`, then the source line with carets under the place.** A related place follows as `path:line:col: note: message`. Lines and columns count from 1. Of a line wider than 140 characters the part around the place is shown, with `...` for the rest, as [rustc's](https://github.com/rust-lang/annotate-snippets-rs/blob/master/src/renderer/mod.rs), so many errors in one long line do not print it whole each time.

**What it builds for**

- **The native targets are Linux on aarch64 and x86-64, aarch64 macOS and x86-64 Windows**, all 64-bit and little-endian. For Linux it is a static executable that links nothing, unless the program [calls a function of a C library](#unsafe-code). For macOS and Windows it loads the system's library, as neither keeps a system call the same from one version to the next.
- **x86-64 code needs an [x86-64-v3](https://gitlab.com/x86-psABIs/x86-64-ABI) processor**, Intel's since Haswell and AMD's since Excavator, with AES and the product without carries. **aarch64 code needs ARMv8.1** with both too and arithmetic on floats of 16 bits, as the Neoverse N1. No option asks for less or more, so what is tested is what runs. A program asks the processor as it starts, and on an older one says what it needs and ends, as [Go's](https://github.com/golang/go/blob/master/src/runtime/asm_amd64.s) does.
  - Refused: code for every x86-64 processor, without instructions that nearly each of them has; two versions of a function, picked as the program runs, as Go and Rust have for AES.
  - Cost: it leaves out Intel Atoms without AVX, some as late as 2023, boards as the Raspberry Pi 4, and a virtual machine that hides AES. On aarch64 AES is licensed apart, and [LLVM does not count on it](research/2026-12-24-simd.md#aes-and-the-product-without-carries) in 26 of the 65 cores that qualify otherwise.

**What a debugger reads**

- **`hype build` writes two files: the executable, which names no function, and beside it what a debugger reads**, `pong.debug` for Linux, the bundle `pong.dSYM` for macOS, `pong.pdb` for Windows. It is always there, so it is not missing on the day of the crash. One ships the first and keeps the second. `hype run` and `hype test` write it as well.
  - By it a debugger steps by source line, names the functions on the stack, one put in the place of its call too, and shows each parameter and local. Names are in Rust's form in DWARF and in C++'s in a PDB, as debuggers know those languages and not this one: an enum as its variant, a text as a text, a slice as a list.
  - Refused: the names of the functions in the executable, 0.26 MB for the compiler.
- **Both name a source file as a panic does**, `src/main.hype` and `hype.std/src/vec.hype`, so two machines build the same bytes and none names its folders. A fetched file has its release, `mona.json@v1.4.0/src/parse.hype`, in an error too.

## Effects and resources

### Side effects

```
fn total(items: &[Item]) -> i32                     // computes only
fn load{Fs}(path: &Str) -> Result<Config, Error>    // may read files
async fn fetch{Net}(url: &Str) -> Bytes             // may use the network, and wait
fn report{dyn Out}(lines: &[Line])                  // compiled once, whatever Out is

fn total(items: &[Item]) -> i32 {
    load("a.toml")                                  // error: total does not declare Fs
}

async fn main{Fs, Net}() {                          // what the program needs
    let cfg = load("a.toml") catch _ { default_config() }
}
```

A function can affect only four things:

- its return value;
- data it received through `&mut`;
- what a value it was given reaches by itself: a `Mutex`, an `Atomic`, a `Once`, an allocator, a closure or a `dyn`;
- the outside world, through effects declared in the braces of its signature. To read the outside world takes an effect too.

What follows from that:

- **`&` means read-only.** Data is changed only through `&mut`, but for the allocator, `Mutex`, `Atomic` and `Once`. There is no `Cell` or `RefCell`.
- **A function with no `&mut`, no effects and no `Mutex`, `Atomic`, `Once`, closure or `dyn` in what it is given is deterministic**: the same arguments give the same result. A closure or a `dyn` may read the clock through what it captured.

**Declaring and calling**

```
fn copy_page{Fs, Net}(url: &Str) -> Result<(), Error> {
    let config = load("a.toml")?                    // the same package: names nothing
    let page = http.fetch{Net}(url)?                // another package: names what it uses
    Out.print("done")                               // error: copy_page does not declare Out
    save(&page)?
}
```

- **A function calls only functions whose effects are among its own.** `main` declares those the program needs.
- **The effects stand in braces after the name and its types, before the parameters**: `fn load{Fs}(path: &Str)`, in a `fn` type `fn{dyn Out}(i32)`, in an `impl` `impl{Fs} Log for FileLog`. A function with none has no braces.
  - Refused: a word after the result, `fn load(path: &Str) -> Config uses Fs`, far from the name, for which a list needs a rule on whose comma it is.
- **A call of another package's function names each effect that it uses**, `load<Config>{Fs, Net}(url)`, and one left out is an error. So a new version of a package that starts to use `Net` stops the build at each call. They stand in any order and without `dyn`, as they say what is used and not how it is passed. What stands before the `(` already is not said twice: `Out.print(x)` names `Out`, and `Net.connect{Tasks}(heap, name, port)` what is beside it.
  - Refused: a word at the import, by which nobody is told of a method that gains an effect; a mark with no name, as the `!` of [Roc](https://roc-lang.org/docs/main/langref/functions/), which a second effect does not change; signatures compared by a command, as [Flix](https://github.com/flix/book/blob/master/src/locking-effects.md) has, which nobody runs for a package in a local folder.
  - Cost: a function that has `{Fs}` and read a file may delete one tomorrow.
- **A call within a package names none**, as who changes the function sees its calls. The unit is the package and not the workspace, so code reads the same wherever it is built. Which package a method is of: of a known type the impl's, and of a `T`, a `dyn`, or where the trait gives the body, the trait's.
- **A call of a value names the effects of its type, in every package**, `job{Clock, Net}(&client)`, as a value does not say which package wrote its type.
- **The bare name of another package's function that uses an effect is no value**, as it would hide that. A closure passes it on: `urls.each(|url| fetch{Net}(url))`.
- **A `{` after an expression opens a block, but where names and a `}` with a `(` right after it follow.**
- **A name that says nothing is a warning**: of an effect that the call does not use, in a call within one package, or one that stands before the `(`. So a version that uses less breaks no build.

```text
effect Web = {Clock, Net, Random, Tasks}

fn page{Web}(client: &Client) -> Result<Page, Error>    // as if the four were written
let answer = client.get{Web, Fs}(url)?
```

- **A module names a set of two effects or more**, and the set stands wherever they would, beside others too, `{Web, Fs}`: in a signature, a `fn` type, an `impl`, a test and a call. `{dyn Web}` is each with `dyn`.
  - It is its effects written out: a call is held to each, and an error tells them and not the set.
  - An effect that two names of a list hold is in it twice, which is an error, as where it is written twice itself.
  - It holds effects and no other set, and is `local` or `pub`, never an `export`. It stands for no value and in no `with`, `from` or manifest.
  - Refused: a set that a library exports, which grows with no word to who names it.

**`{Net}` and `{dyn Net}`**

- **Under `{Net}` a function is compiled for each implementation that reaches it**, as a generic one is for each type, and calls its operations directly. **Under `{dyn Net}` it is compiled once** and reaches the implementation through a table, as a `dyn` reference does. A function of either kind calls one of the other.
  - Refused: `{impl Net}` for the first, a word at each effect for the form nearly every function has, where `T: Trait` is the plain form of a bound; a table for every effect, as Zig's [`Io`](https://ziglang.org/download/0.16.0/release-notes.html#IO-as-an-Interface), an indirect call an operation.
- **The effect of a `fn` type is always `dyn`**, `fn{dyn Out}()`, as its code is reached through a table, and one without the word is an error. A trait's method with `{E}`, with no `dyn`, is not called through `dyn Trait`. An external function is passed no implementation, and its effect takes no `dyn`.

**Closures and traits**

- **An impl's method declares the effects of the trait's, passed the same way.** So of `trait Shape { fn area(self: &Self) -> f32 }` no implementation can use the network.
- **A closure's effects are inferred from its body, and are among those of the function it is written in.** It uses the implementation in force where it is written, not where it is called, and holds it as a capture by reference, so it does not outlive that function.
  - It holds one also where it passes it to nothing: where it calls an external function that uses the effect, or an operation on a reference.
  - In a function that C calls, which is handed none, such a closure is an error but under a `with`.
  - Refused: the innermost `with` where the closure is called, as Koka's handlers, by which a function changes what a closure does and declares nothing.
- **For what a closure asks its writer answers, who wrote the call**: for what it captured, and for what it is given of the writer's, as by `Mutex.lock` or `Tasks.each`. For what whoever calls it chooses, the type it is passed as declares the effect: `&fn{dyn Fs}(&File) -> i64`. A `fn` with no effects asks nothing of its caller's.

**Writing an effect**

```
effect Clock { fn now(self: &Self) -> Instant }

struct FakeClock { t: Instant }

impl Clock for FakeClock {
    fn now(self: &Self) -> Instant { self.t }
}

fn elapsed{Clock}(start: Instant) -> Duration { Clock.now() - start }

with Clock = FakeClock(t: start) {
    let d = elapsed(start)                          // asks the fake
}

impl Log {                                          // what is built of the operations
    export fn line{Log}(text: &Str) {
        Log.write(text)
        Log.write("\n")
    }
}
```

- **An effect is declared with `effect`, in the shape of a trait, and implemented like one.** Any package may declare its own. It has no generic parameters, as its name alone stands for the implementation in force: in `{Fs}`, in `Fs.open` and in `from Fs`.
  - Refused: parameters, as [Koka](https://koka-lang.github.io/koka/doc/book.html)'s `effect state<a>`, which would put arguments in each of the three and need a rule for `Choose<u8>` and `Choose<i64>` both in force; any trait in the braces, whose methods a function that names none calls too.
- **An operation takes `self: &Self`, any other being an error**, and names `Self` nowhere else. It has no body, no generic parameters and no effects of its own, so every implementation is called the same way, by its type or through a table.
- **A function that names the effect calls its operations**, by the effect's name or on a reference to an implementation. Code outside the effect's module calls those marked `local`, `pub` or `export` alone, each where its mark lets it, and an implementation anywhere gives them all, with no mark: `Fs.open`, which gives a bare number, is called by `File` and by nothing outside of `std`.
- **An operation's result does not refer into the implementation**: it depends on the one other parameter that holds a reference, and `from` names them where several do. A closure passed to an operation may use the same effect, as [its operations change nothing alone](#threads-and-async).
- **What is built of an effect's operations is a function of the effect, in an `impl` block of it**, called by its name: `Out.print(x)`, `Fs.remove_all(heap, path)`. So a call that reaches the world says what it reaches, and one `use` of the effect brings all of it.
  - The effect's module alone declares them. One takes no `self`, may be generic, has effects of its own, has no operation's name, and no implementation gives another in its place.
  - What belongs to no one effect is called by its own name, as `load(path)`, and its signature says the rest.
  - Refused: a mark at each call of what uses an effect, `do load()`, which most lines of a program that does anything would have, where [Effekt](https://effekt-lang.org/tour/effects) has its `do` at an operation alone.
- **`main` may list an effect only where one implementation is marked `@default`**, on a struct with no fields and no generic parameters. The program starts with that one, so `main` names the effect alone, `{Out}`, and never `dyn Out`. The library marks the ones that reach the system.

**Replacing an implementation**

```
with Fs = mem_fs(files) {
    let cfg = load("a.toml")?                       // reads the fake
}

impl{Fs} Log for FileLog {                          // asks Fs through what it keeps
    fn write(self: &Self, line: &Str) {
        with Fs = self.fs { self.file.write(line) }
    }
}

with Log = FileLog.new(&file) { run() }             // who writes this has {Fs}
```

- **A `with` block replaces an effect's implementation**, for all that is called in it. It takes a value whose type implements the effect and keeps it for the block, or a `&` to one, `with Log = &kept`, which the program looks at after. A call under it names its effects as anywhere else.
- **The block is the one way to do it.** It covers what no mark at one call can: operations called by the effect's name, `Clock.now()`; closures, which hold the implementation in force where they are written; and one fake that keeps its state over many calls.
  - Refused: `fetch{Net = fake}(url)`, which does none of the three, in its place or beside it.
- **A `with` answers only for what is made under it.** A function's effects name each that its code asks, whichever implementation answers. So a function that is given a `file: &File` and calls `file.read_text(heap)` under `with Fs = Fake()` is an error until it has `{Fs}`, as the file asks the `Fs` that opened it.
  - It holds for each way to ask: a reference to the implementation, a method of a type that keeps one, and a trait's method of a `T` or a `dyn`. A value of a type parameter's type counts always, as what is called with it [may read its fields](#reflection).
  - Refused: the handle as the permission, by which a struct hides a file from a signature and a value deletes one as it ends; an error by the types of the signature alone, by which `x.file().read()` is missed.
- **The name of an effect is a value where the effect is used**: `Fs` is a reference to the implementation in force, a `&dyn Fs`, `Send` and `Sync`, which a field keeps as any reference. The name alone gives one, never a `&` to an implementation.
  - So a handle asks the implementation that made it: a `File` closes through the `Fs` that opened it, whichever is in force by then. So do Java's [`Path`](https://docs.oracle.com/en/java/javase/21/docs/api/java.base/java/nio/file/Path.html) and a file of Go's [`fs.FS`](https://pkg.go.dev/io/fs).
  - A call through one needs the effect as any other does, so a handle hides nothing from a signature, and a destructor cannot use one.
  - Refused: the implementation in force at each call, by which a file is closed by one that never opened it, as in [Zig](https://ziglang.org/download/0.16.0/release-notes.html#IO-as-an-Interface), where `file.close(io)` takes any.
  - Cost: two words in each handle, and a call through a table for each of its operations.
- **An implementation asks the effects that its `impl` names, and through what it keeps alone**: a `file: &File`, or the `fs: &dyn Fs` that is `Fs` where it was made. A function that takes one is called under a `with`.
  - What is in force where an operation is called is not passed to it, so none calls itself for ever. Nor does it ask what an operation is given, as that is its caller's.
  - Whoever writes `with Log = FileLog.new(&file)` answers for it and has `{Fs}`, so a signature hides nothing.
  - An operation's own signature stays as it is, and an implementation marked `@default` names none.
  - Refused: no effect in an implementation, by which a program sends its log to no file but by `unsafe` code; what is in force at the `with` passed on to each operation, as [Koka's handlers](https://koka-lang.github.io/koka/doc/book.html#sec-handling-effects) have it, a second value beside the one that the program wrote.
- **An implementation that names no effect touches the world in its `unsafe` code.** Every function that asks the system something is an `unsafe fn`, the library's own that read a clock or the words threads share among them, so none is called with no word of it. What calls one answers for the effect by which a signature tells of it.

**The library's effects** reach the system: files, network, clock, random numbers, output, child processes, and the program's arguments and environment. What each does is in [its notes](../library/std/AGENTS.md).

### Allocators

```
fn main{Fs}(heap: Heap) -> Result<(), IoError> { // the heap comes in as an argument
    mut names = Vec<String>.new(heap)            // a container is given its allocator, and keeps it
    names.push(make_name(heap)?)?                // so adding needs none, and tells where there is no more memory

    let arena = Arena.new(heap)
    mut tmp = Vec<i32, &Arena>.new(&arena)       // tied to arena
    mut ids = Vec<u32, &Arena>.new(&arena)       // a second container on the same arena
}                                                // tmp and ids are freed before arena

// a library's function
export fn joined<A: Alloc>(alloc: A, parts: &[&Str]) -> Result<String<A>, OutOfMemory> { ... }
```

- **There is no global allocator. A function allocates only by an allocator that it is given, or by one that a value it is given holds**, as `names.push(x)` by that of `names`. A container remembers its own, as it is freed at the end of its block, where there is nowhere else to get one from. A program makes no `Heap`: `main` and a test are given it, and a `comptime` value [asks for it](#comptime). The runtime of `std` alone asks for memory with none, in `unsafe` code, for what the system wants of it.
  - Refused: `Vec.new()` on a heap that nothing names, as Rust's, by which no declaration tells; an effect `{Heap}`, which `with` could not replace, as a `Vec` would be freed by another heap than made it, and which leaves out `push` or stands on a third of all functions.
- **A library's function takes any allocator, and a program may name its own.** The first has `<A: Alloc>`, and a type that holds memory has `A: Alloc = Heap` last, so who uses the heap writes no more for it, and `main` or a test gives another, one that counts or an arena. As [Zig advises](https://ziglang.org/documentation/master/#Choosing-an-Allocator) of a library and a program. An operation of an effect has no type parameters, so it takes a `Heap`, or fills a buffer of its caller's, and what calls it with a heap takes a `Heap` too.
  - Refused: `&dyn Alloc`, as C++'s [`std::pmr`](https://en.cppreference.com/w/cpp/memory/polymorphic_allocator), 16 bytes in each container and an indirect call at each allocation; one choice for a program, as Rust's [`#[global_allocator]`](https://doc.rust-lang.org/std/alloc/index.html), by which a test chooses for no call of its own.
- **The allocator is part of the container's type**: `Vec<T>` is on the heap, `Vec<T, &Arena>` on an arena. So the compiler stops a container from outliving its arena.
- `Heap` takes zero bytes, so a heap container stores nothing for it. An arena container stores a reference.
- **An allocator is `Copy`, `Send` and `Sync`, by `trait Alloc: Copy + Send + Sync`, and a copy is the same allocator**, so `A: Alloc` is all that a type asks which has several containers, or which threads share. One with a state of its own implements `Alloc` for the reference to it, `impl Alloc for &Arena`, and is given as `&arena`. As in C++, whose [`Allocator`](https://en.cppreference.com/w/cpp/named_req/Allocator) is copied and equals its copies, and in Zig, which passes one by value. Allocators are written in unsafe code.
  - Refused: one for a single thread beside it, as Rust's [`Allocator`](https://doc.rust-lang.org/std/alloc/trait.Allocator.html) may be, by which each function that threads share memory through asks for `Alloc + Send + Sync`, and an arena is refused there.
  - Cost: no container owns its arena, and an arena gives [each block by an atomic operation](../library/core/AGENTS.md).

**Where there is no more memory**

- **An allocation that fails is an error like any other, `OutOfMemory`, of every allocator, the heap too.** Whatever asks for memory gives a `Result`, `names.push(x)?`, so a program goes on after any that fails: a server refuses one request and serves the next. As in [Zig](https://ziglang.org/documentation/master/#Heap-Allocation-Failure).
  - Refused: a panic, by which a library ends the program that uses it; a call that reports beside one that panics, as Rust's [`try_reserve`](https://rust-lang.github.io/rfcs/2116-alloc-me-maybe.html), two ways to do one thing, of which libraries take the shorter; an error that belongs to the allocator, by which code on the heap still panics.
  - Cost: each function that allocates, or calls one that does, returns a `Result`: a third of those of the compiler and the library.
- **What asks for nothing says so by its type.** `Vec.new(heap)` gives a `Vec`, as it takes its first memory with its first value, and `Arena.new(heap)` an `Arena`. `Box.new(heap, 1)` gives a `Result`.
- **What failed changed nothing, and a value that was to be added ends**, as in the [`Vec` of Rust in Linux](https://rust.docs.kernel.org/src/kernel/alloc/kvec.rs.html). Who wants to keep the value calls `reserve` first, after which the adding does not fail. A must-close value is given back.
- **An error type of a function that allocates has a variant `OutOfMemory`, and a `From` for it**, so `?` converts it. One that holds another's lifts it out of that by its `From`, so it is in one place, and a `match` for it misses none. A function that gives an `Option` and allocates gives a `Result` of one: `None` says that there is no such value.
- **A text reports once, at its end.** A `Show` writes to a `Writer` and returns nothing. The `String` that is written to takes no more once there is no memory, and `append` tells it.
- **A destructor and a function that closes ask for no memory**, as they have nobody to tell. What an end needs is asked for as the thing is made. The one exception is a `TempFolder`, which has to list what it takes away: it leaves what there is no memory to list.
- **Two ends are a panic still**: that of a program out of stack, and of one with no memory to start.

### Destructors

```
fn read{Fs}(heap: Heap, path: &Str) -> Result<Config, Error> {
    let f = File.open(path)?
    defer f.move().close()              // on every way out, `?` and `fail` among them
    return parse(&f.read_text(heap)?)?
}                                       // the text's memory is freed by itself

fn bad{Fs}() -> Result<(), Error> {
    let f = File.open("a.txt")?
}                                       // error: f is neither closed nor passed on

@must_close
struct File { handle: FileHandle, fs: &dyn Fs }

impl File {
    fn open{Fs}(path: &Str) -> Result<File, IoError> from Fs {
        return File(handle: Fs.open(path)?, fs: Fs)
    }

    fn close{Fs}(self: Self) {
        let File(handle:, fs:) = self.move()    // takes the value apart: nothing is left to close
        fs.close(handle.move())                 // the one that opened it
    }
}
```

Memory is freed by itself at the end of a block. Everything else is closed by a call, so the code has no hidden effects.

**Values that end by themselves**

- **A destructor is the method of a trait the compiler knows**, `impl Destroy for T { fn destroy(self: &mut Self) { ... } }`. It runs where the value's block ends or at `.drop()`, and the fields are destroyed after it, in the order declared. Nobody calls it by its name, which would run it twice.
  - Refused: a reserved name, as Swift's `deinit`, where a misspelling declares a method that never runs.
- **It is one of every value of its type.** The header of its `impl` names the type's parameters, each once, and asks no more of them than the type does, as no call where a value ends would tell that one does not fit, and as in Rust ([E0366](https://doc.rust-lang.org/error_codes/E0366.html), [E0367](https://doc.rust-lang.org/error_codes/E0367.html)).
  - Refused: one for some arguments alone, by which a value of the others ends with no word.
- **It declares no effects, as the trait has none.** It may call a closure its value holds, directly, through a trait's method or a `dyn`: the effects are those of the function that wrote the closure, which neither the closure nor the value leaves.
  - Refused: `{}`, a promise of no outside effects on `destroy`, on `Alloc.free` and on every type of a callback, which takes effects inferred through each call.
  - Cost: output may happen where a value ends and no line shows it, by a function with no effects. So no optimization takes the end of such a value for one that does nothing.
- **A type with a destructor is not copied, and no field is moved out of it.** What it holds by a `&mut` is changed as it ends, for all the compiler knows, so a reference to a part of that lives no longer than the value. One to what it holds by a `&` may.

**Values that must be closed**

- **A type whose cleanup needs an effect, a file or a socket, has no destructor and is marked `@must_close`.** A type that holds one is must-close by its field, with no mark. An unclosed value is a compile error. It is not copied, and takes no `.drop()`.
- **It ends by being taken apart with a pattern**, `let File(handle:, ..) = self.move()`. That takes code where every field is visible, with `..` too, so the type's own module, unless its fields are marked: the type's author writes the function that closes it. As [Austral](https://austral.github.io/spec/spec.html) consumes a linear value.
- **A type parameter takes a must-close type only where it is marked**: `fn unwrap<@must_close T>(self: Option<T>) -> T`. Code under the mark never drops a `T`, but hands it on. Without the mark such a type is refused, as `Vec<File>`. It holds for a parameter of a function, a type or an impl, and for a trait that such a type implements, `@must_close trait Show`. An associated type is never must-close. As Swift's [`~Copyable`](https://github.com/swiftlang/swift-evolution/blob/main/proposals/0427-noncopyable-generics.md).
  - Refused: the rule checked at each instance, where the error names the library's code.
- **`defer` postpones a call until the block exits**, by `?` and `fail` too. The whole call runs there, its arguments too, the last `defer` first and before the block's variables end. It cannot leave its block: a `break`, `continue` or `return` in it is an error, and so is a `?` or a `fail` in what it is given.

```
mut n = 1_i32
defer Out.print(n)                      // 2: `n` is read as the block ends
n = 2
```

- **A value handed on where a function succeeds is closed by hand where it fails**, `check(&file) catch e { file.move().close(); fail e }`, on lines of its own, as a `defer` would close it on both ways.
  - Refused: [Zig's `errdefer`](https://ziglang.org/documentation/0.17.1/#errdefer), a second rule of what a block's end runs, which has to say too whether a `Result` that a block ends with has failed. It would save lines alone, as a file left open is an error without it.

**Who owns a value**

- **A value has one owner, and the library has no counted reference**, as Rust's [`Rc`](https://doc.rust-lang.org/std/rc/struct.Rc.html) and [`Arc`](https://doc.rust-lang.org/std/sync/struct.Arc.html) are. So a signature shows who owns a value, and no library hands out a share of one. In its place:

  | What is needed | What does it |
  |---|---|
  | others use the value | they borrow it from an owner that outlives them, as a thread's starter always does |
  | threads change it | a `Mutex` or an `Atomic` |
  | values end together | an `Arena` |
  | values refer to each other | an index, or the id of a `SlotMap`, which finds nothing once its value is gone |
  | a value is replaced while others still use it | `Leases` of `std`, which counts its uses: whoever ends the last one of a retired value is given it |

  - An `Arc` of a value that does not change is looked at again once a program needs values that share parts and end apart, as the versions of a document, or a second type that counts its uses, as `Leases` does, is written.
  - Refused: that `Arc` now, a second way to own a thing, which libraries would then ask for and give, before a program needs it.
  - Cost: who owns a value is decided first. An index, where it is no such id, may name what took the place of what is gone. Versions of a value that share parts of it end together, are copied, or are counted by `unsafe` code of the program's own.

```
let b = Box.new(heap, Circle(r: 2.0))?
b.area()                                     // used as a reference to what it holds
let c = b.move().into_value()                // gives the value, and frees the memory
let s: Box<dyn Shape> = Box.new(heap, c.move())?
let table = primes.move().into_box()?.leak() // a &[u32], for as long as the program runs
```

- **`Box<T, A>` owns one value in memory of the allocator `A`, and is used as a reference to it**, with nothing written: `b.name`, `b.area()`, `b[i]`, and `*b` for the whole. No other type is reached through so. What it holds is not moved out through it: `b.move().into_value()` gives the value and frees the memory, where the value has a size of its own. A `Box` of a type that implements a trait, of a closure or function, or of an array is taken where a `Box` of the `dyn`, of the `fn` or of the slice is expected, with the same allocator.
  - Refused: `(*b).move()`, as [Rust's `*b`](https://doc.rust-lang.org/reference/expressions.html), after which the compiler ends a `Box` that holds nothing; a trait that any type may be reached through, as Rust's [`Deref`](https://doc.rust-lang.org/std/ops/trait.Deref.html), whose calls no line shows.
- **A type with no size of its own, a `Str`, a slice `[T]`, a `dyn` or the closure behind a `fn`, is held behind a reference or a pointer**, which carries its length or its table. A type parameter takes one only where it is marked, `struct Box<@unsized T, A: Alloc = Heap>`, and a trait is implemented for one only where it is marked too, `@unsized trait Show`, whose default bodies then hold no `Self` by value.

**Memory by hand**

- **`Box.leak()` gives the value for as long as the program runs**, or as what the value and its allocator refer to, so none leaks out of an arena. It is the one that leaks: a `Vec` or a `String` gives its memory to a `Box` with `into_box()`.
- **`forget(value)` of `core.mem` takes a value whose destructor then does not run**, any value but a must-close one. It is no `unsafe fn`, as only memory is lost, and no code goes wrong by memory that is kept.
  - So a destructor is no promise: `unsafe` code may not count on that of a value it handed out. What has to happen is `@must_close`, or stands in the function that calls a closure, as `Threads.run`, which waits for its threads.
  - Rust [came to the same](https://rust-lang.github.io/rfcs/1066-safe-mem-forget.html) after a thread's guard that could be leaked, and has no type that must be closed.
  - Refused: an `unsafe fn`, by which a `Box` could leak nothing but what is `Copy`, and a pointer counted by its holders could stand in no cycle.

### Threads and async

```
let (left:, right:) = Threads.join(|| sum(&a), || sum(&b))    // both borrow, and have ended here
Threads.each(&mut chunks, |c| step(heap, c))?                 // each asks for memory of its own

async fn both{Net, Tasks}() -> Result<Pages, NetError> {
    let (left:, right:) = Tasks.join(
        async || fetch("a").await(),                          // the word stands where it waits
        async || fetch("b").await(),
    ).await()
    return Pages(a: left?, b: right?)
}

counts.lock(|c| c.push(x))?                                   // a Mutex holds its lock for the closure
next.add(1)                                                   // an Atomic takes none
```

**Threads**

- **A thread lives no longer than the call that starts it.** Threads run the closures handed to one function of `std.threads`, which returns when every one has ended: `Threads.join(|| left(&a), || right(&b))` gives what the two gave, as `left` and `right`, and `Threads.each(&mut chunks, |c| step(c))` calls its closure with each item. The closures borrow what they capture, as any closure passed to a function.
  - Refused: a detached thread beside it, a second kind that owns all it captures.

**What crosses to another thread**

```
unsafe impl Send for Database {}                           // it holds raw pointers, so it says so itself

struct Work<T> { job: &fn(&mut T) + Sync }                 // a closure that several threads share
fn start(shape: Box<dyn Shape + Send>)                     // a value that moves to another
```

- **A value moves to another thread where its type is `Send`, and two threads share a `&` to it where it is `Sync`.** The compiler derives both from a type's fields: a raw pointer is neither, [an `UnsafeCell`](#unsafe-code) is not `Sync`, and as `&` is read-only every other type is both. A derived struct has the fields its arguments give it, so with a parameter for one neither is known. A type built on raw pointers states them itself, as both are an `unsafe trait`.
  - Refused: one trait for both, as a handle of a C library may move and not be shared, such as a [connection of SQLite](https://www.sqlite.org/threadsafe.html).
- **A type that hides what it holds, a `fn(...)` type or a `dyn Trait`, is neither unless it says so at its end**: `f: &fn(&mut T) + Sync`, `Box<dyn Shape + Send>`, `Box<async fn{dyn Net}(&Request) -> Response + Send + Sync>`. Only these two traits follow a `+` there, and a value is given where such a type is expected only if it is so itself. `Threads` and `Tasks` declare their closures this way.
  - Refused: every such type both, which refuses a closure that uses such a handle.
- **Every effect is made for sharing**: its operations take `self: &Self`, so an implementation is reached from several threads through a `&`, and has to be `Sync`. Its `impl` is held to that, and no signature says it. It need not be `Send`, as only a `&` to it goes to another thread. What a closure holds for an effect is `Send` and `Sync`, so a thread's closure uses any effect, and one passed to an operation may use that effect: threads start threads.
  - Refused: effects whose operations take `&mut Self` beside them, for the first thread alone, a second kind with rules of its own for closures and handles, which one effect of the library had.
  - Cost: a clock made for a test counts in an `Atomic`, the list of the program's arguments, made at the first call, needs a lock, and what belongs to the first thread is asked for as the program runs.
- **What several threads change is in a `Mutex`, an `Atomic` or a `Once`**, which are [types of the library](../library/core/AGENTS.md). None declares an effect, so an effect's implementation may hold one.

**Functions that wait**

- **A function that may wait is an `async fn`, and is called with `.await()` after the call**, inside another `async fn` or an `async` closure only: `let page = fetch(url).await()`. The call gives no value to hold: it is awaited where it is written. To the checks of moves and borrows it is a call as any other.
  - Refused: one kind of function over effects that wait, as Go and Zig's `Io`, which needs stacks switched as the program runs; a future as a value, as Rust, which needs `Pin` in a language with no lifetime to write; no mark at the call, as Kotlin, by which no line shows where a task may be stopped.
- **`.await()` is of the one call right before it, and stands where the wait happens**: `Net.read(s, &mut buf).await()?` waits, and the `?` takes the result. It is a form of the language and no method: `await` is a keyword, and in parentheses it takes nothing. An `async` call without it is an error, and so is it after anything else.
  - Refused: `await` before the call, as in [Swift](https://github.com/swiftlang/swift-evolution/blob/main/proposals/0296-async-await.md), one word over every call to its right, where a wait inside a chain needs parentheses; `.await` with no parentheses, as in [Rust](https://boats.gitlab.io/blog/post/await-decision/), which reads as a field.
- **Nothing waits in a plain closure or in a `defer`**, so no lock is held across a wait, and what a block's end runs does not wait.
  - Refused: a `defer` that waits, as Swift has [since 6.4](https://github.com/swiftlang/swift-evolution/blob/main/proposals/0493-defer-async.md): in a stopped task it returns at once with its work not done. It can be allowed later, and breaks nothing.
- **What waits on others is `async`, with no plain twin.** `Fs`, `Out`, `Env`, the clock's `now`, the standard input and a child process are plain, and are called from `async` code as from any. A long read leaves the loop by `Tasks.blocking(|| load(path)).await()`, which runs a plain closure on another thread.
  - Refused: a child process that is `async`, by which a program that runs one command has an `async fn main`.
- **`main` may be an `async fn`, and so may a test**: the program's entry runs it on the library's loop. A function that is not `async` starts no `async` one, so a program that waits anywhere has an `async fn main`.

**Tasks**

```
// 10,000 at once and no more: the first closure waits for the next, and `None` ends it.
Tasks.each(heap, 10_000,
    async || next(&listener).await(),
    async |stream| serve(stream.move()).await(),
).await()?

// The task leaves by `?` once its time is up, closing what it must.
let page = Tasks.timeout(Duration.from_s(5), async || fetch(url).await()).await()?
```

- **Several run at once through an operation that takes `async` closures and returns when all have ended**: `Tasks.join` gives both results, whether one failed or not. `Tasks.race` gives both too, once the first to end has had the other stopped: nothing is discarded, so either may be must-close.
  - Refused: the first result alone, as Tokio's `select!`.
- **A task is stopped by its own waits.** `Tasks.timeout` and `Tasks.race` mark a task stopped, and from then on each operation that waits in it returns an error at once, as `Err(NetError.Stopped)`. The task leaves by `?` as on any failure, and what stopped it returns when it has ended. A closure given to `timeout` gives a `Result`, and `timeout` gives the same: an `Ok` however late, and `TimedOut` for an error that comes once the time is up.
  - Refused: the task's state dropped at its wait, as [Tokio](https://tokio.rs/tokio/tutorial/select), under which no must-close value is held across one.
  - Cost: a task that never waits is not stopped, and delays what stopped it.
- **A task may run on any thread**, and goes on after a wait on whichever is free, so a closure handed to `Tasks` is a thread's closure: what it captures is `Send`. The task of `main` stays on the thread the program starts on.
  - Where every task waits for another, the program panics, as Go's does.
- **What goes into a task is `Send`, and what is made in it is not asked.** A closure's captures are, and so is what one task gives another. All else a task holds goes with it to the next thread, so a raw pointer or an unmarked `dyn` is held across an `await` with no word.
  - Refused: each value held across an `await`, as Rust, by which safe code is an error, and [an edit of a body fails a caller](https://rust-lang.github.io/rfcs/3654-return-type-notation.html).
- **This is sound as a task is a thread to the rules, and the system's threads are what runs it**: it does one step after another, and hands them on under a lock.
  - `Send` says that owning a value does not depend on which thread does ([RustBelt](https://plv.mpi-sws.org/rustbelt/popl18/paper.pdf), 1.2 and 4.1), so nothing may tell a task from a thread: safe code asks nothing of the thread it is on, and there are no thread-locals and no globals, now or later.
  - What the library does that stays on one thread, as a lock given back, is in a plain function, which no wait parts.
- **What another library binds to the first thread, as windows, is reached through an effect whose operation panics in all but the task of `main` on that thread**, on every system alike, and gives a value that is not `Send`: a task that is on that thread by chance may go on on another.

**What a task takes in memory**

```
async fn crawl{Net}(heap: Heap, url: &Str, depth: u32) -> Result<(), Error> {
    if depth == 0 { return }
    let page = fetch(url).await()?
    for link in page.links() {
        let next = Box.new(heap, async || crawl(heap, link, depth - 1).await())?
        next().await()?
    }
}
```

- **A task has no stack of its own.** The compiler keeps what an `async fn` holds across an `await` in a value of a size it knows, inside its caller's, so a task costs what its locals take. So an `async fn` that reaches itself is an error, but through a boxed closure as above, which holds the state in memory of the allocator's.
- **An `async` closure is one value: its captures and the state of its run**, of the type `async fn(A) -> R`. It runs one call at a time, so it is called by value, through `&mut` or in a `Box`, never through `&`. A call in a `Box` changes nothing a program sees, so the `Box` needs no `mut`.
  - An `&async fn` runs several times at once, each run in room of its own, which `Tasks.each` gives it: what takes one hands it on to that. A function that a `comptime` value runs holds none, as its size is known once every function is checked.
- **A trait's method and an effect's operation may be `async fn`**, and the impl says `async` too.
- **An awaited operation of an effect under `dyn` allocates nothing**: it takes the room of the largest implementation the program puts in force. A run that would so hold itself is an error of each package that reaches it with what it depends on, whatever else is checked beside it, as packages that are checked together are no one program.
  - Refused: all of them taken for one, by which what a member of a workspace is told depends on the others.
- **A trait with an `async` method is no `dyn`**, as one with a generic method is not: a generic stands in, or a boxed closure, `Box<async fn{dyn Net}(&Request) -> Response>`.

### Unsafe code

```
unsafe extern fn write{Out}(fd: i32, buf: *u8, len: usize) -> isize    // a function of the C library

unsafe {
    let p: *mut u8 = raw_alloc(64)
    *p = 1                              // a raw pointer is read and written here alone
    write(1, p, 64)
}
```

All language guarantees hold for code without `unsafe`. Inside an `unsafe` block the author is responsible for them.

**Which package may do what**

```
Package(
    name: "mona.game",
    allow_unsafe: ["mona.sqlite"],                               // may have `unsafe` code
    allow_effects: (Fs: ["mona.toml"], Net: ["mona.http", "mona.dns"]),
)
```

- **A package that has `unsafe` code says so in its manifest**, `has_unsafe: true`, and is an error without. One that says so and has none is an error too, whichever target its code is for, so nobody grants it for nothing.
  - A [file that the package brings](#packages) counts as such code, for whichever target it is, as nothing checks what a library does.
  - Refused: read off the code, as effects are, by which `unsafe` enters a member of a workspace with no word of it.
- **The package being built lists every other package of its build that may have `unsafe` code**, by name, `allow_unsafe: ["mona.sqlite"]`, those it reaches through others too. One with `has_unsafe: true` that is not listed is an error. As an effect touches the world in `unsafe` code alone, the list is of all that does.
  - It is read as `pins` are: only in the manifest of the package being built, never in a dependency's, and for a member in its workspace's file alone. The members of that workspace are not listed, as their own word is written in the same repository. A name that the build does not reach is no error, as a build of one member does not reach all that its workspace lists.
  - A name says nothing of who wrote a package, so one that is fetched is granted only where a dependency of a member, the workspace or a pin names its repository too.
  - Refused: the name alone, by which a dependency that takes the name from another repository takes the grant with it; a grant in each dependency's entry, by which a dependency trusts for its user; the package's own word alone, which an update may change unseen.
- **It says too which other package may use which effect**, `allow_effects: (Fs: ["mona.toml"], Net: ["mona.http", "mona.dns"])`. A signature and a call tell the caller, and this tells the program: where a package further down starts to send what it parses, the calls that stop are of the package between, whose author may add the name.
  - A name covers each effect that has it, whichever package declares one. Every effect of another package is listed, so nothing has to say which are harmless, and for one with `unsafe` code too, so a new version that openly starts to use `Net` stops the build. A grant is of the whole effect, as a folder or an address in the list would have to be held by the implementation as the program runs. The rest is as `allow_unsafe` has it.
  - Refused: a line for each package, as [Cackle](https://github.com/cackle-rs/cackle/blob/main/CONFIG.md), where who uses the network is found by reading every line; a grant in each dependency's entry, as [Blood](https://github.com/anomalyco/blood/blob/dev/docs/guide/packages.md), where a package further down has none.
- **What counts is each use in a package's code of an effect it does not declare itself**: an operation, a call of what uses the effect, such a function named as a value, and a call through a reference, under a `with` as well, as a handle asks the implementation that made it.
  - What stands under `@when(test)` counts, and so does code for another system or an option that is off, so the answer is the same on each machine and for each command. A dependency's `test` and `bench` do not, as nobody else runs them.
  - A generic function whose body is each instance's own uses what it declares.
  - Refused: the effects its functions declare, by which a closure written for another package's type [uses one that no signature of its package has](research/2026-12-24-what-a-dependency-may-use.md#what-bounds-a-package-with-no-unsafe-code); what the program reaches, as Cackle, by which an edit of the program asks for a new grant and a library checked alone has no answer.
- **All the grants that are missing are one error, which gives the lines to paste.** `hype add` and `hype update` tell the same of what they wrote, and no command puts the lines in: a grant is a person's word.
- **A listed package that is in the build and does not use the effect is a warning**, given where the program has no error: the grant waits for a version that does.
- **The list promises nothing of a package with `unsafe` code**, which goes around it, nor of what a package computes: a wrong result, or an address it hands to a package that may use `Net`. `Fs` and `Processes` are each as good as everything, as who writes files can write a start-up script.

**What `unsafe` marks**

- **An `unsafe fn` is safe only under a condition its caller answers for.** It is declared only in a package with `has_unsafe`, and called only in an `unsafe` block. Its body is ordinary code, with `unsafe` blocks of its own. A trait's method may be one, and its impl then says so too: an allocator's `free` is.
- **An `unsafe trait` asks of its implementer what no check finds**, and each impl of it is an `unsafe impl`, both only in such a package, as in [Rust](https://doc.rust-lang.org/reference/items/traits.html#unsafe-traits). `Alloc`, `Send` and `Sync` are such: safe code relies on what an allocator gives to be as large and as aligned as asked, apart from every block in use, and to stay there until `free`, wherever the allocator moves, as Rust's [`Allocator`](https://doc.rust-lang.org/std/alloc/trait.Allocator.html). An `unsafe impl` of any other trait is an error.
  - Refused: an `unsafe fn free` alone, by which a safe impl gives one block twice and safe code breaks.
- **An external function is declared with the effects its author assigns to it**, on trust, so only in such a package.

**Raw pointers**

```
unsafe {
    let p: *mut i32 = &mut n                     // a `&mut` is taken as one
    p.write(5)                                   // ends nothing that the place held
    let next = p.add(1).cast<u8>()
    let found: Option<*u8> = ptr.from_address(address)     // None of 0: no pointer is null
}
```

- **A raw pointer, `*T` or `*mut T`, is copied, owns nothing and holds no loan.** A `&T` or a `*mut T` is taken where a `*T` is, and a `&mut T` where either is. What one points to is read and written only in an `unsafe` block, and through a `*T` only read.

  | Call | What it does |
  |---|---|
  | `p.add(n)`, `p.sub(n)` | moves by `n` values, within what it points into or to the place past its end; both `unsafe fn` |
  | `p.cast()` | a pointer to another type |
  | `p.read()`, `p.write(x)` | takes the value out, puts one there; neither ends what the place held |
  | `p.drop_in_place()` | ends the value: a container says itself when |
  | `p.size_of_value()`, `p.align_of_value()` | measure what a `*mut T` points to where its type states no size |
  | `slice.from_parts(p, n)` | the slice of `n` values from `p` on |
  | `size_of<T>()`, `align_of<T>()` | a type's size and alignment |

  - Refused: a `*mut T` moved as a `&mut T` is, which no check holds past the first method that returns one.

- **One is never null, and one that may be missing is an `Option<*T>`**, one word with 0 for `None`, as [Zig](https://ziglang.org/documentation/master/#Optional-Pointers) has it. `ptr.from_address(n)` gives an `Option`, `None` of 0, and `ptr.dangling()` a pointer to no value, as an empty list has.
  - Refused: a second type that is never null, as Rust's [`NonNull`](https://doc.rust-lang.org/std/ptr/struct.NonNull.html), by which each container has to choose; null in every raw pointer, by which an `Option<Box<T>>` takes a word more.
  - Cost: a C function that may give null has to be declared so, and one that is not and does is undefined.
- **One to a value in no place is not kept past the statement the value ends with.** `take(&make())` gives a call one. `let p: *Info = &make()`, `Block(info: &INFO)` as a function's result, where `INFO` is [of a type that is not `Copy`](#data-known-at-compile-time), and `block.info = &INFO` are errors that say where the value ends: it was a pointer into a stack that is gone, which a system read a second later. It is followed through names, structs, variants and arrays, and not through a call, so of `make().as_ptr()` and `same(&INFO)` nothing is said.
  - Refused: a warning, as rustc's [`dangling_pointers_from_temporaries`](https://doc.rust-lang.org/rustc/lints/listing/warn-by-default.html#dangling-pointers-from-temporaries), which tells of what some methods give and [not of `&make() as *const _`](https://doc.rust-lang.org/nightly/nightly-rustc/src/rustc_lint/dangling.rs.html), as no program wants such a pointer.
- **What has no byte is at no place of its own**: a `&` to a field or a local of such a type is an address that it could be at, and no pointer made of it reaches what is around it. Rust [says the same](https://doc.rust-lang.org/std/ptr/index.html#safety) of an access of no byte. `&*p` is `p` for each type, so a handle of C may be a pointer to a struct of no field.
- **Behind a `&` nothing changes but what an `UnsafeCell<T>` of `core` holds**, as a `Mutex`, an `Atomic` and a `Once` do. The compiler knows it, and it is never `Sync`, so a package that makes its own lock or queue of one writes `unsafe` where it reads or changes the value and `unsafe impl Sync` where threads may share it. Any other write there by `unsafe` code is undefined, through `p.cast_mut()` too, as in [Rust](https://doc.rust-lang.org/reference/behavior-considered-undefined.html), whose [`UnsafeCell`](https://doc.rust-lang.org/std/cell/struct.UnsafeCell.html) it is. A type that changes what it owns while it is lent by `&` keeps a `*mut` to memory of its own, as `Arena` does.
  - Refused: any such write, which gives up for good what a compiler may take from a `&`; the name `Shared`, which reads as a value of several owners, where this has one.
  - Cost: that memory is allocated, and no check finds a write that breaks the rule.
- **Memory that two threads reach, and one of them writes, is read and written by the atomic operations or under a lock.** An ordinary read may be done once for several, and an ordinary write left out where nothing in its thread reads it, as in [C and C++](https://en.cppreference.com/w/c/language/memory_model). Safe code cannot do otherwise, as `Sync` has it.

**Calling a library's functions**

```
unsafe extern "ws2_32.dll" fn WSAGetLastError() -> i32        // of a library it names
unsafe extern "libc.so.6" let stdout: *mut u8                 // a variable of one

comptime match target.os {                                    // each system's code, checked on every machine
    .Linux => read_linux(),
    .Macos => read_macos(),
    .Windows => read_windows(),
}
```

- **A function of a library is written `unsafe extern fn`**: a call needs an `unsafe` block exactly where the declaration says `unsafe`.
- **One that names no library is of the system's**: on macOS `libSystem` and on Windows `kernel32.dll`, which the loader binds. This is how the library reaches both. On Linux a call of one is an error at `hype build`, as no one library is the system's there.
- **The library reaches Linux through `syscall`**, a function of its own that the compiler supplies, callable only in `unsafe` code, whether or not the program loads a library. On macOS and Windows a call of it is an error. The executable holds no outside code.
  - Refused: the kernel's own code in the program's memory, the vDSO, by which it tells the time in 11 ns: a system call takes 91.
- **`unsafe extern "ws2_32.dll" fn` names another library by the whole name of its file**, as [Zig's `extern "ws2_32" fn`](https://ziglang.org/documentation/master/#Functions) does. The program loads it only where it reaches a function of it. `hype build` does not ask whether it is there, as it builds for other machines: the loader says what is missing. The name is what the system's loader takes:
  - on Linux a file's name, `libsqlite3.so.0`, or a path, `$ORIGIN/libfoo.so` for one beside the executable, where a package may [bring it](#packages);
  - on macOS a path, `/usr/lib/libsqlite3.dylib` or `@executable_path/libfoo.dylib`, as nothing looks a bare name up there.
  - Refused: one name for all the functions of a file, where a declaration no longer says whose it is.
- **An external function takes and returns only what C has too**: numbers, `bool`, raw pointers, an `extern fn(...)`, an `Option` of either, whose `None` is C's null, and a struct marked `@layout(c)`. It may return nothing, or `Never`.
- **One whose last parameter is `...` takes more arguments**, as C's `open(path, flags, ...)`: each an `i32`, `u32`, `i64`, `u64`, `isize`, `usize`, `f64`, a raw pointer, an `extern fn(...)` or an `Option` of either. It is called by its name alone.
- **`unsafe` code relies on a struct's layout only where it is marked `@layout(c)`**: its fields lie in the order written, as C lays them out, and are numbers, `bool`, raw pointers, `extern fn(...)`, an `Option` of either, arrays of them and structs so marked. The layout of any other type is the compiler's.
  - Refused: the order promised for every struct, as Go does, after which the compiler can never move a field.
- **Such a struct is passed by value as each system's C passes one**, to a function of a library, to one that C calls, and back. Not past a `...`, until a program needs it, nor a union, which by a pointer is an array of its size.
- **`unsafe extern "libc.so.6" let stdout: *mut u8` names a variable of a library**, and `mut` in the place of `let` one that the program writes. Its name is the place that a `*T` or a `*mut T` points to, so it is used only in an `unsafe` block, and what the library changes is seen as through any pointer.
  - It is of a type that a field of a `@layout(c)` struct may be, and is named by the rules of a library's function. The program reads its address from the loader's table, so nothing of the library is copied into the executable.
  - Cost: a variable that a library has for each thread, as `errno`, cannot be named, and one that is gives a wrong address with no error: it is reached by C's function, `__errno_location` on Linux, `__error` on macOS, `_errno` on Windows.
- **`target.os` and `target.arch` of `core`'s module `target` are what the program is built for**, two `comptime` bindings. A `comptime match target.os` has an arm for each, so a system the language gains later is an error until it has one. Code for each system is a module like any other, checked on every machine.
  - Refused: an attribute on an item, as Rust's `#[cfg]`, or a file's name, as Go's `_linux.go`: a machine then checks no system's code but its own.

**A program for Linux that calls a library**

- **It is started by a C library's loader**: glibc's, and musl's with `--target x86_64-linux-musl` or `aarch64-linux-musl`. Nothing else differs, `target.os` is `Linux`, and `libc.so.6` stays the name to write, as [musl answers to it](research/2026-12-24-c-musl-paths-case-bench.md#musl). A program that calls no library is the same file and runs on every Linux.
- **With no `--target` it is for musl where musl's loader is on this machine and glibc's is not**, so `hype run` and `hype test` work on Alpine, as [Zig](https://github.com/ziglang/zig/blob/0.14.1/lib/std/zig/system.zig) looks too.
  - Refused: glibc always, by which a program that calls C never starts there.
- The loader looks a name up in every library of the program, so one name from two libraries is an error at `hype build`. A name has no version, so it is glibc's oldest.
- musl looks for a library beside the executable, `$ORIGIN/libfoo.so`, by the name of its file, after the folders of `LD_LIBRARY_PATH`, so two libraries of one file's name are an error there at `hype build`. A function that only glibc has is found missing by the loader.
- **It ends as a program of C does**: the libraries' own ends run after `main`, and what `printf` holds is written. A panic ends it at once, as C's `abort`, and what C holds is lost.
  - Refused: the libraries' ends after a panic too, while other threads still use them.

**Functions that C calls**

```
unsafe extern "libc.so.6" fn qsort(
    base: *mut u8, count: usize, size: usize,
    order: extern fn(*u8, *u8) -> i32,
)

unsafe extern fn by_number(a: *u8, b: *u8) -> i32 { ... }    // `unsafe`, as it trusts the two pointers

fn sort(xs: &mut [i32]) {
    unsafe { qsort(xs.as_mut_ptr().cast(), xs.len(), 4, by_number) }
}
```

- **An `extern fn` with a body is a function that C calls**, and `extern fn(A, B) -> R` is its type, a pointer of 8 bytes. It takes and returns what a function of a library may, and has no type parameters and no `...`. A name of one, as an argument for `qsort`, is such a value, which is copied and is `Send` and `Sync`. A function of a library is one too, and no `comptime` value holds one.
  - Refused: a closure in its place, which is two words where C has room for one: what it would hold goes through the pointer that C hands back, as its libraries have one for that.
- **It is written `unsafe extern fn` where it trusts what it is given**, as an order for `qsort` does, and `extern fn` where any call is right. Both are values of the one type, and to call such a value is `unsafe`, as C may have given it. One that may be missing is an `Option<extern fn(...)>`, whose `None` is C's null.
- **No effect is in force in it but by a `with` of its own**, as C hands it no implementation, so `Out.print` by name is an error there. One that asks an effect through a reference it is handed names it in braces, and who names it as a value has that effect in force, as if calling it: the type has no effects. Else C is a way around effects.
  - Refused: the implementation in force where it is named, which C has no place to keep.
- **A panic in it ends the program, as everywhere**, so nothing unwinds through C. C that jumps over it, by `longjmp` or an exception of C++, is undefined, as what it holds never ends. It may run on a thread that C started, as nothing of the language's is kept by thread.
  - Cost: a full stack is not told of on such a thread.

## Basics

### Syntax

```
use std.fs.Fs

/// A rectangle. Three slashes document what follows; `//!` at the top of a file documents the module.
struct Rect { w: i32, h: i32 }

fn area(w: i32, h: i32) -> i32 { w * h }        // the last expression is the value

let total = price
    .scale(2)                                   // a line that starts with `.` goes on with the one before
    .round()

let ok = check(
    first,
    second
)

names.replace(name.move(), 1).drop()            // the old value is not needed
save(&item).drop()                              // the error is ignored, and that is visible

let v = Vec<i32>.new(alloc)                     // `< >` holds types
let buf: Array<u8, 64> = Array.filled(0)
let origin = Point(x: 0, y: 0)                  // a struct value has parentheses
```

**Files, lines and names**

- **A source file and a manifest are UTF-8, and `hype fmt` ends each with one line end.** A character nobody sees is an error, in a comment and a text too, as by it a file reads as another than it is. A text writes one by its escape, `\u{202E}`. These are:
  - one that turns the direction of text, U+202A to U+202E and U+2066 to U+2069, as [Rust denies](https://doc.rust-lang.org/rustc/lints/listing/deny-by-default.html#text-direction-codepoint-in-comment) them for [CVE-2021-42574](https://nvd.nist.gov/vuln/detail/CVE-2021-42574);
  - a control character but a tab and a line end, a carriage return alone among them;
  - a byte order mark. `hype fmt` takes one at the start away, and leaves the others, which may be part of what a text says.
  - Cost: a comment in Arabic or Hebrew does without them.
- **There are no semicolons**: a statement ends at the end of a line whose last token can end one: a name, a literal, `)`, `]`, `}`, `?`, `break`, `continue` or `return`. A line that ends with anything else continues: an operator, a comma, `=`, `=>`, `->`, `:` or an open bracket. A line that starts with `.`, `)`, `]` or `>` continues the one before it, the last as it closes a list of types on a line of its own. An `else` starts no line: it follows its `}`. The `fn` or `async fn` of a [test or a bench](#tests-and-benches) may start the line after its name, and one with a name of its own is the next item.
  - Refused: [Go's rule](https://go.dev/ref/spec#Semicolons) alone, where the last argument of a call closed on its own line needs a comma.
- **A comment runs from `//` to the end of its line.** Lines of exactly three slashes, `///`, document the item, field or variant that follows them, above its attributes, and `//!` lines at the top of a file the module. Their text is Markdown, and each stands on a line of its own. A `///` with nothing to document is an error.
  - Refused: `/* */`, where a missing end hides the rest of the file.
- **A name is ASCII letters, digits and `_`, and starts with no digit**, so no two that look alike differ, as a Latin `a` and a Cyrillic one do. A text, a character and a comment hold any character.
  - Refused: letters of every script, as [Rust](https://doc.rust-lang.org/reference/identifiers.html) and Go, with rules of what is one name and lints for look-alikes.
- **Code nests 256 levels deep at most**, brackets, blocks and types alike, and a file with more is an error, so no file makes a compiler run out of stack. A type nests 512 deep at most with what its names stand for, and is written with 65,536 types, and a trait builds on 1,024 traits, counted with their arguments. A chain of one operator or of calls, `a + b + c`, has up to 16,384 links in one another, past which what walks it could run out of stack too.

**Expressions**

- **The last expression of a block is its value.** A statement's value must be `()`, and so must the last expression of a block whose own value is dropped: a function that returns nothing, a loop's body, an `if` without `else`, and [a function that returns a `Result` or an `Option`](#errors), whose value stands after `return`.
- **A value cannot be lost silently: an unused result is an error.** It is discarded only explicitly, with `.drop()` or `let _ =`. A `&mut` that a call gives may be left, as it is lent and nothing is lost with it. So a builder that changes itself, `fn size(self: &mut Self, …) -> &mut Self`, is written `if wide { b.size(800, 600) }`, as Rust's [guidelines](https://rust-lang.github.io/api-guidelines/type-safety.html) prefer them.
- **A name that nothing reads is a warning where its type is marked `@must_read`**, as `Result` is and an enum of a package may be: what such a value says, as an error, is lost with no word. Told of is that of a `let` or a `mut`, which a later one of its name may hide, of a pattern or a loop. To be assigned to is not to be read. `let _ = save()`, `save().drop()` and `catch _` lose it on purpose. A parameter is no such name, as the caller chose what it holds.
  - Refused: an error, as what is half written has many; the same for a name of any type, which such code has more of still.
- **What is written first runs first**: the operands of an operator, the arguments of a call and the fields of a struct value are evaluated left to right. `a += b` reads `a` before `b` runs, as `a = a + b` does. An index is checked against what stands there once all of the place is evaluated: in `xs[0][{ xs = &short 2 }]` the position 0 is checked again in the new `xs`.
  - Refused: Rust's order of an assignment, the right side before the place, a second order for one operator.
- **An assignment gives no value**: it is a statement, or all that an arm, a closure or a `defer` does. `a = b = c`, `if a = b { }` and `f(a = b)` are errors.
- **Operators and their precedence are Rust's, without `as`.** Comparisons and ranges do not chain: `a < b < c` and `a..b..c` are errors.
  - Refused: Go's five levels, where `a + b << c` groups unlike C.

**One spelling, one reading**

| Written | Error, as |
|---|---|
| `if (a > b) { }`, `--x`, `!!x`, `-> ()`, `use a.{b}`, `while true`, `let mut` | it says nothing: `if a > b`, `x`, `x`, nothing, `use a.b`, `loop`, `mut` |
| `.Red => { return None }`, `else { 0 }`, `else return None` | one expression has one form: `.Red => return None`, `else 0`, `else { return None }` |
| `!a == b`, `!a is P` | it reads in two ways: by Rust's order it is `(!a) == b` |
| `x else a \|\| b` | the fallback goes to the end |
| `match k { … }.len()` | after a `}` a reader takes `.` for the next thing: `(match k { … }).len()`, or a `let` |

- **What says nothing is an error**, so a thing has one spelling: parentheses around the whole of a condition, a pattern or a type, or around others, and what the table shows. A head in parentheses that ends with a block or holds an `else` or a `catch` keeps them, `if (flag else false) { }`, as the `{` after it is read as the body's.
  - Refused: warnings, or a formatter that takes them out, by which both forms are right to a reader, as `gofmt -s` and Clippy have it.
- **A block of one expression is written in one way**: bare after `=>`, `.Red => return None`, an assignment among it; after the `else` of an `Option` a value bare, `else 0`, and what gives none in braces, `else { return None }` and `else { panic("no name") }`, as its type says; after `catch` in braces, `catch _ { 0 }`. The branches of an `if` have braces always.
- **What reads in two ways is an error that shows the parentheses.** Beside those of the table it is an operator, a `?` or a call after the `}` of an `if`, a `match`, a `catch`, a loop, a block or a closure that states its result, and `let Shape(size:) = x else { return }`, whose pattern takes every value, so the `else` is of an `Option`: `let Shape(size:) = (x else { return })`. An `unsafe { … }` goes on, as it is written around the smallest part.

**Brackets**

- **Each bracket has one job**: `( )` holds values, `{ }` a body or a set of names, as `use net.{Net, Address}` has it, `< >` types and what else a generic takes, `[ ]` the elements of an array and a place in one. So `x[i]` is always a place, and what an array in a field holds is called as `table.each[1](4)`.
  - Refused: types in `[ ]` too, as Go and Scala write them, by which a reader and each stage of a compiler sort out what a bracket holds.
- **A `<` after a name opens a list of types where a `>` closes one that is followed by a `(`, a `.`, a `{`, or by what no operand starts with**: a `)`, a `]`, a `}`, a `,` or the end of the line. Anything else is "less than". [C#](https://github.com/dotnet/csharpstandard/blob/draft-v8/standard/lexical-structure.md#625-grammar-ambiguities) decides by much the same list.
  - Comparisons do not chain, so only a comma makes a text that both could be: `g(a < b, c > (d))` is a call of `a`, and an error that says to put the comparison in parentheses.
  - Refused: a mark before the list, as Rust's `::<`, a second way to write arguments.
- **A comparison or a shift among type arguments takes parentheses**, `Array<u8, (N >> 1)>`, so a `>` always closes the list, and `Vec<Vec<u8>>` two.
- **A `{` after an expression always opens a block**: a struct value has parentheses, `Point(x: 0, y: 0)`.
  - Refused: `Point { x: 0 }`, which needs parentheses in a condition, as in Rust.
- **A list between brackets may end with a comma, whatever it lists.** One value in parentheses is no list: `(42,)` is an error, as a value, a type and a pattern.
- **The brackets after a name hold something**: `A<>`, `f<>()`, `struct B<> { }` and `a[]` are errors, as in [Go](https://github.com/golang/go/blob/master/src/cmd/compile/internal/syntax/parser.go). An array literal may be empty, `[]`.

**Generic types and slices**

- **The last type parameters of a struct or an enum may have a default**, `struct Vec<T, A: Alloc = Heap>`. A type written with fewer arguments takes it, as `Vec<String>`; in an expression an omitted argument is found [within the statement](#bindings): `Vec.new(&arena)` is on that arena, and what it holds is said by the type of the place it is given to. The impl of a trait's function called on the type states it too, as `Vec<u8>.made(heap)` where `Made` is implemented for `Vec<T>`; where several impls may be of the type and differ in the argument, it is written.
- The type of a field writes out an argument whose default gives or takes another parameter through a `fn`: `Deferred<i32, &fn() -> i32>` of `struct Deferred<T, F = &fn() -> T>`.
- **A fixed-size array is an ordinary generic, `Array<T, N>`.** A slice is written `[u8]`, a literal `[1, 2, 3]`. A reference to an array is taken where one to a slice is expected: `total(&buf)`, `sum(&[1, 2, 3])`.
- **An array of several dimensions is an array of arrays, and `Array<u8, (2, 3)>` is short for `Array<Array<u8, 3>, 2>`**, 2 rows of 3, as [Go](https://go.dev/ref/spec#Array_types) has `[2][3]uint8`. The sizes stand in the order of the indices, and `a[(y, x)]` is `a[y][x]`. So a row lies in one piece, a literal is written as the array lies, `[[1, 2, 3], [4, 5, 6]]`, and `a[y]` is a row.
  - A list without names stands in these two places alone, and is no [tuple](#tuples). It holds two numbers or more.
  - Both types may be written, as two tables of 256 are no table of 2 by 256. An error, a hint of the editor and `T.name` show the short one. `.filled(…)` takes a row, as it does of the long one: `.filled(Array.filled(0))`.
  - `a[(y, x)]` also reads a slice of arrays, and each index is checked. One is a `usize` and no range, fewer than there are sizes give a row, and more are an error.
  - On a type of the program `g[(y, x)]` is the [`Index`](#traits) of the array `[y, x]`, an `Index<Array<usize, 2>>` or one of another number, and `g[[y, x]]` is an error that shows it. Where a type has several, numbers that nothing else gives a type are `usize`.
  - Where the sizes are known only as the program runs, `std.grid` has a `Grid`, and views of its rows, columns and parts.
  - Refused: `a[y, x]`, as C# and [C++](https://en.cppreference.com/w/cpp/container/mdspan) have it, where the type has its sizes in parentheses; the first index the fastest, as in Fortran, by which a literal lies in memory in another order than it is written; a type of its own beside the array of arrays.
  - Cost: `(x, y)` of a picture is written `(y, x)`.
- **So is a `&Vec<T>` where a `&[T]` is stated, a `&mut Vec<T>` where a `&mut [T]` is, and a `&String` where a `&Str` is**, at an argument, a field, a result and an annotation, whose type is written, as at Rust's [coercion sites](https://doc.rust-lang.org/reference/type-coercions.html#coercion-sites).
  - It is done once, not through a second such type, and never finds a method, a field or an operand of `==`, before which `.as_str()` and `.as_slice()` are written.
  - Any type may have it, by the library's trait `View`, which has an `@unsized type Of` and a `fn view(self: &Self) -> &Self.Of`, and by `ViewMut`.
  - Refused: `.as_slice()` at each place, where an array has none; the operands of `==` too, a rule for comparisons alone.

**Functions**

- **They are not overloaded**: a module, an `impl` or a trait declares one function of a name, so a search for the name finds what a call runs, and the name alone is a value, as in `items.each(check)`.
  - Refused: a function for each number of arguments, as Swift and Java have, by which a reader counts them to know which one runs, and an import, an error and a value of a `fn` type each speak of a set.
- The words before `fn` stand in one order, `pub comptime async unsafe extern fn`, and a closure's as `async move ||`. No function has all of them: [a `comptime fn`](#comptime) is neither `async` nor `extern`, and [a `gpu fn`](#functions-for-the-gpu) has only its visibility beside `gpu`.

### Formatting

A program has one formatted text, which `hype fmt` writes and no option changes: four spaces a level, 100 columns a line, and a list on one line where it fits, else an item a line with a comma after the last. The rest of the style is in [`fmt`](../compiler/hype/fmt/AGENTS.md#the-style).

### Bindings

```
let x = 5_i32                           // immutable
mut y = 5_i32                           // mutable
comptime N = 64_usize                   // computed at compile time, immutable

fn count(mut n: i32) -> i32

let (a:, b:) = pair                     // neither changes
mut (a:, b:) = pair                     // both do
(mut a:, let b:) = pair                 // each name says so itself
(a: mut sum, b: let count) = pair       // under other names

mut names = Vec<String>.new(heap)       // the type is known here
mut found: Option<i32> = None
let first = &names[0]                   // known from the statement
mut n = 0_usize                         // `mut n = 0` is an error, whatever a later line gives it
```

- **`mut` is the only word for mutability**: before a name, before the brackets that names stand in, or after `&`.
- **One word says of each new name whether it changes**, `let` or `mut`, before the name or before the brackets around it, in a pattern of any struct, variant or tuple: `mut Symbols(table:, names:) = …`, `Goal(let trait_ref:, mut args:) = …`. A name with none, or with a second, is an error, and so is `mut` inside `let (…)`, which says that nothing changes and then that something does.
  - Refused: a word before the brackets alone, as [Swift](https://github.com/swiftlang/swift-book/blob/main/TSPL.docc/ReferenceManual/Patterns.md#value-binding-pattern), where one name of several that changes makes all of them change, or takes a line more; a bare name as a new one that does not change, `(line:, start: mut start) = …`, as [Zig](https://ziggit.dev/t/new-destructuring-syntax/1757) and [C#](https://learn.microsoft.com/en-us/dotnet/csharp/deconstruct) have it, which reads as an assignment to `line`: `(line:, start:) = …` stays an error, free to mean that.
- **The type of a name is known where it is declared, and no later line has a say.** What the statement holds may settle it from any side of it. Where it does not, that is an error, which shows the type if a later line tells it.
  - A closure's parameter is told by an argument after the closure too, `applied(|a, b| b, 1_u8, name)`, as that is one statement. What needs its type in the closure's body asks for it before that, and is an error.
  - The library writes a type once, on the call that takes its arguments, `Vec<String>.new(heap)`, and on the name where none does, `mut found: Option<i32> = None`.
  - Refused: a type taken from what later lines do, as Rust's, by which a reader looks below for what a name holds, and an error stands far from its cause.
- **A value of a generic struct or enum takes the arguments that its place states**, and each part of it is given to what it holds there: `let all: Option<&[u8]> = Some(&buf)`, `return Box.new(heap, dog)?` where a `Result<Box<dyn Animal>, E>` is returned. So what does not fit is told of itself, and not the whole value.
  - What stands before a `?`, an `else` or a `catch` holds what its place states: a closure in `let job: Box<fn(i32) -> i32> = Box.new(heap, |n| n + 1)?` takes an `i32`.
  - An operator's first operand takes none, `Scaled(by: x) * 2.0`, as an operator may give a type other than it is given.
- **A pattern of a `match`, an `is`, a `for` or a closure binds names that do not change**, and a `mut` before one is of that one alone. `let` has no place there.
- **A binding may take a name that is already visible**: another binding's, a parameter's, an item's. It hides the earlier one from the next statement on, so `let n = clamp(n)` reads the old `n`. The hidden value lives to the end of its own block.
  - Refused: an error, as in Zig, where a value refined in steps takes a name a step.

### Conditions and loops

```
let size = if n > 10 { "big" } else { "small" }    // `if` and `match` are expressions

for p in &players { ... }                          // each is a `&Player`
for i in 0..10_usize { ... }                       // 0 to 9
for b in 0..=255_u8 { ... }                        // 0 to 255
for n in it.move() { ... }                         // an iterator
while queue.len() > 0 { ... }
loop {
    let msg = next()
    if msg.empty { continue }
    if msg.done { break }
}
```

- **A condition has no parentheses, and braces are required.**
- **A choice between two values is an `if`**: there is no ternary operator, and `bool` has no method for it.
  - Refused: `b.select(x, y)`, which computes both, so `(at < len).select(xs[at], 0)` panics.
- **No loop gives a value.** `loop`, `while` and an `if` without `else` have the type `()`, and a `loop` with no `break` the type `Never`. The branches of an `if` with `else` have one type, which is the `if`'s.
- **`break` leaves the innermost loop and `continue` goes to its next turn.** Loops have no labels: nested ones are left through a function with `return`.
- **`a..b` is the library's `Range`, from `a` and before `b`, and `a..=b` its `RangeInclusive`, whose end is in it**, a type of its own with a start and an end, as Rust is [moving to](https://rust-lang.github.io/rfcs/3550-new-range.html). `0..=255_u8` counts to its end, as a `for` asks whether a value is the end before it adds one.
- **In an index an end may be left out**, `xs[1..]`, `xs[..n]` or `xs[..=n]`, as in Rust: a type of the program is asked for an `Index` of a `RangeFrom` where the end is, and of a range from the `usize` 0 where the start is.
  - Refused: `a..b + 1` for a range with its end, which overflows at the last value of a type; `xs[..]`, as `&xs` is the whole; an open range outside an index, until somebody needs one.
- **`for` goes through three things**: the integers of a range; an array or a slice, of each value of which it lends a `&` or a `&mut`; and a value that implements `Iterator`, whose `next` it calls until that gives `None`, or `IntoIterator`, whose `into_iter` gives one. The value is given as any other, and the pattern matches every value.
- **An iterator is an `IntoIterator`, by the library's `impl<I: Iterator> IntoIterator for I`**, whose `into_iter` gives the iterator, so a loop and an explicit call agree on every type, a parameter bounded by `Iterator` among them. It is an impl as any package writes one, and as [Rust has it](https://doc.rust-lang.org/std/iter/trait.IntoIterator.html#impl-IntoIterator-for-I).

### Modules

```text
package.hon            // the manifest
src/
  main.hype            // the program starts at its `fn main`
  player.hype          // module player
  world/
    map.hype           // module world.map
```

```
Package(
    name: "mona.game",
    version: "0.3.0",
    allow_unsafe: ["mona.sqlite"],
    dependencies: (
        std: Compiler,
        sqlite: Path("../sqlite"),
        json: Git(url: "https://example.org/mona/json", name: "mona.json", at: Tag("v1.4.0"), hash: "h2:..."),
    ),
)
```

```
use player.Player             // a single name: written as Player from here on
use world.map                 // a module: written as map.load(...) from here on
use world.map.{Tile, load}    // two items of one module

export struct Player { export name: String, pub seed: u64, hp: i32 }    // name: every package; hp: this module
pub fn spawn(heap: Heap) -> Player { ... }                              // this package
local fn load_row(at: usize) { ... }                                    // the module above and all under it
fn pick_name() -> &Str { ... }                                          // this module

comptime MAX_PLAYERS = 10_usize    // allowed
mut counter = 0_i32                // error outside a function
```

**The program and its manifest**

- **A package is a folder with a manifest, `package.hon`, and a `src/` folder, and a file is a module.** It is declared nowhere: the path in `use` matches the path to the file.
- **`main` returns nothing, a `u8` that is the program's status, or a `Result` of either**: an error is printed on standard error after `error: ` and the status is 1. A program ends with a status only by returning from `main`.
  - Refused: an `exit` beside it, which leaves a must-close value unclosed with no panic.
- **The manifest is one value of Hype, a `Package`, in the format [`.hon`](HON.md).** `dependencies` has a field for each package that this one uses, whose name `use` paths start with. [`core`](#packages) is listed nowhere, as every package has it, and `std: Compiler` is the entry of a package that uses `std`.
- **Data that people write has one format, a value as it stands in Hype, and its files end with `.hon`**: the two manifests, and what a program reads and writes by `hype.serial`. A `.hype` file is code and nothing else. So who reads Hype reads a manifest, and `hype fmt` and an editor need no second grammar, as Zig parts [`.zig` and `.zon`](https://ziglang.org/documentation/0.17.1/#import).
  - Refused: TOML and JSON, a second syntax, and JSON has no comment; a manifest that is a program, as Swift's `Package.swift` and Zig's `build.zig`, by which to look at a package is to run its code, and `hype add` cannot change what was computed.
- **A file names the type of its value**, `Package(...)` or `Workspace(...)`, so one in the wrong place is an error.
- **What a manifest holds is a struct that the compiler reads it by**, field by field, and an editor completes the fields from there. A field that a file leaves out has its default, and one that must be there is told of at the type's name. The options that a build gives to others have a field of their own, `set_options`, so an entry of `dependencies` says where a package is and nothing else, and a pin that sets some cannot be written.
- **All that is wrong in a manifest is told at once**, but where it has an error of syntax, which alone is told then. What hangs on several fields is asked only where each of them is right.
- **`package.hype` and `workspace.hype` are no files of the language.** While one is there and no `.hon`, the error says what it is called now.

**Which files are modules**

- **Every `.hype` file under `src/` is a module and is checked, used or not.** A file or a folder there is named as a name is written, and no keyword: `my-file.hype` is an error.
  - Refused: reading only what is named, as Rust, where a file drops out of the build without a word.
- **One whose name starts with a `.` is passed over**, before it is asked what it is, as [Go](https://pkg.go.dev/cmd/go#hdr-Package_lists_and_patterns) does: Emacs keeps a link to nothing beside a file being changed, and macOS leaves `._` files on other disks.
- **A file that git ignores is a module like any other.** One that is to stand aside gets a `.` before its name.
  - Refused: the rules of `.gitignore`, as [Cargo](https://doc.rust-lang.org/cargo/reference/manifest.html#the-exclude-and-include-fields) goes by where it publishes, which take in those of each person's own git, so a module would be there on one machine and not on another.
- **A file or a folder under `src/` or [`assets/`](#files-that-become-data), and either itself, is an error where it is a link**, so a file has one path, the one an editor opens it by, and is one module. The folder of a package may be behind one.
  - Refused: links passed over, as Go does [where it lists packages](https://github.com/golang/go/issues/17451), by which a file drops out of the build without a word.
- **A `..` in a path of a manifest leads to the folder above what the name before it leads to**, also where that is a link, on every system, as [POSIX](https://pubs.opengroup.org/onlinepubs/9799919799/basedefs/V1_chap04.html#tag_04_16) resolves a path.
  - Refused: what the system does, as Windows [takes both names away](https://learn.microsoft.com/en-us/dotnet/standard/io/file-path-formats#path-normalization) before it looks, so one manifest names two packages.

**Imports and names**

- **A `use` names a module, or one item of a module, by its path from the package's `src/`**, and the last name of the path is the one it declares in the file. Of three modules `east.log`, `west.log` and `north.log` one file names one so, and takes the items it needs of the others, `use west.log.write`, or a module between that calls them.
- **There are no glob imports (`use world.map.*`), no renaming on import and no re-exports.** Every name has one place of declaration and one spelling, so a plain search for it finds it.
- **`use tokens.{Tokens, token_text}` is a `use` of each name in the braces**, as [Rust](https://doc.rust-lang.org/reference/items/use-declarations.html), Scala and Gleam write it. The braces stand last and hold names alone, so a path is read on one line, and a module itself has a `use` of its own: `use command` beside `use command.{Command, Dump}`.
  - Refused: paths and braces inside the braces, and `self` for the module, as Rust's.
- **A name that a `use` brings in and that nothing in its file reads is a warning**, ``nothing in this file reads `swap` ``, in the package being built: such a line is what an edit leaves behind. rustc [warns of it too](https://doc.rust-lang.org/rustc/lints/listing/warn-by-default.html#unused-imports). What a condition leaves out and a `test` read a name as the rest does, since another target or `hype test` has it, and a trait is read by a call of a method that has the name of one of its own.
  - Refused: an error, as [Go's](https://go.dev/doc/faq#unused_variables_and_imports), which stops a program that is being written.
  - Cost: a name that a field or a binding has too is taken for read.
- **Without `use`, a file sees what the language names and 18 names of the library**, as with [Rust's prelude](https://doc.rust-lang.org/std/prelude/index.html).
  - Of the language: the number types, `bool`, `char`, `Str`, `Fmt`, `Never`, `Array`, `Option`, `Result`, `Some`, `None`, `Ok` and `Err`.
  - Of the library: `Vec`, `String`, `Map`, `Set`, `Box`, `Heap`, `OutOfMemory`, `Copy`, `Eq`, `Ord`, `Hash`, `Show`, `Writer`, `Iterator`, `From`, `assert`, `panic` and `unreachable`. No package adds to them, no effect is among them, and a `use` of one says nothing and is an error.
  - Any other name takes a `use`, `Out` among them, and an error for one that is missing shows the line that brings it.
  - Refused: a `use` for each, 28% of all such lines.
- **A name the language declares is declared by nothing else**: no item, field, parameter, binding or `use` is named `bool`, `u2` or `Option`. One of the 18 may be, as a program has a `Map` or a `Box` of its own, and then stands for that in its file.
- **A file declares a name once**: two items, or an item and a `use`, cannot share one. Nor can an item have the name of a module under its own: `world.map` is the item `map` of `src/world.hype` or the module `src/world/map.hype`, never both.

**Who sees an item**

| Word | Who sees it |
|---|---|
| none | its module |
| `local` | the module above and all under that one: of `src/world/map.hype`, `world`, `world.map` and every `world.*` |
| `pub` | its package |
| `export` | every package |

- **An item, a field, a method, an operation of an effect and a `comptime` binding take the same words.** A variant is seen as its enum is, and a struct is built only where each of its fields is seen. A forgotten `export` is an error at the first use, where a forgotten `pub(package)` would be told to nobody.
  - Refused: `pub(package)` beside a `pub` for everyone, as Rust, whose own [RFC](https://rust-lang.github.io/rfcs/2126-path-clarity.html) says that people leave the longer word out; the package as the default and a word for private, as [Swift](https://docs.swift.org/swift-book/documentation/the-swift-programming-language/accesscontrol/), by which nothing in a file says what others use; a word for the members of a workspace alone, as Swift's [`package`](https://github.com/swiftlang/swift-evolution/blob/main/proposals/0386-package-access-modifier.md): they are packages so that each has an edge.
- **`@sealed` on a struct says that its own package alone builds one, and takes it apart**: `@sealed export struct Mesh<V> { }`. One with no field hides none, so without the marker anyone builds it. It is for what stands for something the value does not hold, as the `Heap` does, and a `Mesh`, which is what a draw gives.
  - It stands on an `export struct` that writes no field: a private one says the same of a module, and with none but exported ones whoever holds the value sets them. What needs the stricter border of a module has its private field.
  - A pattern is held to it, `let Token() = t` and `let Token(..) = t`, as a program could else end a value that [must be closed](#destructors) with no call. So is what [`T.variants`](#reflection) builds, by the sight that the body has of private fields.
  - Refused: no struct without fields is built outside its module unless a marker says so, as [in Swift](https://github.com/swiftlang/swift-book/blob/main/TSPL.docc/LanguageGuide/AccessControl.md), which more structs need than are kept so; `@non_exhaustive`, which says that something may be added; a struct with no body, `export struct Mesh<V>`, which says nothing of why.
- **`local` in a module at the top of `src/` is an error**, as there it would be `pub`.
  - Refused: `pub(parent)`, which this was, long for what stands before some 1,700 items; `pub` in its place, by which a whole package sees what is meant for one folder, 408 `unsafe fn` among it.
- **`local` is a word before a declaration alone**, on the line where that starts, as `type` is, and a name anywhere else: `local: LocalId` is a field of that name, and `local seed: u64` a field `seed`.
  - Refused: a keyword, by which the compiler alone would rename some 550 names.
- **What a declaration names is seen at least as widely as what it declares**: `export fn spawn() -> Player` is an error where `Player` is `pub`, and `pub fn open() -> Secret` where `Secret` is private. A field and a method are seen no further than their type, so `export` on one of a `pub struct` names `pub` types. What its module alone sees names whatever the module does.
  - Refused: a type in the signature that the caller does not see, as Go allows, a value to hold and write in no signature of one's own.
- **An impl states an associated type through another as `Self.Other`**, in any order: `type Item = Option<Self.Other>`. One that needs itself is an error.
- **An associated type that an impl states is seen by whoever sees the trait and every type of the impl's header**, as each type of a signature is: `type IntoIter = Members<T>` of an `export` type is one that is `export`, its fields private. As Rust, which made [most checks of this kind](https://rust-lang.github.io/rfcs/2145-type-privacy.html) lints and kept this one [an error](https://doc.rust-lang.org/error_codes/E0446.html).
- **At module level the only binding is `comptime`**, which is what guarantees that there is no global state.

### Packages

```
Package(
    name: "mona.game",                  // the owner, then the package
    version: "1.4.0",                   // asked only of a package fetched at a tag
    executable: "game",                 // without it, the package's part of `name`
    macos: 26,                          // the first macOS it runs on
    dependencies: (
        std: Compiler,                  // the standard library
        json: Git(url: "https://example.org/mona/json", name: "mona.json", at: Tag("v1.4.0"), hash: "h2:..."),
        tools: Path("../tools"),        // a folder
    ),
    pins: (json: Path("../json")),      // in place of the fetched one, for the whole build
)
```

```text
hype add https://example.org/mona/http    # an entry at the newest tag, or at the one `--at` names
hype update                               # every entry with a tag to the newest, or those it is given
```

**The library**

- **`core` is small, and asks the system for nothing**: it holds what the language stands on and what nearly every program uses, as `Option`, the traits of the operators, the text of a value, `Vec` and `Map`. `std` holds the rest: files, the clock, threads, the memory behind the heap, and also what asks the system for nothing and few programs need, as base 16 and base 64. Every build reads all of `core`, and no program can leave it out.
  - Refused: all that can be written without the system in `core`, by which it grows with each such module.
  - Cost: a package that only shows a hash in base 16 names `std`.
- **Every package has `core`, and `std` is optional**: a package that uses it says so by an entry, `dependencies: (std: Compiler)`, and a program holds it where a package of it does. So a manifest shows which package can ask the system for anything, and a program of `core` alone holds nothing of `std`, its start and its heap among it. As an [RFC of Cargo](https://rust-lang.github.io/rfcs/3875-build-std-explicit-dependencies.html) has it, `std = { builtin = true }`.
  - `Compiler` says that the text is the compiler's own, as Go has [its library in the toolchain](https://go.dev/doc/toolchain). It takes no version, so all of it always fits and a new compiler changes no manifest.
  - A `use` of `std` with no entry is an error that shows the entry. A `use` that only tests, benches and what stands under `@when(test)` read needs none: `std` is there to check and run them, and no program holds it for them.
  - `Compiler` stands for `std` alone, and `std` takes no other place, in a workspace that has a `std` of its own too.
  - Neither name is another package's or a module's at the top of `src/`, and their `unsafe` code and their effects need no grant, as the compiler needs none.
  - Refused: `std` in every package but one that says `std: false`, by which a package that only forgot to say so shuts out each program without it; `std` where some file names it and no manifest does, by which one `use` changes what a package can be used in and nothing tells of it; a package fetched at the compiler's version, by which the first build needs a network.
  - Cost: a line in the manifest of nearly every program.
- **A program without `std` has what `core` has.** `main` takes no `Heap`, is no `async fn` and returns nothing or a `u8`, as `std` gives memory, runs what waits and prints an error: anything else is an error that shows the entry. It takes the effects that a package of the program has a `@default` for.
  - A panic in it prints its line and ends the program with the status 101, as in any other: where no package has a [`@lang(runtime_panic)`](#attributes), the text is written by the code that the compiler makes for a failed check.
  - A `Mutex` and a `Once` work in it too: who waits for one tries until it has it, as nothing in `core` asks the system to wait.
  - It may name `Heap`, `Vec` and what else takes one, and drop a value that could hold memory: with no `Heap` to be had, that code never runs.
  - A `Map` in memory of the program's own needs `std`, which gives the random numbers of its key, so a program that fills one without is an error that shows the entry.
  - Refused: a key that is the same in each run, by which who sends a program its input can [make the map slow](https://doc.rust-lang.org/std/collections/struct.HashMap.html), and nothing tells of it.
  - Refused: the processor's trap with nothing printed, by which a program says less of what went wrong for leaving `std` out.
  - Cost: one that [runs out of stack](#errors) is ended by the system with nothing printed, as `std` answers for that. A fix in `Vec` or in `File` comes with a compiler, which holds 1.2 MB of text more for `std`.
- **`core` depends on nothing, and `std` on `core` alone**, so neither has `dependencies`.
- **A name of the library has one home**, `core.vec.Vec`, and `std` exports none of `core` again.
  - Refused: `std.vec.Vec` beside it, as in [Rust](https://doc.rust-lang.org/core/), two spellings that a linter then [tells apart](https://rust-lang.github.io/rust-clippy/master/index.html#std_instead_of_core).
- **A package named `hype.core` or `hype.std` in the workspace of what is built takes the place of the compiler's**, so each is changed and tested with no compiler built in between, and another package can stand in for `std`, for every `std: Compiler` of the build. Nowhere else is one replaced. The compiler's `std` comes with the compiler's `core` alone, whose items it is written with: a workspace with a `core` of its own brings a `std` too, or has none.

**What a package says of itself**

- **A package is the name it declares in its manifest**, `name: "hype.std"`, an owner, then the package. Every manifest states it, and every field but it and a tagged package's `version` has a default. Each part is a lowercase letter, then lowercase letters, digits and `_`, 32 bytes at most, so no two names differ by their letters' case alone, and none of the names that Windows keeps for devices, as `aux`, since files are named by it.
- **A build holds one copy of each package.** A dependency's entry says where to get it, and two entries that lead to one name are one package. Two folders of one build that declare one name are an error, and so are two contents of one name and version.
- **`version` states what the package is.** Where one is fetched at a tag, the tag names the same version, as `v1.4.0`, or it is an error.
- **`executable: "hype"` names the package's executable**, as [Cargo's `[[bin]]`](https://doc.rust-lang.org/cargo/reference/cargo-targets.html#the-name-field) does. It is written as a part of `name` is, so it holds no `.` and no path. In a package with no `fn main` it is an error, as it names nothing.
  - Refused: no word of it, where `main.hype` is misspelled.
- **`windowed: true` says that a package opens windows, and holds for every program that it is in**, so `hype.window` says it once and no program does. Such a program is given no [console](https://learn.microsoft.com/en-us/windows/console/console-allocation-policy) by Windows where it is started from none, as by a click, and in a terminal it writes there as any other. Elsewhere it changes nothing.
  - Refused: a key of the program, as Rust's [`windows_subsystem`](https://doc.rust-lang.org/reference/runtime.html#the-windows_subsystem-attribute), which each program with a window has to know of, and by which its errors are seen nowhere.
  - Cost: before Windows 11 24H2 the console opens still.
- **`macos: 26` says the first macOS that a package runs on**, and a program needs the latest that a package of it says. Without one it runs from macOS 12 on. The executable states it as [the system and the SDK it is for](https://developer.apple.com/documentation/xcode/build-settings-reference#macOS-Deployment-Target), so an earlier system says at the start that it is too old, and AppKit behaves as that version does.
  - Refused: a key of the program, which has to know what its packages call; the system the program is built on, by which one source gives two programs.

**Files that a package brings**

```
Package(
    name: "mona.sqlite",
    has_unsafe: true,
    files: [
        File(target: "x86_64-linux", name: "libsqlite3.so", url: "https://example.org/3.55.0/linux.so", hash: "sha256:..."),
        File(target: "x86_64-windows", name: "sqlite3.dll", url: "https://example.org/3.55.0/windows.dll", hash: "sha256:..."),
    ],
)
```

- **`files` names what a program needs beside it and no Hype source can give**, as a library of C, by address and hash. A program that depends on the package says nothing, and `hype build` puts the file of its target beside the executable.
- **The address and the hash stand in the manifest**, as in SwiftPM's [`binaryTarget`](https://github.com/swiftlang/swift-evolution/blob/main/proposals/0272-swiftpm-binary-dependencies.md) and Julia's [`Artifacts.toml`](https://pkgdocs.julialang.org/v1/artifacts/). The hash of a fetched package covers its manifest, and so its files: who changes what lies at the address changes nothing but gets an error.
  - Refused: the files in the repository, as [NuGet's packages](https://learn.microsoft.com/en-us/nuget/create-packages/native-files-in-net-packages) have them, which grows with each update; a program of the package that runs as it is built, as [Dart's hooks](https://dart.dev/tools/hooks) and Rust's `build.rs`, which may do anything on the machine of whoever builds.
  - Refused: several addresses for one file, and a mirror.
  - Cost: an address that is gone breaks a build where no cache has the file, as a repository's does, and a pin of the package names another.
- **Only the file of the target is fetched, and only by what makes an executable**: `build`, `run`, `test` and `bench`. `check` and an editor ask no network for one.
- **The machine's `curl` fetches it**, as `git` does packages: by `https` alone, through each redirect too, and 256 MiB at most. It is kept in the same cache by its hash, so a second build needs no network, and is held to the hash again as it is read.
- **A package with `files` says `has_unsafe: true`**, as the code of a library can do all that [unsafe code](#unsafe-code) can, so the program that is built names it in `allow_unsafe`.
- **One file for an entry, as it lies there**, and nothing is unpacked.
  - Refused: archives, by which the compiler reads zip and tar, with their holes, before it has checked much.
- **`name` is one name of a file, and is that of one file beside the executable**, by the rule for the names in a repository. Two packages that give one name to two contents are an error that names both, and so is a file with the name of an executable or of what a debugger reads. Capitals alone make no other name. Where a command writes several executables to one folder, this holds for all of them together.
  - Cost: of two programs of a workspace that are built one after the other and have two contents for one name, the one that was built last has its own there. `run`, `test` and `bench` put back what theirs needs.
- **A target with no entry is no error**, as a library may be needed on one system alone. The program finds it missing as it loads it. `x86_64-linux-musl` takes no file of `x86_64-linux`, as a library made for glibc does not load there.
- **A file that lies there already with the same bytes is left alone**, as Windows writes over none that a program has open.

**Versions**

- **An entry names a package, a minimum version and the hash of its content.** The name is the one the package declares, or it is an error, so a folder or a pin takes the place of a package with nothing fetched, also of one whose repository is gone.
- **Of the versions a build's manifests ask of one package it uses the highest, never a newer one**, so the manifests alone say what is built and there is no lock file.
- **No version promises anything, of Hype, its library or any package.** A later one may break whatever an earlier one had, and its number says only which is the later. Hype is a hobby project and is changed as soon as a better way is found.
  - Refused: a version that only adds, as Go asks of [a module from `v1` on](https://go.dev/ref/mod#major-version-suffixes), by which a mistake stays; a break told by the number, as [SemVer](https://semver.org/) has it, one more rule for packages.
  - Cost: a package may be built with a later version of another than it was tried with, and break; a pin names the version that works.
- **A version is three numbers**, `1.4.0`, each of 32 bits with no zero before it.
  - Refused: `-beta` and `+build` as [SemVer](https://semver.org/#spec-item-9) has them, an order of their own to learn; what is not released is named by its commit.
- **An entry may name a commit in place of a tag**, `at: Commit("9f9f693...")`. It is a minimum too, compared by history: a build takes the commit or tag whose history holds all the others asked of that package, and fails where none does.
- **One tag is the version of every package in its repository**, and an entry's `folder` is the package's from the repository's root, the root itself where there is none.
  - Refused: a tag for each package, as [Go's](https://go.dev/ref/mod#vcs-version) `library/std/v1.4.0`, by which neighbours name each other twice, by folder and by version.

**Where a package comes from**

- **A git address or a folder: there is no registry, for good.** The hash refuses other content, and a pin replaces a package that is lost.
  - Refused: a service that gives out names and keeps copies, as SwiftPM's [registry](https://github.com/swiftlang/swift-evolution/blob/main/proposals/0292-package-registry-service.md).
  - Cost: a repository deleted breaks a build where no cache holds it, and two packages may claim one name.
- **When a package is missing, `hype` runs the machine's `git`**, checks the content against the entry's hash and keeps it in a cache of the user's, once. It uses the credentials already set up for `git` and refuses content that differs. The [C compiler](#implementation) requires local sources.
- **The hash covers the repository's `.hype` and `.hon` files, and every file of an [`assets/`](#files-that-become-data) that lies beside a manifest**, each one's path and SHA-256 in the order of the paths, as [Go's `h1:`](https://pkg.go.dev/golang.org/x/mod/sumdb/dirhash). The form's name stands first, `h2:`, so another can follow. A link and a submodule are no files, nor is one with a name in its path that starts with a `.`, and a name that some system does not hold, or takes for another's, is an error.
  - Refused: git's own ids, SHA-1 in most repositories; every file, by which a changed picture that no program can embed is another package.
  - Cost: a file in `assets/` that nothing embeds counts too, as a module that nothing names does.
- **A fetched package reaches its neighbours by `Path`**, in its own repository at the same commit, and a path that leaves the repository is an error. Where it says `Workspace`, the repository's `workspace.hon` is read for its `members` and its `dependencies`, never for its pins.
- **One name comes from one place in a build**: a repository's address as it is written, with a folder in it, or a local folder. Two are an error, whichever has the higher version, until a pin names one.
  - Refused: the higher version from either, by which who takes a name for another repository is built.
- **A local package takes the place of a fetched one of its name with no pin**, where what is built names its folder, by a `Path` of its own or through other folders, as Go's [main modules](https://go.dev/ref/mod#workspaces) do. A version it states below one asked for is an error, as the build would lack what somebody needs.
  - Refused: a pin for that too, by which work on a library beside a program that fetches it starts with one.
- **A pin replaces a package for the whole build** by an exact version, a commit or a folder. `pins` is a named tuple as `dependencies` is, a field's name a label alone. Pins are read only in the manifest of the package being built, never in a dependency's.
- **The newest version is found by a command alone, which writes it into the manifest.** `hype add` adds an entry, in a workspace's folder the workspace's; in a member's it is the member's own, or `Workspace` where the workspace has the package. `hype update` moves the entries in every manifest of the workspace.
  - An entry with a commit, and a pin, stay, which it says. A tag that is no version counts for nothing.
  - Both say which repository each package they write comes from, and grant nothing: they show [the lines](#unsafe-code) that do, and a person puts them in.

### Workspaces

```
Workspace(                      // workspace.hon, in the folder above the members
    members: (game: "game", audio: "engine/audio", pack: "tools/pack"),
    allow_unsafe: ["mona.sqlite"],
    dependencies: (
        sqlite: Git(url: "https://example.org/mona/sqlite", name: "mona.sqlite", at: Tag("v1.4.0"), hash: "h2:..."),
    ),
)
```

```
Package(                        // game/package.hon
    name: "mona.game",
    dependencies: (std: Compiler, sqlite: Workspace, audio: Workspace, json: Path("../../json")),
)
```

- **A workspace is a folder with a file `workspace.hon`**, a value as the manifest is, which names the packages kept together in it and what they share. Its fields are `members`, `dependencies`, `set_options`, `pins`, `allow_unsafe` and `allow_effects`, and no other.
- **`members` gives each package a name, and the others take it by that name**, as they do what stands in `dependencies`, which is left to what comes from elsewhere. The name is a label, as a dependency's is, and nothing of the package's own.
  - The folder is from the workspace's, with `/` between names. A name in both lists is an error, and so is a folder that is named twice.
  - A fetched package reaches its neighbours by these names too, and `set_options` takes a name of either list.
  - Refused: the last part of the package's name as the label, by which to find `audio` the manifest of each member is read, in a fetched repository too, and two members may share one.
- **Every package is listed.**
  - Refused: globs, which take in packages that are wrong on purpose, as a test's are.
- **A member takes what the workspace has of a name by `Workspace` in place of its entry**, as Cargo's `workspace = true`, so a version and its hash are written once. A path in the workspace's file starts at its own folder. A member that gives such a name, of a member or a dependency, an entry of its own is an error.
  - Refused: the member's entry before the workspace's, where one name means two things in one repository.
- **A package finds its workspace upwards**: the nearest `workspace.hon`, in its folder or one above, governs it if it lists it. A package not listed stands alone, and `Workspace` in its manifest is an error. A member that lies in a workspace nearer to it, or behind a link, is an error, as the package itself would find another workspace.
- **A folder may hold both files**, as a library with its examples beside it: the folder of that member is then `"."`.
- **The pins of a member are its workspace's, and so are its lists of what packages may do**: `pins`, `set_options`, `allow_unsafe` or `allow_effects` in its own manifest is an error. Versions are chosen over all members, whichever is built, as Go's [workspaces](https://go.dev/ref/mod#workspaces) do, so a member is the same alone and among the others.
- **A command given a workspace's folder takes every member**: `check`, `fmt`, `test` and `bench` all of them, `build` those with a `main`. `hype run` takes the one with a `main`, the package of the workspace's own folder before the others, and names them where there are several. In a folder with both files a command takes the workspace.
- **An executable goes to the workspace's `build`**, whichever folder a command names, and is the same bytes whether its package is built alone or with the others: one place to look in and to ignore, as Cargo's [`target`](https://doc.rust-lang.org/cargo/reference/workspaces.html). The program of a package's tests has the package's whole name there, `mona.app.test`. Two members with a program whose executables have one name are an error, where one of them alone is built too, and `executable` in a manifest gives one another.
- **An error names a file by its path from the folder the command was given**, the shortest that leads there, however many manifests lie between. A test in a workspace is named with its package, as `mona.audio/mixer: adds two`, and one summary counts all of them; a panic in such a run names its file so too, `mona.audio/src/mixer.hype`.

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

- **A package declares its options in its manifest, each with its default**: `true`, `false` or a number, whose type it has.
- **They are the package's module `options`, whose file is the manifest**: each is a `comptime` value that every package may read, `options.audio`, or `json.options.comments` of a dependency. A package that declares none has no such module, and one that does has no file `src/options.hype`.
- **What is built sets the options of the others, and no one else does**: a package that no workspace lists by the `set_options` of its own manifest, and a member by those of its workspace alone, for the whole build. In a dependency's manifest it is an error, and so are an option set twice and one that the package does not declare.
  - Refused: the union of what each user asks for, as [Cargo's](https://doc.rust-lang.org/cargo/reference/features.html#feature-unification), by which an option may only add, and what a package is hangs on who else is in the build.
  - Cost: a library cannot turn on what it needs of another: it says so to its users, or has that part under `@when(json.options.comments)`.
- **A workspace's setting holds wherever its package is in the build**, whether or not a member takes it, so a member is the same alone and among the others.
  - Cost: a workspace has one value of each, so tests with another are a package outside of it.
- **A pin sets none**, as it says where a package is: the options hold for what is pinned in its place.
- **No option is set on the command line**, so the manifests alone say what is built.
  - Refused: a flag as Cargo's `--features`, by which one source gives two programs.
- **A dependency is fetched and checked whatever the options are.**
  - Refused: a dependency under a condition, whose users could not be checked.

## Values and memory

### References

```
let p = &players[i]        // &Player, read
let q = &mut players[i]    // &mut Player, write
q.hp -= 10

fn length(v: &Vec2) -> f32
fn normalize(v: &mut Vec2)
fn store(p: Player)        // takes ownership

normalize(&mut a)
for p in &mut players { p.hp = 100 }

mut v = Vec.from(alloc, [1_i32, 2, 3])?
let first = &v[0]
v.push(4)?                 // error: v is borrowed by first
Out.print(first)
```

- **Without `&` it is a value, with `&` a reference.** A place has many `&` at a time, or one `&mut`.

### Ownership

```
@derive(Copy)
struct Vec2 { x: f32, y: f32 }

let n = count                    // copy: a number
let b = a.move()                 // move; a is no longer available
let c = b.clone()?               // copy that allocates; b stays
let r = &b                       // borrow
let d = b                        // error: Player is not copyable

players.push(c.move())?
let app = window.move().open()   // a method that takes its value
store(make_player())             // a value in no place needs no word
big_table.drop()                 // free memory before the end of the block

fn build(heap: Heap) -> Config {
    mut cfg = Config.new(heap)
    cfg                          // nor does a variable that a function ends in
}
```

Ownership and borrowing work as in Rust, a model that is proven and familiar to both people and agents. What differs is that moving and copying are written wherever a variable is given away by value: in assignments, arguments and struct fields.

- **A bare name is a copy, or the loan of a `&mut`.** Copied so are numbers, `bool`, characters, `&T` references, raw pointers, and tuples and arrays of those. A struct or an enum is where it implements `Copy`, which each of its fields has to: `@derive(Copy)` is short for `impl Copy for Vec2 { }`. A `&mut T` is never copied.
- **A place is given away only where `.move()` stands**, a variable or a field, to a method too: `b.move().open()`, and `b.open()` is an error that shows it. The place is unavailable afterwards, a copyable one's too. A chain has the word once at most, at its head and where that is a place, and a receiver that is copied takes none, `n.abs()`. A call of a closure by its name, `job()`, has no receiver and takes none.
  - Refused: no word on a receiver, as [Rust](https://doc.rust-lang.org/book/ch05-03-method-syntax.html) and [Swift](https://github.com/swiftlang/swift-evolution/blob/main/proposals/0377-parameter-ownership-modifiers.md), where `b.open()` reads as `b.len()` does; a dot of its own, `b.>open()`, a second way to say it; a copyable variable left usable after `.move()`, as in Rust, by which a word means two things and `@derive(Copy)` changes what it does.
- **It is not needed on a variable that a function ends in or returns**, `cfg`, and is in `Some(cfg.move())`, where it is an argument as any. On a value in no place, as a call's result, it is an error: `store(make())`. A field of a temporary is a place: `make().name.move()`.
- **`.drop()` destroys a value immediately.** The variable is unavailable afterwards, whatever its type: a number's too.
- **`move`, `drop` and `await` are keywords**, so nothing is named so, and `.move()` and `.drop()` are operations of the language that nothing overrides. `.clone()` is an ordinary method the type implements itself.
- **An element of an array or of a list is never moved out**, so each holds a value always: `replace(&mut slots[i], other)` of the library gives it for another in its place, and a container's own method, as `pop`, closes the gap. A copyable element is copied by its bare place, `let n = xs[0]`.
  - Refused: an element moved out as a field is, where which one is gone is known only as the program runs.
- **A bare name of a `&mut T` lends it**: `normalize(v)` passes `v` on, and `v` is usable again once what it was lent to is done with it. Where a `&T` is expected it is lent as shared, and so is a `&mut T` that is no name, as a call's result. `v.move()` gives it away.
  - Refused: `&mut *w` at each pass, noise on the commonest call of code that works through a `&mut`.
- **A temporary value lives to the end of the statement it is written in.** Some end elsewhere:
  - in the head of a `for`, a `match` or a `with`, it lives as long as what follows it, and what `is` tests as long as what it binds;
  - in the last expression of a block or of an arm, it ends before the `defer` calls and the variables of that block or arm;
  - any other of a condition ends before the branch or the loop's body runs, and one on a side of `&&` or `||` before the next side does, as in Rust: a lock taken to ask is not held by what the answer leads to.
- **`let r = &make()` is an error**: the value is bound first.
  - Refused: Rust's [extension](https://doc.rust-lang.org/reference/destructors.html#temporary-lifetime-extension) to the block, a list of cases by syntax, none of which can be taken back.

### Lifetimes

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

fn set_input(self: &mut Parser, s: &Str) { self.input = s }    // error
fn with_input(s: &Str) -> Parser                               // allowed: the result depends on s
```

A lifetime has no name. The compiler infers what a result depends on, and `from` after its type says otherwise.

**What a result depends on**

- **A function's result depends on its one parameter that holds a reference, and where several do, `from` says which**: with none it is an error that shows each. An operation of an effect goes by its parameters but `self`, and a `fn` type by the same rule: `&fn(a: &A, b: &B) -> &C from (a, b)`. As in [Rust](https://doc.rust-lang.org/reference/lifetime-elision.html).
  - Refused: all of them, which holds a caller to what the body never gives back, with nothing in the text to show it; what the body gives back, by which an edit of a body fails a caller.
- **A method's result depends on `self`**, whatever its struct holds and whatever trait the method is of, as in [Rust](https://doc.rust-lang.org/reference/lifetime-elision.html). One that takes `self` by value gives what `self` refers to.
  - Refused: a struct of `&` references alone that lends what it refers to with no word, by which a private field added to a struct, or a method moved into a trait, changes what a caller holds.
- **What may refer to something by the type as it is written counts**: a struct with a reference given by value as a `&` does, and a `&fn` or a `Box<dyn Shape>`, as each lends what it hides. A `T` alone does not: it may be a reference, but no body can tell, and one that gives back what it holds is an error that names it.
  - This is settled where the function, the `fn` type or the operation is declared, and is the same whatever is put in for a `T`. An impl whose trait writes `T` for a result needs no word for the `&A` it puts in.
  - Refused: `T` counted, a word on each generic function that takes a value beside a reference.
- **A signature that hides a reference, or holds more than its body gives back, needs no word and has no warning**: `fn new(text: &Str) -> Parser` is held to `text`, and a wide one leaves the body free to change.

**`from`**

- **`-> &V from map` names the parameters the result depends on, and no other does**: `map.get(key)` leaves `key` free. One name stands alone and several in parentheses, `from (a, b)`, as [Mojo](https://mojolang.org/docs/manual/values/lifetimes) lists them in `ref[a, b]`. `from` is a word there alone, so `i32.from(x)` stays a call.
  - A reference it names is borrowed itself, and a parameter by value gives what it refers to, a `T` too, which may be a reference: `fn named<T: Named>(of: T) -> &Str from of { of.move().into_name() }`.
  - A body that gives back anything else is an error, and so is a `from` that says what the rules above do, as a second way to write one thing.
  - Refused: lifetime names, as Rust's, where the parameter has a name already.
- **A method of a trait has its `from` in the impl too**, and an operation of an effect names any parameter but `self`. A `fn` type gives a name to each parameter `from` names and to no other, `&fn(map: &Map, &Str) -> &V from map`: a function or a closure whose result depends on less is taken as one, one `from static` too.
- **`from Fs` names the implementation the caller passes for an effect**, among the parameters or alone, in a function that uses it and in a `fn` type: `fn open{Fs}(path: &Str) -> File from Fs`. What it returns lives no longer than the `with` that put the implementation in force.
  - Refused: an effect counted among the parameters with no word, by which a `&Str` returned by a function that prints is held to its `Out`.
- **`from static` says that the result refers to nothing the caller lent**, and lives as long as the program: a literal, a `comptime` text, a text of the environment. As Rust's `'static` and [Mojo's `ImmStaticOrigin`](https://mojolang.org/docs/manual/values/lifetimes).
  - `fn name(self: &Self) -> &Str from static` of a trait leaves the value free while its name is used, and a type that keeps its name in a field cannot implement it: the trait's author chooses.
  - It stands alone, as a result that depends on `a` may be a constant already, and only where something else could be meant. It is `from`'s and no part of a type, so `&Str` stays one type. `static` is a keyword, as a parameter of that name could not be told from it.
  - Refused: `&static Str`, a second type of reference that a field and a type argument could state too, with a conversion between the two in every generic call.
- **`from inner(self)` names what `self` refers to instead, and `inner(p)` what any parameter given as a reference does**, by its references and in the values of its type arguments, and the borrow of `self` ends with the call. `fn word(self: &mut Self) -> &Str from inner(self)` gives a second word while the first is held, and so does `fn skip_word(p: &mut Parser) -> &Str from inner(p)`, written outside the parser's module.
  - It never names a field that `self` owns, or what it reaches through a `&mut`. The impl of a trait's method states it as the trait does. `inner` is a word there alone.
  - It is an error of a parameter by value, whose name says the same, of one that holds no reference, beside its own name, and of an effect, which is no parameter.
  - Refused: a lifetime for each type argument apart, which no word of the signature tells from the struct's own.
- **A `&` to a `comptime` value, or to a constant in place, refers to nothing lent**, where its type is `Copy`: [data known at compile time](#data-known-at-compile-time) lives as long as the program, so `fn weekend() -> &[Day] { &[.Sat, .Sun] }` has nothing to be `from`.

**What a function stores**

```
fn keep(names: &mut Vec<&Str>, text: &Str) { names.push(text) }    // error: no signature shows it

let text = read_name()
run(|| names.push(&text))                  // allowed: held to the function it is written in
```

- **A function cannot store one reference parameter in what another parameter reaches**: no signature could show it, as `from` speaks of the result alone. It returns a new value instead.
  - Refused: relations inferred from the body, which a signature then does not show.
- **A closure may, as it has no signature of its own**: `run(|| names.push(text))` and `lock(|names| names.push(text))` are held to the function they are written in, by what their bodies store, as in [Rust](https://rustc-dev-guide.rust-lang.org/borrow-check/region-inference/closure-constraints.html). So `text` outlives `names` there, or that function is the one in error. What a `fn` writes with a `&` ends with the call, and is stored nowhere.
  - Refused: a closure held to its `fn` type alone, by which a list of references behind a `Mutex` is never added to.
- **Nor does a result give a way to store one**: where a caller could write through the result into what a borrowed parameter holds, as `fn first(self: &mut Self) -> &mut &Str` of a `struct Names { first: &Str }` gives, the function is an error, as its signature does not say that the two lifetimes are one. A parameter given by value has no such limit: `fn more(words: Vec<&Str>) -> Vec<&Str>` gives back what it was given, and the two are one. In Rust the signature says it, `&'a mut &'b str`, or the body is refused.
- **A generic function that is lent a `&T` alone keeps no `T` hidden in what another parameter reaches**: that is an error in its body, so `shape.draw(canvas)` holds nothing to the canvas. One that is given a `T`, or a `&mut T`, may keep it, and its caller holds the two together: after `add(&mut shapes, view)`, `shapes` does not outlive what `view` refers to.

**What a type holds**

- **A struct with references has one shared lifetime for all those its declaration writes**, and a `dyn` or a `fn` one for all that the value or the closure it hides refers to: `Box<dyn Shape>` made of a `View` does not outlive what the `View` refers to.
- **A type parameter's argument keeps its own lifetimes**: `v.pop()` of a `Vec<&T>` gives what `v` held, which outlives `v`, and `v.push(x)` holds `x` to what `v` may hold.
- **A type with a field of a `&T` holds only a `T` that outlives it**, whatever its fields are at the time: a `Linked<&i64>` of `struct Linked<T> { link: Option<&T>, held: T }` does not outlive what its `held` refers to, also where `link` is `None`. So a function given one may go by it with nothing written, also where it does not know the `T`, as in [Rust](https://rust-lang.github.io/rfcs/2093-infer-outlives.html).
- **An associated type has those of the type that implements the trait and of the trait's arguments**: what `next` gives of an `Iter<T>` depends on what the `Iter` refers to, not on the borrow `next` takes.
  - Where a bound of it holds it to one of those, as `type Out: Put<T>` does, a call by an `impl` whose header writes several takes them for one.
  - Where the header of the `impl` writes no reference, one that the type writes is to the program's constant data: with `type Item = &Str` in an `impl Iterator for Digits`, an `I.Item` handed to a function is a literal or a constant's, as Rust asks for a [`&'static str`](https://doc.rust-lang.org/reference/lifetime-elision.html#const-and-static-elision) to be written there.
- **A type parameter that no field uses is exact**: an `Id<&A>` of `struct Id<T> { index: u32 }` is taken for an `Id<&B>` only where the two lifetimes are one, with nothing to write. No field says how the type uses its `T`, and exact is the one answer right for each, as [Rust's RFC 738](https://rust-lang.github.io/rfcs/0738-variance.html) has it. So is a `T` that a trait alone takes, in a `dyn Put<T>`.
  - Refused: one that may be taken to live shorter, by which a struct that keeps its `T` behind a `*mut u8` keeps what ended; an error and a field to say it, as Rust's [`PhantomData`](https://doc.rust-lang.org/nomicon/phantom-data.html), whose argument is a riddle and which each value sets.
- **So is one that a bound of its type names**: of `struct Late<T: Copy, P: Put<T>> { from: T, sink: P }`, the bound holds for the lifetimes a value is made with, and the value keeps them wherever it is moved, as its destructor goes by the bound.
  - Refused: a bound that holds only where the value is made, as in Rust, by which a shorter reference is put in `from` later and stored where a longer one stood.
- **`@exact` before a type parameter says the same of one that a field does use**, `struct State<@exact T> { value: T, waiters: Waiters<Erased> }`, for a type whose fields hide, behind a pointer to bytes, what takes or gives a `T`, as these waiters do closures given a `&mut T`. It is an error where the fields say so already: a `T` behind a `*mut` or a `&mut`, one that a `fn` takes, one that a bound names, one that no field uses.
  - Refused: a word for each variance, as Kotlin's [`in` and `out`](https://kotlinlang.org/docs/generics.html#declaration-site-variance), where the fields tell the rest.
  - Cost: a type that hides a `T` so and has no `@exact` is wrong, and nothing says so.

**Traits and bounds**

- **An impl's function is held to the trait's own signature**, as a caller goes by that, and as in [Rust](https://doc.rust-lang.org/reference/items/implementations.html#trait-implementations), where the impl's reference is one lifetime of its header.
  - What it gives: of `trait Pick<T> { fn pick(self: &Self, a: T, b: T) -> T }`, the `&Str` that `impl Pick<&Str> for First` gives comes from `a` or `b` and never from `self`, with no `from` to write.
  - What it stores: of `trait Sink<T> { fn put(self: &mut Self, x: T) }`, an `impl<T: Shape> Sink<T> for Shelf` may not keep `x` in a `Box<dyn Shape>` of the `Shelf`, as `Sink` does not say that `self` keeps it.
- **What a method of a trait takes out of a `T`**, by `from inner(self)` or by a `self` given by value, goes nowhere but into a result that depends on a parameter with a `T` in it, or behind a `dyn` or a `fn`: a function's signature shows a caller no other way. So an impl never gives it back as an associated type or for a parameter of its trait.
- **A type parameter that an impl's header has twice is one type, lifetimes included**, wherever a call goes by the impl: by `impl<X> Put<X> for Slot<X>`, `slot.put(&x)` holds `x` to what `slot` refers to, through a bound `P: Put<T>`, a `&mut dyn` and an effect too. As in [Rust](https://rustc-dev-guide.rust-lang.org/variance.html), where a trait's arguments are invariant.
  - Cost: a key that is a reference and lives shorter than those of a `Map<&Str, V>` is given as `map.get(word)`, not as `map.get(&word)`.
- **A reference that a bound writes stands for any**: a function with `P: Put<&u8>` may put a reference to its own local, so a `Slot<&u8>`, which keeps one lifetime, is refused for `P`, and a type that keeps none is taken. As Rust's [`for<'a>`](https://doc.rust-lang.org/reference/trait-bounds.html#higher-ranked-trait-bounds), which is the one meaning here, with no word.
  - So does one that a trait writes of a trait it builds on: with `trait Numbers: Put<&u8>`, a `Slot<&u8>` is refused for a `P: Numbers`, and as a `dyn Numbers`.
  - And so does one in a bound of an associated type, `type Out: Put<&u8>`: an `impl` that gives `type Out = Slot<&u8>` is an error at that line, whatever calls go by it.
  - Refused: one lifetime of the caller's, which the body could give no reference of its own.
- **A reference written in the arguments of a `dyn`'s trait is one lifetime, as in a struct's**: a function given a `sink: &mut dyn Put<&u8>` puts in it no reference to a local of its own, as what the `dyn` hides may be a `Slot<&u8>`, which keeps it, and the `dyn` is made of a `Slot` only where the two lifetimes are one. As in [Rust](https://doc.rust-lang.org/reference/lifetime-elision.html), whose `dyn Put<&u8>` is so. A `&mut fn(&u8)` takes any.
  - Refused: any reference, as in a bound, by which `dyn Put<T>` of `T = &u8` and `dyn Put<&u8>` as written are two types.

**Closures**

- **The result of a closure that is a type parameter holds nothing that a call lends it by a written `&`**: for `f: &fn(&A) -> B`, `|x| x` is an error. As in Rust, where such a lifetime [stands outside the closure's type](https://github.com/rust-lang/rust/issues/34162).
  - It may hold what the closure captures by reference, and what it is given for a type parameter: for `f: fn(A) -> B`, `|x| x` gives a `B` that is an `A`, as in `items.first().map(|item| item.name)`.
  - A closure that gives back what it is lent is a `&fn(&A) -> &B`: of `B = &i64`, the first is another type than a `&fn(&A) -> &i64` as written, and neither is taken for the other.
  - Refused: the result taken as lent by the argument, where a function that lends a closure a value of its own could give back no result.
  - Cost: a sort by a key borrowed from the item is refused.
- **What a `fn` takes for a type parameter it may keep, and what it takes by a written `&` it may not**: a `Box<fn(T)>` of `T = &i64` may hold a closure that stores its argument, so each call gives it a reference that outlives the box, and a `fn(&i64)` takes one that ends with the call. The second is taken where the first is, and never the first for the second. As in Rust, where a `dyn Fn(T)` is [invariant](https://doc.rust-lang.org/reference/subtyping.html#variance) in `T` and a `dyn Fn(&i64)` is [for any lifetime](https://doc.rust-lang.org/nomicon/hrtb.html).
  - Refused: every `&` of a parameter one that ends with the call, by which a closure that stores a `T` keeps what ended.

## Types

### Structs and methods

```
struct Player { name: String, hp: i32 }

let p = Player(name: name.move(), hp: 100)               // each field once, in any order
let hp = 50_i32
let q = Player(name: other.move(), hp:)                  // short for `hp: hp`

impl Player {
    pub comptime HP_MAX = 100_i32                        // Player.HP_MAX, and Self.HP_MAX in here

    fn new(heap: Heap, name: &Str) -> Player { ... }     // no self: Player.new(...)
    fn name(self: &Self) -> &Str { &self.name }
    fn heal(self: &mut Self, amount: i32) { self.hp += amount }
    fn retire(self: Self) { ... }                        // takes the value
}

impl<T, A: Alloc> Vec<T, A> {                            // the block declares its type parameters, once
    fn first(self: &Self) -> &T { ... }
}

impl Shape for Circle {                                  // a trait's
    fn area(self: &Self) -> f32 { 3.14 * self.r * self.r }
}

struct Command { program: &Str, folder: Option<&Str> = None }
let c = Command(program:)                                // `folder` has its default
```

**Values and patterns**

- **A struct's fields are always named**: there is no `struct Meters(f32)` and no positional form. A value is the type's name before a named tuple. A struct cannot hold itself by value, directly or through the fields of other structs.
- **`hp:` is short for `hp: hp`**, in a value and in a pattern, of a struct, a variant or a tuple, as in [Gleam](https://gleam.run/news/supercharged-labels/), and in a pattern `mut hp:` is short for `hp: mut hp`. A value and its pattern are then one text.
  - Refused: `Player(name, hp)` for both, where a value reads as a call.

**Methods**

- **A type's methods are written in the module that declares it**, in `impl` blocks with no trait, for a struct or an enum. A built-in type takes a method through a trait alone, `impl Double for i32`; the methods the built-in types have are the library's, in blocks marked `@lang`, which are an error outside of `hype.core`. A tuple takes none. An `impl` block holds no `extern` function.
  - Refused: any module of the package, as in Rust and Go, where no one file shows what a type does; any package, as Swift's extensions, where two add one name and [no program can have both](https://doc.rust-lang.org/error_codes/E0390.html).
- **A method is a function of its type**, whose `self` has its type written as any parameter: `p.heal(5)` is short for `Player.heal(&mut p, 5)`, which may be written too.
- **An `impl` block of functions may be for some arguments of its type alone**: `impl Grid<u8> { ... }`, `impl<T> Matrix<T, 3, 3> { ... }`, `impl<T> Pair<T, T> { ... }`. Each parameter of the block stands in its header, or nothing says what it is, as in [Rust](https://doc.rust-lang.org/error_codes/E0207.html).
  - A name is declared once for the type, whatever the headers: the function is found by its name, and the value is then held to the header as an argument is to a parameter's type. So `Grid(cell: 1).sum()` makes the `1` a `u8`, and a `Grid<i32>` there is an error that shows the header.
  - Refused: a name for each header, as in Rust, by which two headers that overlap have to be found.
- **A `comptime` binding in an `impl` block of functions is named after its type**, and an effect's likewise. It is all that a module's is, `&Player.TABLE` and an argument of a type among it, but no name for a type. As in [Rust](https://doc.rust-lang.org/reference/items/associated-items.html#associated-constants) and [Swift](https://docs.swift.org/swift-book/documentation/the-swift-programming-language/properties/)'s `static let`. Its name is that of no function and no variant of the type, nor one that `Self.fields` and its like read.
  - Refused: one in a trait, for each impl to state, until a program needs it, as a trait's function with no `self` does it.
- **In a block with parameters it is computed for each list of arguments the program uses**, `Grid<T>.CELLS`, and its body is checked once, as a function's is; one that asks what a parameter is, `T.name`, is checked for each and states its type. It is then no argument of a type, `Array<T, Self.CELLS>`, until a program needs it: whether two such types are one would have to be told before either is computed, which [Rust](https://doc.rust-lang.org/reference/items/generics.html#const-generics) refuses too.

**Defaults**

- **A struct's field may have a default, a value known at compile time.** A pattern for any struct of another package ends in `..`, so a struct that gains a field with a default breaks no other package. As [Zig](https://ziglang.org/documentation/0.17.1/#Default-Field-Values) has, and [Rust plans](https://github.com/rust-lang/rfcs/blob/master/text/3681-default-field-values.md).
  - Refused: every field set always, by which a struct whose fields are all exported breaks whoever builds it with each one it gains; the `..` asked for only where a struct has a default, as its first one then breaks the patterns before it.
  - Cost: a field left out by mistake is no error where it has a default, and another package is not told of one added.
- **A default is a `comptime` value of the field's type**, each value of the struct with its own: two that leave out a `Mutex<i32> = Mutex.new(4)` share nothing. It sees the names of the struct's module, `Self` and the struct's parameters, and no other field. It is computed where it is declared, used or not, so its author is told of a wrong one, and in a struct with parameters for each list of arguments a value leaves it out with.
  - Refused: an expression computed at each value, as [Kotlin's](https://kotlinlang.org/docs/functions.html), by which a value runs code that nobody sees in it.
- **A default gives no right and no type**: a struct is built only where each of its fields is seen, so a private one with a default is an error to leave out elsewhere, which Rust [leaves open](https://github.com/rust-lang/rfcs/blob/master/text/3681-default-field-values.md#privacy-building-structs-with-private-defaulted-fields), and `G(n: 1)` of `struct G<T> { first: Option<T> = None, n: i32 }` states its `T` as any call does. Fields that hold to each other, as a least and a most, should have none, as [Zig warns](https://ziglang.org/documentation/0.17.1/#Faulty-Default-Field-Values): nothing checks it.
- **A variant's field has no default**, until a program needs one, and neither has a field of a struct whose fields a `comptime` block writes.
- **A function's parameter has no default**, so a call shows every argument, and a function with many options takes a struct of them, as [Google's guide for Go](https://google.github.io/styleguide/go/best-practices.html) has it.
  - Refused: a default as in [Kotlin](https://kotlinlang.org/docs/functions.html), a second way to pass options, by which a call hides one.
  - Cost: a comment above an `assert` says why, and an `if` with a `panic` prints more values.

### Enums

```
enum Shape {
    Circle(r: f32),
    Rect(w: f32, h: f32),
    Empty,
}

let shape = Shape.Circle(2.0)

let area = match shape {
    .Circle(r) => 3.14 * r * r,             // its one field, with no name
    .Rect(w:, h:) => w * h,
    .Empty => 0.0,
}

fn grow(shape: &mut Shape) {
    match shape {                           // behind a `&mut`: `r`, `w` and `h` are `&mut f32`
        .Circle(r) => *r += 1.0,
        .Rect(w:, h:) => *w *= 2.0,
        .Empty => (),
    }
}

if world.find(id) is Some(p) && p.hp > 0 { ... }          // a test that binds
match a, b { .Int(x), .Int(y) => x == y, _, _ => false }  // two values at once
```

```text
let .Trait(at) = parent else { return None }              // `at` holds from here on
open(path, .Read)                                         // the parameter says which enum
```

**Variants**

- **A variant is declared in parentheses**, `Circle(r: f32)`, as it is built and matched, and as Swift [declares a case](https://docs.swift.org/swift-book/documentation/the-swift-programming-language/enumerations/). A struct keeps its braces, as an item with members.
  - Refused: braces for both, two shapes for each variant.
- **Its fields are always named**: there is no `Circle(f32)`. One with none has no parentheses, `Empty`, where it is declared, built and matched.
- **A variant of one field is written without its name**, `Shape.Circle(2.0)`, in a value and in a pattern, and in no other way, so `Some(x)`, `Ok(x)` and `Err(e)` are no exception. A `comptime for` in its value names the fields still, as how many there are is not known where it is written.
  - Refused: structs too, which are read by their fields' names.
- **A variant is named by `.Circle` where the place states its enum, in a pattern and in a value**, and by `Shape.Circle` anywhere: `kind == .Comma`, `open(path, .Read)`, `fail .NotFound`. As [Swift](https://docs.swift.org/swift-book/documentation/the-swift-programming-language/enumerations/) and [Zig](https://ziglang.org/documentation/master/#Enum-Literals).
  - A value's place states it where its type is written, and of `==` by the left side; `fail` goes by the error of the function, and by no `From`, so in a test and a `comptime` value, which [state none](#errors), it names the enum. `let k = .Comma` is an error, as nothing says [its type](#bindings).
  - No statement starts with one, as a line that starts with `.` continues the one before, so a block that ends in a variant alone names its enum.
  - `hype fmt` leaves either as written, as shortening one may leave a `use` that nothing reads.
- **An enum has a variant at least.** `Never` is the type with no value, and `struct Tag { }` a type that only tells two others apart, as in `Id<Tag>`.

**`match`**

- **It covers every variant, or is an error**, and so is an arm that no value reaches, as a `_` after every variant. Arms are separated by commas. The second is no warning, as in Zig: a `_` that runs for no value would take a variant added later without a word.
- **An arm may have a guard**, `Some(n) if n > 0 => ...`, after its patterns and on the line of the last. Such an arm does not count toward covering every case, as in Rust and [Kotlin](https://kotlinlang.org/docs/control-flow.html#guard-conditions-in-when-expressions).
  - Refused: `is` with `&&` alone, where a `match` with one arm under a condition writes its fallback twice.
- **A guard reads what its arm binds and takes or changes none of it**, and what is matched stays as it is until the guard is answered, as in [Rust](https://doc.rust-lang.org/reference/expressions/match-expr.html#match-guards). Nor does it change a reference that what is matched is reached through: of `match r.kind`, a guard assigns neither `r.kind` nor `r`, and it may change another field of `*r`.
  - It is a condition as an `if`'s: what an `is` in it binds holds in the arm. It is asked once, of the first side of an `|` that matches, as [Python's](https://peps.python.org/pep-0634/#guards).
  - Refused: asking again for each further side that matches, as Rust, by which an effect in a guard may happen twice.
- **Several values are matched with a pattern for each in every arm**, as Gleam's [multiple subjects](https://tour.gleam.run/flow-control/multiple-subjects/). They are evaluated in order, and one written later may not change one before it, nor a reference that one is reached through. An `|` is of one value's pattern.
  - Refused: a tuple made to be matched, whose names nobody reads; an `|` between whole rows, as Gleam's, where a comma binds tighter than in a pattern.
- **`@non_exhaustive` marks an `export enum` that may gain variants**: a `match` or a `let` in another package covers those by `_`, which is no arm that nothing reaches, and its own package names every variant. As Rust's [attribute](https://doc.rust-lang.org/reference/attributes/type_system.html#the-non_exhaustive-attribute) and Swift's [`@nonexhaustive`](https://github.com/swiftlang/swift-evolution/blob/main/proposals/0487-extensible-enums.md). A `comptime for` over the variants covers them all, as it is unrolled where the enum is known.
  - Refused: every `export enum` so, where callers lose the check on most; none so, by which each new `IoError` breaks every `match` on one.

**Patterns**

- **A pattern binds fields by name, as a tuple's does**: `w:` binds `w`, `w: wide` binds `wide`. A name it binds starts with no capital letter, so `Red =>`, which would take every value, is told from the variant `.Red`; a `let` of one name alone may. In a name's place may stand:
  - `_`, which matches anything;
  - a number, `bool`, character or string literal, and no range, until somebody needs one;
  - a pattern inside a pattern, `Some(.Circle(r))`;
  - `A | B`, whose sides bind the same names.
- **`..` at the end of a struct's, a variant's or a tuple's pattern stands for the fields it leaves out**, whatever their number, as in Rust. Each other field is named once. It stands for no field private to another module, so what a module keeps to itself is not left out unseen.
- **A name in a pattern is a new one, so it cannot be that of a constant seen there**, a `comptime` binding of a value or a value parameter: `Some(LIMIT)` is an error that shows where `LIMIT` is declared, and `Some(n) if n == LIMIT` or `x is Some(n) && n == LIMIT` compares with it. A `let` or a parameter that is a name alone declares it, and may hide one.
  - Refused: the constant's value matched, as in [Rust](https://doc.rust-lang.org/reference/patterns.html#identifier-patterns), where an import added changes what a pattern means.
  - Cost: an arm that tests a constant has a guard, and does not count toward covering every case.
- **A pattern reads the value it matches and copies the parts it binds.** A part that is not copied is taken from a value given with `.move()`, `match msg.move() { ... }`, and what the pattern does not bind of that value ends where the arm begins.
- **Matched against a reference it binds references**: against a `&T` each name is a `&` to its part, against a `&mut T` a `&mut`, and past a `&` on the way every name is a `&`. `match *m` copies and `match m.move()` takes, so what is matched says what is bound. As Rust's [binding modes](https://rust-lang.github.io/rfcs/2005-match-ergonomics.html).
  - It holds wherever a pattern stands, inside another one too. A name alone is the reference itself, and a literal is compared with what the reference refers to. `mut` on a name there is an error, as in Rust's [2024 edition](https://doc.rust-lang.org/edition-guide/rust-2024/match-ergonomics.html).
  - Refused: parts copied where they can be and lent where not, by which a `Copy` added to a type changes what a name elsewhere is.
- **A pattern in a `let` that may not match has an `else`, which leaves**, and what it binds holds from there on. The `else` reads none of those names, and what the value is made with ends before it runs. A pattern that matches every value has none. `Some` and `Ok` stand in no such `let`, as [`else` and `catch`](#errors) open them. As Rust's [`let` with `else`](https://doc.rust-lang.org/reference/statements.html#let-statements).
  - Refused: a `match` whose other arm only leaves, by which the rest of a function stands in the first.

**`is`**

- **`x is pattern` is a `bool`, and what the pattern binds holds after an `&&` and in what an `if` or a `while` guards.** It binds as a comparison does, above `&&` and below `|`, so `x is A | B` is one test, and takes what it tests as a `match` does. Any pattern may stand there, but for one that every value matches. As C#'s [`is`](https://learn.microsoft.com/en-us/dotnet/csharp/language-reference/operators/is) and Rust's [let chains](https://doc.rust-lang.org/edition-guide/rust-2024/let-chains.html).
  - Refused: `if let p = find(id)`, which tests for one variant and says nothing of it.
- **A name that `is` binds where nothing can read it**, under `!` or `||` or last in a value, is an error, and `_` or `..` stands there.
  - Refused: a name that holds after an `if` that returns, as C#'s, which a reader has to work out from the branches.
- **What `is` tests ends with what it binds**: after the branch where the test holds, and before the `else` where it does not, as Rust's [2024 edition](https://doc.rust-lang.org/edition-guide/rust-2024/temporary-if-let-scope.html) has it. A must-close value ends where the test does not hold if no variant left holds one.
- **`==` compares a value where its type has `Eq`**, a variant with no field too, and `is` opens one or names several. The compiler takes `os is Os.Linux` as well.
- **Which variant an `Option` or a `Result` is, `is` asks as of any enum**: `x is Some(_)`, `x is None`, `r is Ok(_)`, `r is Err(_)`, and what is tested is whole after it. A must-close value is given to a test as to a `match`, `file.move() is Some(f)`, and `(&file) is None` looks at one.
  - Refused: `is_some()` and the like beside it, as in [Rust](https://doc.rust-lang.org/std/option/enum.Option.html#method.is_some), a second spelling for two enums alone.

### Tuples

```
fn range(xs: &[i32]) -> (min: i32, max: i32)

let r = range(&xs)
Out.print(r.min)
let size = (w: 800_i32, h: 600_i32)

let (min:, max:) = range(&xs)            // by name, in any order
let (min: lo, max: hi) = range(&xs)      // under different names
for (key:, value:) in &scores { ... }
```

- **A tuple is a struct without a name, and its fields are always named**: there is no access by index (`.0`). The empty `()` means "no value".
- **Two tuples are the same type if their names and types match, in any order**: `(h: 600, w: 800)` is a `(w: i32, h: i32)`.
- **What its fields do in turn goes by their names**, as two tuples of one type may be written in two orders: `(z: 1, a: 2)` evaluates `1` first, as it is written, and `a` is destroyed and reflected before `z`. The fields of a struct go in the order declared.
- **A tuple with fields takes no methods and no traits**: use a struct for that, as in [Swift](https://github.com/swiftlang/swift-evolution/blob/main/proposals/0283-tuples-are-equatable-comparable-hashable.md). `()` has no methods of its own, and may have a trait.

### Traits

```
trait Shape {
    type Mark: Show                                          // each impl states it, held to the bound
    fn area(self: &Self) -> f32
    fn is_big(self: &Self) -> bool { self.area() > 100.0 }   // a default body
}

fn total<T: Shape>(xs: &[T]) -> f32                          // compiled for each T
fn draw(shape: &dyn Shape<Mark = i32>)                       // compiled once, through a table
fn sum<I: Iterator<Item = i32>>(it: &mut I) -> i32           // a bound states an associated type

impl Mul<Vec2> for f32 { ... }                               // `2.0 * v`, in Vec2's module
```

As in Rust, without the complex parts. Included are methods, default implementations, bounds on parameters, associated types, operator overloading and `dyn`. Not included are specialization, generic associated types and `impl Trait` in arguments.

**Impls**

- **An impl of a trait is written in the module that declares the trait, or the type it is for, or a type given to the trait**: `impl Mul<Vec2> for f32` stands in `Vec2`'s module. Such a type is written itself, with no bare type parameter before it, and a `&T` stands for its `T`. An effect's impl is placed the same way.
  - Refused: anywhere in either package, [Rust's own width](https://doc.rust-lang.org/reference/items/implementations.html#orphan-rules), where an impl is found by a search of two packages.
- **No two impls of one trait fit one type, by their headers and their bounds**: `impl<T: Tame> Loud for T` and `impl Loud for Lion` stand side by side where `Lion` is not `Tame`, and a `Lion` has the second. So a trait can be given to every type of a kind and by hand to others, in any package.
  - A bound tells two apart only where no package but these can come to meet it, as [Rust](https://rustc-dev-guide.rust-lang.org/coherence.html) has it. Where another one can, by an impl of `Tame` for `Lion` in the package of `Tame`, the two are an error that says so, or a new version of a dependency would break the program.
  - A trait marked `@sealed` is given to types by its own package alone, so a bound by it tells apart whatever it has given it to. `Part` of `core`, what a `Simd` is of, is one, as are the [traits of the numbers](#numbers): a type of a program is no part, and an impl that says so is an error where it is written.
  - So `impl<T: Number> Show for T` is for the numbers alone. Any other type has no method by it, and lacks `Show` and not `Number`: an impl of `Show` is what its program can write.
  - What a bound states of an associated type tells none apart: `Iterator<Item = i32>` and `Iterator<Item = u8>` are one bound here.
  - Refused: the headers alone, by which one impl for every type is the last of its trait; the more special of two that do overlap, as Rust's [unstable](https://rust-lang.github.io/rfcs/1210-impl-specialization.html) specialization, where what a generic function calls depends on what it does not see.
- **The header of an `impl` names no associated type, and neither does a bound**: `impl<I: Iterator> Holds<I.Item> for Held<I>` and `fn put<I: Iterator, T: Put<I.Item>>` are errors, as the bounds that give one are read after them. An argument left out there is written where its default is one: `Peek<I>`, of a `struct Peek<I: Iterator, V = I.Item>`.
- **Nor do they name a `comptime` value**: `impl Show for Grid<u8, WIDE>` is an error that asks for the number, as to compute one may call what an impl holds.
  - Refused: the value computed as the header is read, as Rust does, where one that calls a function of a trait waits on the impls it is there to find.

**Which method a call names**

- **A method is looked for in its type's own `impl` blocks and in the traits the file declares or names with `use` that the type implements**. A type parameter has the methods of its bounds, and where these have none of the name, that of an impl for every type: `fn f<T: Tame>(t: &T)` may call `t.loud()`. Two traits that give one name are an error: `Eq.eq(&a, &b)` names the trait, and `T.eq(&a, &b)` or `Point.eq(&a, &b)` the type.
- **A call that a method of the type itself and one of a trait both fit is an error**, where the module has both in scope: `Point.score(&p)` names the first and `Count.score(&p)` the second. One private to another module does not fit, and a call on a type parameter goes by its bounds.
  - Refused: the type's own first, as in Rust, [Kotlin](https://kotlinlang.org/docs/extensions.html) and [C#](https://learn.microsoft.com/en-us/dotnet/csharp/programming-guide/classes-and-structs/extension-methods), by which a method added to a dependency takes over a call without a word.
  - Cost: such an addition may stop a program that uses the package until its call names one.

**Bounds**

- **A parameter takes several traits joined by `+`**, `T: Eq + Show`, and a trait bounds `Self` the same way: `trait Ord: Eq` is implemented only for a type that implements `Eq`, and may use what `Eq` declares.
- **A struct or an enum bounds its parameters as a function does, and each signature, `impl` and field that names it states the bound too**: `struct Peek<I: Iterator> { iter: I, held: Option<I.Item> }` holds what `I` gives, and `fn first<I>(p: &Peek<I>)` is an error at `Peek<I>`, as [in Rust](https://doc.rust-lang.org/reference/items/generics.html).
  - A bound that only a method needs belongs to its `impl`, as Rust's [guidelines](https://rust-lang.github.io/api-guidelines/future-proofing.html#data-structures-do-not-duplicate-derived-trait-bounds-c-struct-bounds) advise. What a `comptime for` gives a member is held to the bound in each type of the struct, where it is known.
  - Refused: the bound implied wherever the type is named, as [Go](https://go.dev/ref/spec#Method_declarations) has it of a method's receiver, by which a signature does not say all it asks.

- **A method of an impl has the bounds that its trait gives it, as a set**, in any order and each with what it builds on: with `trait Ord: Eq`, `<A: Ord + Eq>` is right where the trait has `<A: Ord>`, as both ask the same of a caller.

**Associated types**

- **A trait says what its associated type may be, as it does of a parameter**: `type IntoIter: Iterator` holds each impl to the bound where the impl is written, and code generic over the trait uses it; `@unsized type Output` lets it be of no size of its own, as [Rust's `type Output: ?Sized`](https://doc.rust-lang.org/std/ops/trait.Index.html#associatedtype.Output). With no mark it has one, and it is never a must-close type. An impl states the type alone.
  - Refused: an impl checked where a generic use of it fails, far from what is wrong.
- **`T.Item`, after a type parameter, is looked for in the parameter's bounds and the traits these build on**, and two that each have one are an error, as [in Rust](https://doc.rust-lang.org/error_codes/E0221.html). In an impl, `Self.Item` is the one it states and `I.Item` the one of `I`'s bound, in `impl<I: Iterator> Pair for I` too.
  - Refused: and a form that names the trait, until a program needs it.
- **Where a type is known, what its associated type stands for is written itself**: `Counter.Item`, and `Self.Item` in an `impl` of no trait, are errors.
- **A parameter's associated type is open where its bound gives the trait, and known where only an impl does**: with `impl<I: Iterator> Pair for I { type Out = i32 … }`, what a call through `Pair` gives of an `I: Iterator` is an `i32`, and of a `P: Pair` a `P.Out`, as a caller may be of any type that has the trait.
  - Refused: the impl's in both, by which the trait's own default body could return an `i32` for `Self.Out`.
- **A bound states one as a `dyn` does**, `fn total<I: Iterator<Item = i32>>(it: &mut I)`, as in [Rust](https://doc.rust-lang.org/reference/paths.html#grammar-GenericArgsBinding): in its scope `I.Item` is `i32`, a call is held to it, and a type parameter stated there is found from what the type gives, `T` of `[T, I: Iterator<Item = T>]`.
  - What a trait states of one it builds on, `trait Numbers: Iterator<Item = i32>`, is so for whoever has the trait, and a `dyn Numbers` leaves it out.
  - A bound states no type that holds a reference or a `dyn`, as nothing there says which value's the lifetime is: a type parameter stands for it, whose lifetimes are those of what the type gives.
  - Refused: an associated type with the lifetimes of whichever type is given, which a body could let out for any.
- **A type that holds itself by what an `impl` gives is an error at the field that names the associated type**: with `type Item = Peek<Chain>` in the `Iterator` of `Chain`, a `Peek<Chain>` has no end.

**`dyn`**

- **A `&dyn Shape` or a `&mut dyn Shape` is taken from a reference to any type that implements `Shape`**, of the same mutability, and calls `Shape`'s methods, and those of the traits it builds on, through a table of them.
- **A trait has a `dyn` only if each of its functions takes `self` and has no parameters of its own, and names `Self` nowhere past its `self` but in an associated type**, `Self.Item`, as in Rust. One that takes `self` by value is no obstacle, and is not called through the `dyn`. The same holds of each trait it builds on, and none of them states a bound that is given `Self` as an argument.
- **A `dyn` states each associated type of its trait, and of those that one builds on**, after the trait's arguments and in any order: `&mut dyn Iterator<Item = i32>`. A value goes behind it only where its own are the same, and a function that names `Self.Item` is called through it. As [Rust](https://doc.rust-lang.org/reference/types/trait-object.html) has it. One that is missing is an error where the `dyn` is written, as a caller would not know what `next` gives.
- **A `dyn` is taken as one of a trait its own builds on**, through any number of traits: with `trait Solid: Shape`, a `&dyn Solid` where a `&dyn Shape` is asked for, a `&mut dyn Solid` as a `&mut dyn Shape`, and a `Box<dyn Solid>` as a `Box<dyn Shape>` of the same allocator. Never the other way, as a `dyn Shape` does not say what it was made of. As in Rust since [1.86](https://blog.rust-lang.org/2025/04/03/Rust-1.86.0/).
- **No impl gives a `dyn` a trait that it has from what is behind it**, as [Rust](https://doc.rust-lang.org/error_codes/E0371.html) has it, nor does one for an `@unsized T` where the trait has an associated type: `T` may be the `dyn`, and one of its types would be what the impl gives and what the `dyn` states.
  - Refused: the second allowed, which lets [safe Rust read a value as one of another type](https://github.com/rust-lang/rust/issues/57893).

**Operators**

```
impl Add<Vec2> for Vec2 {
    type Output = Vec2
    fn add(self: Self, rhs: Vec2) -> Vec2 { Vec2(x: self.x + rhs.x, y: self.y + rhs.y) }
}

impl Index<usize> for Grid {                                 // `grid[i]` and `&grid[i]`
    type Output = Tile
    fn index(self: &Self, at: usize) -> &Tile { &self.tiles[at] }
}
```

- **An operator on a type of the program is the method of a trait.** A comparison borrows both operands, so `a == b` leaves them. Any other operator takes its operands as arguments: `a.move() + b.move()`, or `&a + &b` where the operator is implemented for `&Matrix`. `a += b` is a trait of its own, whose method takes `a` by `&mut`: a type with `+` alone has no `+=`.
  - Refused: every operator borrowing, where none can hand its buffer to the result.
- **A function that the compiler calls for the program is neither `unsafe` nor `async`**, an operator's as any other that `@lang` marks: no call is written where the word could stand.
- **A number and a `bool` have the trait of each operator they take, given by the language and not by an impl**, so `largest<T: Ord>` takes any integer. An impl that fits one of these is an error.

  | Trait | Who has it |
  |---|---|
  | `Eq` | a number and a `bool` |
  | `Ord` | an integer |
  | `Neg` | a float and an integer with a sign |
  | `Rem`, `BitAnd`, `BitOr`, `BitXor`, `Shl` and `Shr` | an integer |
  | `Not` | an integer and a `bool` |
  | the other arithmetic traits, and their assign forms, of two operands of one type | every number |

  A float has no `Ord`, as in Rust: a NaN stands nowhere in an order, and a sort that took one would be wrong with no error.
- **Every other trait a number has is an `impl` of the library**, as `Show` and `Parse` of each number, and `Hash` of an integer, a `bool` and a `char`, by which integers that are equal hash alike in every width. A float has no `Hash`, as a NaN is not equal to itself.
- **`Eq` is the operator alone**: a value is not promised to equal itself, as a NaN does not, so generic code takes no `x == x` for true. A type that is the key of a `Map` promises more, by its `Hash`: its values equal themselves, two equal to a third are equal, and equal ones hash alike. As [Rust parts the two](https://doc.rust-lang.org/std/cmp/trait.Eq.html).
- **A type gives `a[i]` by two traits**: `Index`, whose method takes `&Self` and returns a `&`, where the place is read or borrowed, and `IndexMut`, over `&mut`, where it is assigned or borrowed to change. A type that is only read implements the first.
  - Refused: one trait with both, where a view that is only read has no `a[i]`.
- **`&list[a..b]` is a slice of a `Vec`**, by the library's `Index` of each kind of range, whose `Output` is `[T]`: a type of the program is indexed as an array is, and a slice stands behind a `&` or a `&mut` there too. The list, the start and the end are evaluated once, in that order.
- **`index_mut` is called last**: after the parts of the place, the right side of an assignment and the other arguments of a method. So `items[a].x = items[b].x`, `items[a].hit(items[b].x)` and `items[a][items[a].len() - 1] = 0` compile where `items` is a `Vec` or a type of a package, as of a slice, and so does what a `Box` holds.
  - `a += b` reads `a` before `b` runs: where `b` uses what `a` is indexed from, `index` is called before it and `index_mut` after, and else `index_mut` alone, before it.
  - What the program lends itself, as in `f(&mut v[0], v[1].x)`, is lent where it stands.
  - Refused: a loan while the right side runs, by which each of these takes a `let`.
  - Cost: a second search where `b` uses the same, and an error there where the index is no copy, as a range; an index that is not there panics after the right side has run.

### Numbers

```
let n = 5_i32
let big = 1_000_000_u64
let mask = 0xff_u8
let half = 0.5_f32
let tiny = 2.5e-3_f64
let x: f32 = 5.0
let flags: u3 = 0b101

let a: u8 = x + 10              // panic if the result does not fit
let b = x.wrapping_add(10)      // wrapping only explicitly
let c = i64.from(n)             // conversion only explicitly
let d = i32.checked_from(2.9)   // Some(2)
```

**Types**

- **Three traits stand for any number: `Number`, `Integer` and `Float` of `core.number`**, which the language gives to these types and no other may have. By one a function takes each of them, and has in its body what all of them do: the operators, `T.parse`, and the functions of an integer or a float, as `x.pow(2)` or `x.sqrt()`.

  ```
  fn norm<T: Float>(x: T, y: T) -> T { x.mul_add(x, y * y).sqrt() }
  ```

  - `a < b` of such a parameter is the type's own comparison, for a float too, which has no `Ord`.
  - Refused: a trait that declares `sqrt` and the rest, as [`num`](https://docs.rs/num-traits) does for Rust, by which each file that calls one needs its `use`.
- **An integer has any width from 1 to 64 bits**: `i1` to `i64` and `u1` to `u64`, beside `isize` and `usize`. Floats are `f16`, `f32` and `f64`. A value is stored in 1, 2, 4 or 8 bytes. `i` or `u` before a number from 1 to 64 names a type and nothing else, so a program cannot declare `u2`.
  - Refused: widths past 64, arithmetic on several words in the interpreter and every backend; 8, 16, 32 and 64 alone, as Rust, Go and Swift, by which a type does not tell its range.
- **`f16` is IEEE 754's binary16, a number like the others**: half the memory of an `f32`, for weights of a model, vertices, colors and samples. A program stores in it and computes in `f32`, `f32.from(x)`, as its [documentation](../library/core/src/half.hype) says: the largest is 65,504, and ones added up in `f16` stop at 2,048.
  - Refused: none, as [Go](https://github.com/golang/go/issues/32022), for want of processors that compute on it.
- **Each operation on it rounds to `f16`**, so processors with its arithmetic and those without, x86-64's here, [give one result](research/2026-12-25-f16.md#is-it-rounded-once).
  - Refused: `f32` kept through an expression, as [GCC does unless told](https://gcc.gnu.org/onlinedocs/gcc/Half-Precision.html), by which `a + b + c` differs between them.
  - Cost: on x86-64 a sum in `f16`, each waiting for the last, takes 2.9 ns a step for `f32`'s 0.4.
- **No float is wider than `f64`**, as no format past it is computed on by the processors of every target. Where a program needs more digits, a pair of `f64` in a library gives some 106 bits by `mul_add`, as `core` has [for its own functions](../library/core/src/elementary/pair.hype).
  - Refused: `f80`, which x86-64 alone has, one number at a time and in no vector; `f128`, which is software on every target, on several words as integers past 64 bits are; C's `long double`, which is [another type on each system](https://en.wikipedia.org/wiki/Long_double), so one program would give several results.
  - Cost: a function of a C library that takes or returns a `long double` cannot be called.
- **Several numbers at once are a type of the library, [`Simd<T, N>`](../library/core/AGENTS.md#several-numbers-at-once)**, by which a program written once gives the same numbers on every target. The compiler makes [no vectors of a loop](../compiler/hype/codegen/AGENTS.md).

**Literals**

- **A number literal has no default type.** It takes the type its place states: an annotation, a parameter, a field, the return type, or the operand, branch or element beside it. Elsewhere it carries a suffix, as where a method is called on it, `2.0_f64.sqrt()`, always after an underscore: `5_i32`, never `5i32`. It is settled inside its own statement, [as every type is](#bindings).
  - Refused: Rust's fallback to `i32`; Go's untyped constants, a literal that takes a type per use.
- **Beside a value of a type of the program it is what the `impl` of the operator takes**, and where there are several, what the one does that takes what the operand could be: `v * 2.0` is of the `Mul<f32>` of a vector that has a `Mul<Vec3>` too, `m * Vec3(x: 1.0, y: 0.0, z: 0.0)` of a matrix' `Mul<Vec3<f32>>`, as in Rust, and with a `Mul<f64>` beside it an error that asks for a suffix. An impl for the types of a [sealed trait](#traits) takes no other: `Vec3.X - Vec3.Y` is of the `Sub<Vec3<T>>`, with an `impl<T: Part> Sub<T>` beside it.
- **Numbers are written as in Rust**: decimal, `0x`, `0o`, `0b`, with `_` between digits. A float has a digit on both sides of the point, so `5.drop()` is a method call. A literal with no point and no exponent is an integer: `let x: f32 = 5` is an error. A decimal number starts with no `0` before its digits, `007`, which C reads in base 8, and an exponent is `1e5` or `1e-5`, with no `E` and no `+`.
- **A `-` written before a number is part of the literal**, so `-128_i8` fits its type. Where a method, a call or an index follows the number, `-2.5_f64.floor()` is an error, and parentheses say which is meant, `(-2.5_f64).floor()` or `-(2.5_f64.floor())`, as JavaScript asks for them in [`-2 ** 2`](https://developer.mozilla.org/en-US/docs/Web/JavaScript/Reference/Operators/Exponentiation).
  - Refused: Rust's rule, by which `-2.5_f64.floor()` is `-2.0` and nothing tells of it.

**Operators**

- **An integer that overflows is always a panic**, as there is one kind of build. There are no implicit conversions: the two operands of an operator have one type.

  | Operator | Takes |
  |---|---|
  | `+ - * /` | numbers |
  | `-x` | a float, or an integer with a sign |
  | `%`, `& \| ^ << >>` | integers |
  | `==` `!=` | numbers, `bool` and `char` |
  | `< <= > >=` | numbers and `char` |
  | `&&` `\|\|` | `bool` |
  | `!` | a `bool`, or an integer, whose bits it flips |

- **`/` rounds toward zero, and `%` has the sign of its left side.** Dividing an integer by zero is a panic, with either. The smallest number of a signed type divided by `-1` does not fit and is a panic; its remainder is `0`.
  - Refused: Rust's panic on that remainder, an overflow of a division nobody wrote.
- **A float's remainder is a function of the library**, `x.remainder(y)`, exact and with the sign of `x`, as C's [`fmod`](https://en.cppreference.com/w/c/numeric/math/fmod).
  - Refused: `%` for it, which looks like the one of an integer and takes the longer the further apart the two are.
- **A shift by a count below zero, or not below the width of its type, is a panic.** `<<` drops the bits it moves out, and `>>` keeps the sign.
- **A float follows IEEE 754**: no operator on one panics, `1.0 / 0.0` is `inf`, and a comparison with a NaN is false, `!=` aside.

**Conversions**

- **`T.from(x)` converts between any two number types and panics if the value does not fit**, as an operator does. `T.wrapping_from(x)` keeps the low bits of an integer as an integer's, and `T.checked_from(x)` gives an `Option<T>`, `None` where `from` panics. What each takes is its bound: an `Integer` for `wrapping_from`, a `Number` for `checked_from`, and for `from` a `ToNumber<T>`, which a `Number` is for every `T`, and a `char` for `u32`. These are the numbers' own and no impl of the `From` trait, which holds the conversions that cannot fail, so `?` never narrows a number. As Swift's [integers](https://developer.apple.com/documentation/swift/binaryinteger).
  - Refused: `from` only where every value fits, as Rust, an `else` at each narrowing in a program whose `+` panics with none.
- **A float to an integer drops its fraction, toward zero**, and panics on a NaN. A number to a float rounds to the nearest, and a finite one that would round to infinity does not fit, as of an `f16` any from 65,520 on, an integer too.
  - Refused: infinity for it, as Rust's `as` gives, where `f32.parse` of the same number is an error.

**What a function of a float gives**

- **It is the exact result rounded once, of `x.sin()` as of `x.sqrt()`**, as [IEEE 754](https://en.wikipedia.org/wiki/IEEE_754) asks of a processor for the second, so a program computes one number on every system, and the compiler the same. Which functions a number has is [the library's](../library/core/AGENTS.md).
  - Refused: the system's own, which differ in the last digit, as [Rust's](https://doc.rust-lang.org/std/primitive.f64.html#method.sin) may "by platform, Rust version, and can even differ within the same execution".
  - Cost: [5 to 16 ns for an `f32` and 13 to 65 for an `f64`](research/2026-12-27-core-measured.md#elementary-functions).
- **`x * y + z` is rounded twice, always.**
  - Refused: the compiler joining the two by itself, as Go does where [the language allows it](https://go.dev/ref/spec#Floating_point_operators), by which a sum changes with what stands around it and with the processor.
- **The bits of a NaN are the processor's**, of a function as of `+`. One that is computed as the program is compiled is the positive quiet NaN with no payload, WebAssembly's [canonical one](https://webassembly.github.io/spec/core/syntax/values.html#floating-point), so one source is one program on whatever host compiles it.
  - Cost: the same expression may give other bits as the program runs.

### Strings

```
let s: &Str = "hello"
mut t = String.new(alloc)

Out.print("${p.name}: ${p.hp} hp")                      // straight to output, no memory needed
let line = String.from(heap, "${p.name}: ${p.hp} hp")?  // build a string on the heap
log.append("${p.name} died at ${pos.x}, ${pos.y}")?     // append to an existing string

Out.print("${items.len()} ${m.get("x")}")   // any expression on one line, with a text in it too
Out.print("${price:.2} ${id:x} ${n:5}")     // precision, hex, width
Out.print("{ and } cost $5")                // a brace and a dollar alone are text
Out.print("\${name}")                       // the text ${name}

let usage = "
    Usage: ${name} "file"
      -h   help
"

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

**Types**

- **`Str` is built into the language: UTF-8 of no size of its own, held behind a reference.** A string literal is a `&Str`, which owns nothing. The owning `String` lives in the library and needs an allocator. What a `&Str` refers to is written `*text`, a place as what a slice refers to is: it is compared, measured and lent, `*a == *b`, `(*a).len()`, `&*a`, and it is no value, so `let t = *a` is an error.
- **`&text[a..b]` is a part of a text, by its bytes**, as a slice's is by its values. A place inside a character is a panic, as in Rust, so a `Str` is UTF-8 always. A single byte is `text.as_bytes()[i]`.
  - Refused: a position of a type of its own, as Swift's [`String.Index`](https://developer.apple.com/documentation/swift/string/index), where a lexer keeps numbers.
- **A character is written `'a'`, of the type `char`**: one Unicode scalar value, stored in four bytes, compared as its number is, and turned into a `u32` only by `u32.from(c)`. `char.from(n)` takes any integer and panics on one that is no character's number, where `char.checked_from(n)` is `None`.
- **A literal with `${...}` is not a string but a recipe of the built-in type `Fmt`.** It allocates nothing: the function it is passed to decides what to do with the text. It holds references to the substituted values and lives as long as the statement it is written in: it is an argument, not a `let`, and is the type of no field. Build a `String` to keep the text. A literal with no substitution is a `Fmt` where one is expected.
  - Refused: `{x}`, by which every brace of a text is doubled.

**Literals**

- **A string closes on the line it opens on, but for one whose `"` ends its line.** The escapes, a character's too, are Rust's, `\n`, `\r`, `\t`, `\\`, `\"`, `\'`, `\0`, `\xNN` and `\u{...}`, and `\$`, which keeps a `${` text.
- **A `"` that ends its line opens a text of several lines**, and a `"` closes it as a `}` does, at the start of a line as far in as the one that opened it. The lines between stand deeper, and the white space they share is taken off, as in [Nix](https://nix.dev/manual/nix/2.28/language/string-literals) and [Julia](https://docs.julialang.org/en/v1/manual/strings/). A `"` between needs no escape; escapes and `${name}` are those of every string. The text has the line ends between its lines, one byte each whichever the file has, and none at its end.
  - A line that starts with other white space than the first, a tab against spaces, is an error. So is a line that is no deeper and closes nothing, which is told at the opening quote. Lines that all start with white space of their own write the first as `\x20`.
  - Refused: `"""`, a second kind of string with rules of its own; a string that runs to the next `"` on any line, as Rust's, where each quote in it is escaped and a missing one takes the rest of the file.
- **Any expression stands in a substitution, one with a text in it too**, whose own substitutions may hold more, as in [Python](https://peps.python.org/pep-0701/) since 3.12. It ends on its line, so it holds no text of several.
  - Refused: one across lines, as Python's, where a missing `}` takes the rest of the file.
- **Substitutions are checked at compile time, and evaluated at once, left to right.** Their effects belong to the function the literal is written in.
- **After a `:` stands how the value is written**, as `${price:8.2}`, `${id:4x}` and `${n:05}`, each number at most 65535. It is for the language's own types; a type of the program is written by its `Show` alone.

  | Part | What it does |
  |---|---|
  | `8` | the fewest characters it takes: a number stands at the right of them, anything else at the left; `0` is an error, as it says nothing |
  | `05` | zeros in place of the spaces, after the sign: -7 is `-0007`; an infinity and a NaN have spaces still |
  | `.2` | the digits after a float's point |
  | `x` | an integer in base 16 |

**A value as text**

- **A value is turned into text by the `Show` trait, which can be derived.** The numbers, `bool`, `char` and `Str` have it, and a reference shows what it refers to. A float is written by the fewest digits that read back as it, always with a point, `2.0`, or with an exponent where it is below `1e-5` or from `1e16` on; `.2` rounds what the float is exactly, and a half to the even digit. An integer in base 16 below zero is written by its bits.
- **A text and a `char` inside another value stand in quotes**, with the escapes of a literal: `${tags}` is `["a, b"]`, one text, and `Some("a")` and the fields of a derived `Show` do as much, as in [Swift](https://developer.apple.com/documentation/swift/array/description). A text alone stays as it is, in `${name}`. A `Show` written by hand picks, `out.show(&value)` for a value inside its own and `out.write("${value}")` for a text of its own.
  - Refused: no quotes, by which `[a, b]` is one text or two.
- **`Out.print`, `String.from` and `append` take any value with `Show`**, a literal with substitutions among them.

### Closures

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

let add_bonus = |x: i32| x + bonus             // a value of a type of its own
apply(&add_bonus)                              // one that a name holds is lent or given, as any value
add_bonus(1)

mut grow = |x: i32| total += x                 // changes what it captured
values.for_each(&mut grow)

let double: &fn(i32) -> i32 = |x| x * 2        // captures nothing: a constant in place
apply(if is_fast { add } else { slow_add })
```

**Writing and passing one**

- **The syntax is Rust's. Capture is by reference; `move` captures by value.** A closure type is written like a function signature. How the closure is passed says what the callee may do with it, as for any value, so one written as an argument has no `&`.
- **A closure is a value of a type of its own**, a struct of what it captured, as in [Rust](https://doc.rust-lang.org/reference/types/closure.html). So a `T` may be one, two closures are never of one type, and a place that takes several states `&fn`. A name that a `let` gives a closure or a function holds one: `let f = |x: i32| x + n`, `let g = add`. Its parameters state their types, [as every name's is known where it is declared](#bindings), and what it returns is what its body gives, or what [it states](#closures) after them.
- **What its body does with what it captured says how it is passed**: as a `&fn` where it reads, as a `&mut fn` where it changes, and by `.move()` alone, once, where it gives a capture away. A call by its name does the same. Any of them is given as a `fn`: `run(f.move())`.
- **A closure is not copied**, as a struct with no `@derive(Copy)` is not.
  - Refused: a copy where each capture is one, as in Rust, by which a new capture ends the copies of code elsewhere.
- **A closure that captures something is bound before a `let` lends it**: `let f: &fn() = || Out.print(n)` is an error that says so, as `let r = &make()` is.
- **A closure takes no must-close value for its own**, as a `fn` is called at most once and may never be, which would leave the value open. It borrows the value, or has it as an argument of the call, where it is really handed over.
- **A closure's parameter is a pattern that matches every value**, as a `let`'s is, `pairs.each(|(key:, value:)| …)` and `|mut n| …`, and the argument is given to it whole. As in [Rust](https://doc.rust-lang.org/reference/expressions/closure-expr.html). A function's parameter is a name, as its type stands beside it.
- **A function is given as a `fn` by its name**, and the `fn` type says its arguments: `apply(same)` of `fn same<T>(x: T) -> T`. `apply(same<i32>)` states them, as in [Go](https://go.dev/ref/spec#Instantiations), C# and Rust.
- **An `async` closure is written where an `async fn` is taken**, and no `let` holds it by a type of its own, until a program needs it: its run lies in what holds it.

**A `fn` type**

- **A `fn` held by value is not lent**: `each(&f)` of an `f: fn()` is an error, as it is called at most once and a `&fn` any number of times. What it captured ends with it, where nothing called it, as any value a function is given does.
- **A `fn` type takes and gives no closure of its own type**, as `&fn() -> T` with a `T` that is one: a `Box<fn>` is what a function gives.
- **It ends with `+ Send`, `+ Sync` or both, as a `dyn Trait` does, where its value [crosses to another thread](#threads-and-async)**: `&fn(&mut T) + Sync`, `Box<dyn Shape + Send>`. After a result they are the function's, whatever that result is: in `fn() -> &dyn Shape + Send` the function is `Send`, and a `dyn` with its own stands in parentheses, `fn() -> &(dyn Shape + Send)`.
  - Refused: the `dyn`'s, by which a type put in for a parameter changes whose they are.

**Leaving one**

- **`return`, `?` and `fail` leave the innermost function or closure**, as in [Rust](https://doc.rust-lang.org/reference/expressions/return-expr.html), and a closure with braces ends [as a function does](#errors): `apply(|| { return parse(text)? + 1 }) catch _ { 0 }` handles the error in the function around it. One without braces is the value it gives, whole: `|| Ok(parse(text)? + 1)`. What they do in a test, a bench and a `comptime` value is said [there](#errors).
  - Refused: a closure that runs to its last expression, by which each `?` of a task or a thread needs a function; a `return` that leaves the function around it, as in [Kotlin's inline functions](https://kotlinlang.org/docs/inline-functions.html#returns), which a stored closure cannot do.
- **A closure may state what it returns, `|x: i32| -> Result<i32, Error> { … }`, and its body is a block then**, whose brace is where the type ends, as in [Rust](https://doc.rust-lang.org/reference/expressions/closure-expr.html). Where its place states a result too, both are one type. A reference in it is to what the closure is lent, or, where that is nothing, to what it captured.
  - Refused: `let f: &fn(i32) -> R = |x| …` for one that captures, by which a reference is to a value with no name.
- **Where the function called states no type for what a closure returns**, as `fn lock<T>(f: fn(&mut S) -> T) -> T`, the place of the call does: `let n: Result<i32, Error> = state.lock(|s| { return parse(s)? + 1 })`. So does `return state.lock(…)?` in a function that returns that `Result`, as the `?` hands it on whole. With no such place a closure that a `?` or a `fail` leaves states it, and so where the error alone is left open, as by `fn run<E>(f: fn() -> Result<(), E>) -> Result<(), E>`. It is an error else, as in a closure that a `let` holds. One that neither leaves returns what its value is, after a `return` too.
  - Refused: the type of the first exit, by which the order of two lines decides it. [Rust](https://doc.rust-lang.org/error_codes/E0282.html) refuses it too.

**Keeping one**

```
struct Rule { check: &fn(&Player) -> bool }             // borrowed: cannot outlive the closure
struct Button { label: String, on_click: Box<fn{dyn Out}()> }

fn make_adder(heap: Heap, n: i32) -> Result<Box<fn(i32) -> i32>, OutOfMemory> {
    return Box.new(heap, move |x| x + n)?
}

fn press{Out}(b: &Button) {
    (b.on_click){Out}()          // as the type of the field says
}
```

- **A closure is stored in a field or returned in one of two ways**: borrowed as `&fn`, or owned as `Box<fn>`, which needs an allocator and is called as a `&fn` is.
- **A field is called in parentheses, `(button.on_click)()`, and `button.on_click()` is a method alone**, as in [Rust](https://doc.rust-lang.org/book/ch13-01-closures.html), so a method added later changes no call. Types after the name of a method are its generic arguments, `x.size<u64>()`, as those after a function's are, and `Conv<i32>.of(x, 4)` has the trait's own.
  - Refused: the field where the type has no method of that name, by which a library's new method or one more `use` changes what a call runs.
- **A `fn` type with no effects holds a closure whatever effects it uses**, in a field as in a parameter: such a closure carries its effects and stays inside the function that wrote it. One that outlives its writer names its effects in its type, and whoever calls it supplies them.
  - Refused: a `fn` type that is pure beside a longer one that takes effects, as Scala's `->` and `=>`, the longer written by nearly every function that takes a closure.

### Functions for the GPU

```
pub gpu fn lit(normal: f32, sun: f32) -> f32 {
    test_assert(normal <= 1.0)
    return normal * sun
}
```

- **A `gpu fn` is run by a GPU, and holds to its rules and not to those of the processor.** It calls a `gpu fn`, and no other function calls or names one. Structs, enums, traits and `comptime` values are for both.
  - Refused: ordinary functions compiled for the GPU by a marker. Either they are as slow there as the processor's rules are, [up to 4.8 times](research/2026-12-26-gpu-rules-measured.md) in a loop of integers, or one text means two things.
  - Cost: a helper that both sides need is written twice.
- **It is a function of a module, a type or a trait.** A trait says for each of its functions which kind it is, and its impl says the same. A call through a `dyn` of a trait that has one is an error.
- **`gpu` is a word of the language right before `fn` alone**, on one line with it, and a name everywhere else. Beside it stands a visibility and no other word: an `async`, `unsafe`, `comptime` or `extern` one is an error, as is an operation of an effect.
- **What a GPU cannot do is an error at its line**: a function that leads back to itself, an effect, a closure, a `dyn`, a `Str`, a slice, a pointer, an `f64`, a value that has to be destroyed or a type that holds any of these, and `panic` and `assert`, which end a program. What it counts on it says by [`test_assert`](#tests-and-benches).
- **What goes wrong in a shader is told of by the tests alone.** In what `hype test` builds, an index that is out of bounds or behind an address of nothing, the number of a texture or a sampler that is not there, a division by 0, a shift by too much, a number that does not fit its `T.from` and a `test_assert` that does not hold each panic, with the line in the shader, once the program waits for the GPU or gives it more to do. In any other program none of it is looked at, and what comes of it is anything.
  - Refused: checks in each program, which cost a shader more than what it computes, and a marker that takes them away, which the fast shader would need.
- **It counts by `u32`**: the index and the length of an array are one there, and a `usize` is an error.
- **A `for` in one goes through a range of integers or an array, and copies each item.** No reference to an item is held there, and the `next` of an `Iterator` is no `gpu fn`.
- **It calls what the compiler supplies to `core` where a GPU has it too**: `T.from`, `wrapping_from`, `Array.filled`, `sqrt`, `floor`, `ceil`, `trunc`, `mul_add`, the sums that wrap and the counts of bits. The operators of numbers are the GPU's own, in a function over `T: Float` too.
- **Its integers wrap, and its floats are as fast as the GPU has them**: a product and a sum may be one operation, sums may be made in another order, and nothing is promised of a NaN, an infinity or the sign of 0. A `@precise` one has each operation that stands in its body done as it is written, a `+`, a `-` and a `*` rounded once. A function that it calls says so for itself.
  - Cost: the last bits of a sum may differ from one GPU to the next.
- **An operator on a type of the program calls a trait of the GPU's own there**: `GpuAdd`, `GpuSub`, `GpuMul`, `GpuDiv`, `GpuNeg` and those of `+=`, `-=`, `*=` and `/=`, each with one `gpu fn`. They are `@lang` items of `hype.gpu`, which gives them to the vectors of `hype.linear`, so a vector is of one type on both sides.
  - Refused: an `impl Add` that is of the GPU alone. Each question of whether a type has a trait would then have to say who asks.
- **`a[i]` on a type of the program is there the place behind the pointer that its `GpuIndex` gives**, a `@lang` trait of `hype.gpu` whose one `gpu fn` is `place(self: Self, index: u32) -> Self.Pointer`. So a field of it is read or written alone, nothing is borrowed, and what is behind a `*T` is not written. This is the one pointer that a `gpu fn` has: none is a parameter, a `let` or a field.
  - Refused: types of memory that the compiler knows, each with an index of its own. No other package could add a kind of memory.
- **A `&` and a `&mut` are another name for one place there**: a parameter, a `let` or what a pattern binds. No function returns one, nothing holds one, no `mut` is one, no `if` or `match` gives one, the sides of an `|` bind none, and no call gives one for a type parameter, as the body may do any of these with its `T`. Which place it is then stands in the text, and no GPU has to choose a pointer as it runs. A `Group<T, N>` names memory in the same way, and is held to the same.
  - No `gpu fn` makes a `Group` or a `RayQuery`, nor takes one that is `comptime`: the GPU gives the one to what is started, and what sends a ray gives the other.
- **A `RayQuery`, the way of one ray through a scene, is such a name too**, but a function may give the one that it made, by its last expression: `scene.trace(ray)` does. A GPU has no value of one, and each function is written where it is called, so the place is known there.
  - Refused: one that the started function is given, as a `Group` is. It would be handed through each function between, and could be asked before a ray is sent.
- **What only a GPU has is a `gpu fn` with no body marked `@instruction`**, which says in two texts what the function is in SPIR-V and in Metal's language. A `?` in SPIR-V's is the letter of the kind of number that it gives, as in `?Min`, and `{2d:0:1}` is the flat texture whose number the function is given first, with the sampler whose number it is given second. A struct of two to four equal numbers goes in and comes out as a vector. So the compiler lists no such function, and any package may declare one.
- **Where each thread of a group has to come, the program shows that it does.** A `thread.wait()` under a condition that two threads may find different is an error, with a note at what differs: what a GPU does there is not defined. The compiler goes by the text, through each function that is called, as [WGSL](https://www.w3.org/TR/WGSL/#uniformity) has it.
  - The same for a group are the root, `thread.group` and what is read through a `Read` at such an index. What a `Group` or an `Address` holds differs, as another thread may write to it. `thread.wait_to_read(held, 0)` gives it to all of them alike, so a loop may end by what the group found.
  - Cost: a `mut` is the same only if all that it is ever given is. After `x = subgroup.first(x)` it still differs, and a `let` of that does not.
- **`@uniform` says what no body shows of that**: that the threads come together, by `flow`, that each argument is the same, by `takes`, or the result, by `gives`, each for a `group`, a `subgroup` or a `quad`. So the compiler knows no function by its name, and any package may declare one. `uniform(value)` of `hype.gpu` is `value`, and an error where it is not known to be the same for a subgroup, so a line that is fast by that stays so.
  - An operation of a `Subgroup` may stand anywhere, and is of the threads that come to it. Refused: WGSL's error where some do not, by which a loop that takes one texture after another cannot be written.
  - A `quad` is four pixels beside each other, by which a GPU finds how far away a texture is. `texture.sample(…)` has to be come to by all four, as in WGSL, and a dispatch or a corner that leads to one is an error, as it has no neighbors. `sample_level` and `sample_slopes` may stand anywhere.
  - Of a function of a trait nothing is known in a body for every type. What is wrong for the arguments that a program gives is told as the shader is written.
- **What a dispatch starts is a `gpu fn` marked `@Compute(group: [64, 1, 1])`**, a marker of `hype.gpu` with how many threads a group has along each side. Its first parameter is the root, a struct that the dispatch gives by value, with no number of 8 or 16 bits by value in it, as not every GPU reads one there. After it stands what the GPU gives, each told by its type: a `Thread`, a `Subgroup`, a `Group<T, N>`, and one `Fixed<C>` of what the program sets as it makes the pipeline. It returns nothing, as nothing would take it, and no `gpu fn` calls one.
- **Its name is the value that a pipeline is made of**, `ComputePipeline.new(&device, blur<33>)`, whose type has that of its root, `ComputeShader<BlurRoot>`: a dispatch with another root does not compile. One with a `Fixed<Quality>` is a `ComputeShader<BlurRoot, Quality>`, which no pipeline takes before `blur.fixed(Quality(…))` gives the numbers, by which the driver compiles it. So it is a function of a module, as that of a type is no value. What the GPU runs is written once the program is checked, so no `comptime` value holds one.
- **What a draw starts is two of them, by the same rules**: a `@VertexStage` for each corner, which may take a `Vertex`, and a `@FragmentStage` for each pixel, which may take a `Pixel`. Their names are a `VertexShader<SceneRoot, Seen>` and a `FragmentShader<SceneRoot, Seen, Vec4>`, so a pipeline of two that do not fit does not compile.

```
@derive(Copy)
struct Seen { uv: Vec2, @Flat material: u32 }

@VertexStage
gpu fn stand(root: SceneRoot, vertex: Vertex) -> Corner<Seen> {
    let point = root.points[vertex.index]
    Corner(place: root.clip * point.at, given: Seen(uv: point.uv, material: point.material))
}

@FragmentStage
gpu fn paint(root: SceneRoot, seen: Seen, pixel: Pixel) -> Option<Vec4> {
    if pixel.place.z > root.end { return None }
    return Some(root.colors[seen.material])
}
```

- **The second parameter for a pixel is what the corners give**, always there as the root is, and `()` where that is nothing. So no rule tells it from the root by its place or its type.
- **What goes from the corners to a pixel is blended with the right perspective.** A field marked `@NoPerspective` is blended as it lies on the screen, and a `@Flat` one is that of one corner, as each integer has to be. They may hold `f32`, `u32` and `i32`, in vectors, arrays and structs, 16 such parts at most, which is what each GPU hands on.
- **A shader of corners changes no memory and no texture**, which not each GPU lets it, as [WebGPU](https://www.w3.org/TR/webgpu/#bind-group-layout-creation) has it too. One of pixels may, and a dispatch.
- **What one gives for a pixel is its color**, a struct of four equal numbers, or a struct of one for each picture that is drawn to, or nothing. An `Option` of it says that the pixel may be left, by `None`. So the signature tells of what costs a GPU its [early test of depth](https://developer.nvidia.com/blog/advanced-api-performance-shaders/).
- **A mesh takes the place of the corners**: a `@MeshStage(group: [32, 1, 1], corners: 64, triangles: 126)`, whose groups each give up to that many corners and triangles of them. After the root stands what a task gives it, or `()`, and then its `Mesh<Seen>`.

```
@MeshStage(group: [32, 1, 1], corners: 64, triangles: 126)
gpu fn show(root: SceneRoot, chosen: Chosen, mesh: Mesh<Seen>, thread: Thread) {
    let part = root.parts[chosen.parts[thread.group[0]]]
    let mesh = mesh.move().sized(part.corner_count, part.triangle_count)
    mut at = thread.nth_in_group
    while at < part.triangle_count {
        if at < part.corner_count {
            mesh.set_corner(at, placed(root, part.corners[at]))
        }
        mesh.set_triangle(at, part.triangles[at])
        at += 32
    }
}
```

- **A mesh is sized once, in one place that each way through its shader leads to**, and by numbers that are the same for its group. An empty one says 0 and 0, and a `return` before that is an error. `sized` takes the `Mesh` and gives what has corners and triangles, so none is set before.
  - Refused: as Vulkan has it, two places on two ways, or none for a mesh that is not seen. One driver shows nothing by the first, and its GPU hangs at the second. [Direct3D](https://microsoft.github.io/DirectX-Specs/d3d/MeshShader.html#setmeshoutputcounts) has one place too.
- **A `@TaskStage(group: [32, 1, 1])` says how many groups of meshes there are**, by the `Array<u32, 3>` that it returns, the same for all its threads, and writes what they get to its second parameter, a `&mut Chosen` of up to 16 KiB. A mesh that takes something goes into a pipeline with a task that gives it alone.
- **What a shader has of a GPU is held to what each one promises**, as the program is compiled: 256 threads in a group of a dispatch and 128 in one of a mesh or a task, 256 corners and triangles, and the bytes of its `Group`s, of what a task gives and of a mesh's corners.
- **A shader has a texture as a number whose type says what it is of**, which a struct may hold: `texture.as_2d()` gives a `Texture2d` of 4 bytes, and panics where the texture is a cube. Textures and samplers are in tables that the library fills, and the compiler marks each place that reads at a number which threads may not have alike, so no program says it.
- **Of two methods of one name, the one that runs where the call stands is meant.** So a library's trait with `gpu fn sin` gives a number the instruction of the GPU, beside the `sin` of `core`, whose results are exact and slower. Where both run there, the type's own goes first or the call is an error, as anywhere.
  - Refused: functions of their own for built-in types in other packages than `core`, which would need a rule for two packages that have the same one. A trait has it.
- **A package that has one states `has_unsafe: true`**, as [unsafe code](#unsafe-code) has it. Nothing in the program that ships checks an index in one, and what is written past the end of a buffer may be anything that the GPU reaches.

## Errors

```
fn parse(s: &Str) -> Result<i32, Error> {
    if s.is_empty() { fail .Empty }                     // an error is returned with `fail`
    return 42                                           // and a value with `return`
}

fn save{Fs}(name: &Str) -> Result<(), Error> {
    if name.is_empty() { return }
    Fs.write(name)?                                     // the end is reached: there was no error
}

fn first(xs: &[i32]) -> Option<i32> {
    if xs.is_empty() { return None }
    return Some(xs[0])                                  // that there is one is said
}

fn find(id: u32) -> Option<Player>
let dmg = world.find(id)?.weapon()?.damage              // `?` hands the absence, or an error, upward

impl From<ParseError> for Error {
    fn from(e: ParseError) -> Error { Error.Parse(e.move()) }
}
let n = i32.parse(text)?                                // ParseError becomes Error

let w = player.weapon() else default_weapon()           // `else` for an Option: a default, or an exit
let p = world.find(id) else { fail .NotFound }

let cfg = load(path) catch e {                          // `catch` for a Result, which names the error
    Out.print(&e)
    return
}
let cfg = load(path) catch _ { default_config() }       // or drops it

if world.find(id) is Some(p) { Out.print(p.hp) }
```

**`Option` and `Result`**

- **They are ordinary generics with no special notation**: a value of one is written `Some(x)`, `None`, `Ok(x)` or `Err(e)`.
- **A function that returns a `Result` gives its value by `return v` and its error by `fail e`**, and `return Ok(v)` and `return Err(e)` are errors. So the two words say which of the two it is, and a function that gains an error changes in its signature alone, as [the case for it in Rust](https://without.boats/blog/why-ok-wrapping/) has it.
  - One whose value is `()` returns by reaching its end, or by a bare `return`.
  - The result of another call is handed on by its value, `return load(path)?`, and is not taken apart where both are of one type.
- **A function that returns an `Option` returns it whole, `return Some(v)` or `return None`**, and a bare `v` is an error. So `return None` has one meaning, in a `Result<Option<T>, E>` too, and what may be absent is seen where it is returned.
  - Refused: a value that is wrapped by itself, as in [Kotlin](https://kotlinlang.org/docs/null-safety.html) and [Zig](https://ziglang.org/documentation/master/#Type-Coercion-Optionals), by which the `None` of an `Option<Option<T>>` is either of two.
- **In both, the value stands after a `return`, the last one too**, as nothing else says that `return v` gives a `Result`. A closure with braces does the same, and any other function ends in [its last expression](#syntax).
  - Refused: the last expression there too, `{ 42 }` for a `Result<i32, E>`, by which the signature alone tells that it is wrapped.
  - Cost: `return` in an `Option`'s function wraps nothing, and is there so that one rule holds for both.
- **What is written as the result decides**, a [name for a type](#names-for-types) taken for what it names: a function that returns a `T` returns a `T`, whatever type that turns out to be. A closure is held to what it states, or to what [its place](#closures) says of its result, and where neither says that it is one of the two, it gives its value as any.
- **`?` after an expression propagates the error or the absence upward.** On an `Option` it works only in a function that returns `Option`. It converts an error of a different type by itself where the conversion is declared through `From`.
- **In a [test, a bench](#tests-and-benches) and a [`comptime` value](#comptime), which state no result, `?` and `fail` end it with the error, which only has to be shown.** So one body may end by an `IoError` and by an `OutOfMemory`, and no `From` is asked for. As in [Zig](https://ziglang.org/documentation/master/#Zig-Test), where a test's result is `anyerror!void` and never written.
  - A `?` on an `Option` is an error there, as a `None` tells nothing: `else { fail "no such row" }` does.
  - Cost: in a function, the `?` of a `comptime` binding stops the build, and that of the next line returns from the function.
- **`else` takes no `Result` and `catch` no `Option`**, as [Zig](https://ziglang.org/documentation/master/#catch) has `orelse` and `catch`, so a default for what failed is never taken for one of what is not there. Both bind loosest, above assignment alone. An error is dropped by `catch _`, by `.drop()` or by `let _ =`, [each on purpose](#syntax), and one that is must-close is not dropped so.
  - Refused: `else` for both, where a file with a mistake in it reads as a file that is not there; `catch _` as the one way to drop an error, by which one search finds each that a program ignores.
- **There is no `unwrap_or`**, as `else` and `catch` do it and make the default only where it is needed.
  - Cost: in a chain of calls it takes parentheses, `(name.strip_suffix(end) else name).len()`, and a reference to a value written in the default, `else &0`, ends with it.

**Panics**

```
fn at(xs: &[i32], i: usize) -> i32 {
    assert(i < xs.len())                                // prints both sides where it fails
    if xs[i] < 0 { panic("${xs[i]} at ${i} is below zero") }
    match xs[i] % 2 {
        0 => xs[i] / 2,
        1 => not_implemented(),                         // a warning, until it is written
        _ => unreachable(),
    }
}
```

- **A panic ends the program immediately**, in whichever thread it is, without stack unwinding; this simplifies the backend. Where several threads panic, the first alone prints. A signature does not show that a function may panic, nor what a closure it calls or the end of a value does, which are effects of [the function that wrote them](#destructors). At compile time a panic becomes a compile error.
- **It prints `path:line:col: panic: message` on standard error and the program exits with status 101**, the same when interpreted. The path starts at the package's folder, `src/main.hype`, and a dependency's with the name it declares, `hype.std/src/vec.hype`, with `/` on every system. What the interpreter alone finds wrong in a run is placed the same way.
  - Refused: the path as an error of the compiler prints it, by which the folder `hype` runs in changes the program's bytes.
- **A program panics by calling the library's `panic("index ${i} out of range")`**, which the compiler supplies. The built-in checks print fixed text: `integer overflow`, `division by zero`, `index out of bounds`. `assert(condition)` panics where the condition is false, in every build, and prints [the sides of a comparison](#tests-and-benches) written in it.
  - Refused: a message for `assert`, made from values evaluated where the condition holds too.
- **A panic in a function marked `@panics_at_caller` names the line of its caller**, where what it says is wrong is. So it is for a function that holds its caller to something, as `list[n]`, `list.insert(n, x)` or a package's own `expect_ok(result)` do. One that calls another hands its caller's line on.
  - It is so for `panic`, `assert`, `unreachable`, `not_implemented` and an index or a range out of bounds. An `integer overflow`, a `division by zero` or `out of memory` is of the function's own work, and names its own line.
  - A trait or an effect says it of a function for all its impls, so a call through a `dyn` names its line too. A closure in such a function has lines of its own, and one that is used as a value, `let f: &fn(i32) -> i32 = positive`, names the line that makes it one.
  - Cost: each call passes the line, as one more argument, where the function is no part of its caller's code. An `async fn` has no such line, as what resumes it is no caller.
  - Refused: every function, by which a panic in the middle of a library would name a line that did nothing wrong.
- **`unreachable()` and `not_implemented()` of the library panic at the line that calls them**, with the fixed texts `reached unreachable code` and `not implemented`, and return `Never`. `unreachable()` is for where the lines around it show that no run comes to it; `panic("a field's node is its declaration")` says why where they do not. It is checked in every build.
  - Refused: [Zig](https://ziglang.org/documentation/master/#unreachable)'s, which a fast build takes as never reached, so a wrong one does anything at all with no `unsafe`.
- **Each call of `not_implemented()` is a warning**, told by the rules of [a deprecated use](#attributes), so a program is run while it is half written and no call is forgotten: ``warning: `not_implemented` is called: a run that comes here ends``.
- **A program that runs out of stack panics with `panic: out of stack`**, and names no place, as none is known. A thread has 8 MiB, and so has the first where the system gives it as much. The system tells of it as the last page is touched, and `std` answers, so it costs nothing until then. A fault by unsafe code or by a C library still ends the program as the system has it.
  - Refused: the end the system gives, which says nothing or `Segmentation fault`; a check at the start of each function, which would know the place, for some instructions in every call.

**`Never`**

- **`Never` is the built-in type with no value, taken wherever any type is expected.** `panic` returns it, and it is the type of `return`, `break`, `continue`, `fail` and a `loop` with no `break`. A function that never returns declares it: `fn fatal(message: &Str) -> Never`. What is written after a call that returns it is not reached: a value moved before the call is still there where the branch did not run.
- **It states no type parameter**: `f(n)` and `f(|| n)` of a `Never` leave the `T` of `f` open, and where nothing else states it the caller writes it.
  - Refused: `T` as `Never` where nothing else states it, as [Rust falls back](https://doc.rust-lang.org/edition-guide/rust-2024/never-type-fallback.html) since its edition of 2024, a type that the reader does not see, which that change had to repair.
- **A pattern of a `Never` value is held to no type**, as no such value is made, and each name it binds is a `Never`: `let (a:, b:) = panic("later")`. Of the sides of a `|`, the first that has a value says of which type a name is, in any order: `Err(x) | Ok(x)` of a `Result<i32, Never>`. What it names, a type and its fields, is still to be there.

## Comptime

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

**Where it stands**

- **`comptime` appears in only five positions: before a binding, an `if`, a `for`, a `match`, and the `fn` of a function that runs in no program.**
- **A `comptime` value can be used in types, and a `let` value cannot.** The type of a field names any, as that of a parameter does: `cells: Array<u8, WIDE>`, and `size_of<Header>()` as well as a number. One that needs the size of the struct it is a field of is an error, as it needs its own value.
  - Refused: only a value that names no function and no type, by which a constant works and the same constant computed by a call does not.
- **`comptime _ = assert(size_of<Node>() == 32)` checks as the program is compiled, and names nothing.** It stands in a module or a body, gives no value, and in a generic body is computed for each instance. As any `comptime` value it is computed in every build, so an `@when` lets it name what is there under the condition, and does not leave it out.

**What stands in `< >`**

- **A parameter there with a type after its colon is a value, and one with a trait a type**, `struct Matrix<T: Copy, R: usize>`, with no word, as all in `< >` is known as the program is compiled.
  - A value's type is written by the language's own name for it, `R: usize` or `P: &Str`, which no trait has. A name that a program gave a type, `R: Rows`, reads as a bound and is an error that says so.
  - Refused: `comptime R: usize`, as Rust's `const R: usize`, a word that says it again.
- **A value parameter is of an integer type, or, of a function, a text**, `fn embed_text<PATH: &Str>()`. Two texts are one argument where their bytes are. The type is written by the language's own name.
  - Refused, until something needs it: a program's name for the type, which reads as a bound.
  - Refused, until something needs it: a text as the parameter of a type; a parameter of any type that is compared, as Zig has it.
- **What is known as the program is compiled stands in `< >`, and what is not in `( )`**, for each function, those of [reflection](#reflection) too: `embed_text<"help.txt">()`, `f.attr<Range>()`. So a call shows which of its arguments are which, and a variable among the first is an error of one rule.
  - Refused: `embed_text("help.txt")`, where a rule that nothing shows refuses a variable; a parameter in `( )` with a mark, as [Zig](https://ziglang.org/documentation/0.17.1/#Compile-Time-Parameters) has it, a second way beside `< >`, which a call does not show.

**What runs then**

- **One function runs as the program is compiled or as it runs, by where it is called**, as in [Zig](https://ziglang.org/documentation/0.17.1/#Compile-Time-Expressions).
  - Refused: a mark on each function that may be called so, as Rust's `const fn`, which repeats what the call says: a signature shows effects, so one with none may, but for `unsafe` code that asks the system, and a binding beside the function, `comptime CHECKED = table()`, holds it to that.
- **A `comptime fn` runs in no program**, as `export comptime fn at_comptime() -> Heap` of `core`. It is called, and named, only in what the compiler computes, a closure there among it, and in the body of another `comptime fn`: anywhere else is an error. As C++'s [`consteval`](https://en.cppreference.com/w/cpp/language/consteval).
  - What the compiler computes is a `comptime` binding, a check, the condition of a `comptime if` and what a `comptime match` goes by, a field's default and what a marker is given.
  - It is a function of a module or of a type's own `impl`. The word is an error with `async`, `extern` or an effect, which run at no compile time, on a function of a trait or an effect, where the call does not say which runs, and on what the program is started by, `main` or a function under `@lang`.
  - Refused: a marker, `@comptime_only`, a second way beside a word that the language has; the call allowed anywhere, and an error where the program would run it, which is told far from its cause.
  - Cost: who takes the word to mean "may run at compile time", which any function may, writes one that no program can call. The error at such a call says so.
- **It ends, with the heap too**: one value takes 100,000,000 steps, 10,000 calls inside one another, 8 MiB of their locals and 1 GiB of the heap at most, and 128 others at most wait on it, whose trees and its own nest 16,384 levels together. More is an error at the value, the same on every machine.
  - Refused: a time, by which a fast machine alone compiles a program.
- **It has no effects**: calling a function that has any is a compile error, inside a `with` too. The same source gives the same program, and compiling a package touches nothing on the machine but the cache a missing package is fetched into.
  - Refused: effects that run as the program is compiled, where every dependency's build must be audited.

**With the heap**

```
comptime SQUARES: &[i64] = squares(Heap.at_comptime(), 5)?

comptime WORD_COUNT = {
    let heap = Heap.at_comptime()
    mut seen = Map<&Str, ()>.new(heap)
    for word in &WORDS { seen.insert(*word, ())? }
    seen.len()
}

comptime PORT = parse_port("8080")?     // may fail, and needs no heap

// Asks for the heap itself, so no program calls it.
comptime fn joined(words: &[&Str]) -> Result<&Str, OutOfMemory> from static {
    mut text = String.new(Heap.at_comptime())
    for word in words { text.append(*word)? }
    return text.move().into_box()?.leak()
}
```

- **`Heap.at_comptime()` gives a `comptime` value the heap**, by an ordinary call. It is a `comptime fn`, so what allocates says so where it is declared, by its `heap: Heap` or by the word `comptime`. A binding has neither a caller nor a signature, and says it by the call.
  - Refused: `comptime.heap` for any code that the compiler runs, by which a function allocates and its signature does not tell; a name `heap` that nothing declares.
  - Refused: `comptime X = fn(heap: Heap) -> T { … }`, which reads as a name for a function and is what the function returns; `comptime(heap: Heap) X = …`, which reads as a function; `comptime X fn(heap: Heap) -> T { … }`, a binding with no `=`; `= with heap: Heap { … }`, a second meaning of `with`.
- **No `comptime` value holds a `Heap`**, by itself or in a struct, a variant, an empty `Vec` or what it refers to: by the name of one, any function would allocate and none would say so.
- **A `comptime` value is what its expression gives, a `Result` too**: `comptime A = f()` holds the `Result`, and `comptime A = f()?` what is in it.
- **An error that [leaves it](#errors) is one of the compiler**, at the value's name, with a note at the `?` or the `fail`.
- **`return` in one is an error**, as `break` outside a loop is: there is no function around it. One that has its answer early is a function that the binding calls.
- **What it allocates ends with it**, but for what it refers to: `found.move().into_box()?.leak()` is the program's data, each block written there once, however many refer to it. That is what `leak` says as a program runs too, so one function serves both.
  - Refused: a function for compile time beside it, as Rust's [`const_make_global`](https://doc.rust-lang.org/std/vec/struct.Vec.html).
- **It holds no `Vec`, `Map` or `Box`**, whose destructor would free, as the program runs, what no allocator gave. What it refers to in the heap is of types that are `Copy`, or texts, as [all such data](#data-known-at-compile-time): an `Atomic` there would be changed in memory that is only read.

### Data known at compile time

```
comptime PRIMES: Array<u32, 4> = [2, 3, 5, 7]
comptime NAMES = ["red", "green", "blue"]

fn primes() -> &[u32] { &PRIMES }
fn weekend() -> &[Day] { &[.Sat, .Sun] }        // a constant in place
fn name(color: usize) -> &Str { NAMES[color] }

sort(&mut PRIMES)                               // an error: `PRIMES` never changes
```

- **`&NAME` of a `comptime` binding refers to the binding's own data**, and so do `NAME[i]`, `NAME.len()` and `for x in &NAME`, which copy nothing more than they read.
  - Refused: a copy lent, by which a function gives a table through a closure, or builds it on the heap.
- **Only where its type is `Copy`.** A value with a destructor would end once for each use, and an `Atomic` would be one place that every use changes, as [Rust](https://doc.rust-lang.org/reference/destructors.html#constant-promotion) has it of a value with neither a destructor nor interior mutability. A `&` to another is of a copy, which ends as any value does.
  - Cost: a plain struct needs `@derive(Copy)` to be lent for good.
- **A constant in place is lent for good too**: `&[1, 2]`, `&5`, `&Point(x: 0, y: 0)`. It is a literal, one with a `-` before it, a `comptime` binding's name, a struct, a tuple, an array or a variant of constants, or a `&` to one, of a type that names no type parameter.
  - So is a closure that captures nothing, and a function's name, which have nothing to copy or to end: `let f: &fn(i32) -> i32 = |x| x + 1`. One that uses an effect holds it as a capture, and one in a function with a type parameter is of a type that names it.
- **An operator and a call make no constant**: `&(a + 1)`, `&(1 / 0)` and `&f()` are of a value that ends with its statement, whatever they hold, so nothing is computed where a reference is taken, and nothing can fail there. Rust took them in and [had to narrow it](https://rust-lang.github.io/rfcs/3027-infallible-promotion.html), as a division by zero in a branch that never runs stopped the build.
- **A `&` to a value parameter of a generic is of a copy**, as its data would be each instance's own.
- **`&mut NAME` is an error**, and so is a method that takes `NAME` by `&mut`: it would change a copy that nobody sees. `mut mine = NAME` makes a copy to change, and `&mut [1, 2]` is a new value.
  - Refused: a warning, as Rust's [`const_item_mutation`](https://doc.rust-lang.org/rustc/lints/listing/warn-by-default.html#const-item-mutation), after which the change is still lost.
- **A `comptime` value may hold references** to texts, to other such data and to constants in place, and to a block of the heap that [its computing leaked](#comptime), and none to a `fn` or a `dyn`. One to a local of the run is an error that says what ended.
- **Whether two of them have one address is not said**, as of [Rust's constants](https://doc.rust-lang.org/reference/items/constant-items.html), so equal data may be written once.

### Files that become data

```
use core.embed.{embed_bytes, embed_text}

comptime HELP = embed_text<"help.txt">()                  // assets/help.txt

fn icon() -> &[u8] { embed_bytes<"icons/logo.png">() }    // the program's data: no file is read as it runs
```

- **`embed_bytes` and `embed_text` give what a file of the package holds, read as the program is compiled.** It is data, as `&NAME` of a `comptime` binding is: in the program once, however many calls name it, and not at all where no code that is reached does.
- **The files are those of `assets/`, beside `src/`, and a path starts there**, with a `/` between names on every system.
  - Refused: a path from the source file on, as [Rust](https://doc.rust-lang.org/std/macro.include_bytes.html) and [Zig](https://ziglang.org/documentation/0.17.1/#embedFile) have it, which breaks as the source moves, and by which only a read of all the code tells which files are the package's.
- **The path is of the package in whose source the call stands**, so a library embeds its own files and no others'. It is known there: a parameter of a generic is an error, as is a file that is not there, in a branch for another system too.
- **`embed_text` holds the file to UTF-8.** The bytes are the file's, with no line end changed, 256 MiB at most, and they stand at any address: what is read as larger numbers the program puts together.
- **No effect is asked for**, in comptime code or elsewhere, as the files are the package's as its source is: compiling still touches nothing else on the machine.

### Code under a condition

```
use core.build.test

@when(test)
fn sample(heap: Heap) -> Map { ... }            // there for the tests alone

@when(ROWS_MAX > 64)
fn spill(map: &Map) { ... }                     // by any `comptime` condition

fn enter(map: &Map) {
    spill(map)                                  // an error, whatever `ROWS_MAX` is
    comptime if ROWS_MAX > 64 { spill(map) }    // allowed
}
```

- **`@when(condition)` before an item says in which builds it is there, and all of it is checked in every build.** The condition is any `comptime` expression that is a `bool`. An item under one is named only where its condition is known to hold; anywhere else is an error, on every machine, as Swift has it of what a [system's version](https://docs.swift.org/swift-book/documentation/the-swift-programming-language/controlflow/#Checking-API-Availability) brings. So one check covers every combination, and none has to be tried.
  - Refused: Rust's [`#[cfg]`](https://doc.rust-lang.org/reference/conditional-compilation.html), where what is off is not read, so an error in it waits for the build that turns it on.
- **A condition is known in the item that states it, in the file that does, and in the branch of a `comptime if` or the arm of a `comptime match` that asks for it**, an `else` knowing that it does not hold.
  - What follows is told through `!`, `&&`, `||`, `is`, a module's `comptime` binding, an [option](#options), and `build.test`, `build.bench`, `target.os` and `target.arch`, each of which is one at a time. Any other expression holds where the same one is asked, name for name: `ROWS_MAX > 64` does not say `ROWS_MAX > 32`.
  - Sixteen names that lead one to another are followed, `target.os` as one of them, and what is past them is asked by its name. So is a binding that is written out by more than 256 facts, one counted wherever it stands. Of two conditions at once 16 such other expressions are told apart; past that, one is known under itself alone.
  - Refused: no bound, by which names in a circle would lead nowhere, and a few lines whose names double each time would keep a compiler busy for ever; a condition of flags alone, as Rust's, by which a number or a function of the program cannot ask; reasoning about numbers, whose limits nobody could tell from an error.
- **`build.test` and `build.bench` of `core` are whether the tests or the benches are built**, two `bool`s like any other: one stands in a condition, in plain code, in a default, in another binding. A file takes them by a `use`, `use core.build.test`, as it does `target`. At most one of them holds, so what both share is under `@when(test || bench)`.
  - Each is true in the whole of what `hype test` or `hype bench` builds, its dependencies among it, so an `export` item under `@when(test)` is for the tests of every package.
  - Refused: words that a condition alone knows, as Rust's [`cfg!(test)`](https://doc.rust-lang.org/std/macro.cfg.html), which no binding can hold; names that every file sees with no `use`, by which `for test in tests` would be [an error in every program](#enums); one type with the facts and the heap of the compiler in it, as the facts are of use while the program runs too.
  - Cost: a line in each file that asks, and a test can pass on code that no user runs.
- **Nothing tells whether code is run by the compiler**, as Zig's [`@inComptime`](https://ziglang.org/documentation/master/#inComptime) does: a function could give one result to a `comptime` value and another to the program.
- **There is no fact for what is alike in every build**: each is optimized, and each target has 64 bits and the low byte first.
- **An `impl` is there where all that its header names is**, and an inherent one may state more. An `impl` of a trait states none, nor does an item of a trait, so a bound never holds in one build and not in another.
  - Refused: a condition there, by which code that is checked once calls a function that is not there.
  - Cost: an `impl` for one build alone needs a type or a trait under that condition.
- **What the language names, `main` among it, takes no condition**, and the `@default` of an effect is there wherever the effect is. A test or a bench may take one: where it does not hold, it is not run.
- **A name is still declared once.** Two items of one name are an error, whatever their conditions, and what differs from system to system is one function with a `comptime match`.
  - Refused: a function for each system, as Kotlin's [`expect` and `actual`](https://kotlinlang.org/docs/multiplatform-expect-actual.html), by which a name has several places.
- **A whole file is under the condition of its first line, `@when(target.os == .Windows) module`**, after its doc comment.
  - Refused: a file's name, as Go's [`_windows.go`](https://pkg.go.dev/cmd/go#hdr-Build_constraints), a second way to say it.
- **No module stands inside a file.** Else a path in a `use` would not say which file.

### Names for types

```
comptime TyId = Id<TyKind>
pub comptime Area = &fn(Size) -> i64
comptime Size = (width: i64, height: i64)

fn kind(program: &Program, ty: TyId) -> TyKind
let first = TyId(index: 0)
```

- **A `comptime` binding of a module names a type as it names a value, and it is the same type, not a new one**: a `TyId` is taken wherever an `Id<TyKind>` is. A type told from another is a struct of one field. As in [Rust](https://doc.rust-lang.org/reference/items/type-aliases.html), [Kotlin](https://kotlinlang.org/docs/type-aliases.html) and [Go](https://go.dev/ref/spec#Type_declarations)'s `=`.
  - Refused: `type TyId = …`, a second way to name what is known at compile time, and a word that says an associated type in a trait and its impls.
- **Which binding is a type is told by names alone, before anything is computed**: one that states no type and whose first name is a type's, under any `&`, `*`, `[ ]`, `( )`, `fn` and `dyn`. `&LIMIT` is a value and `&Player` a type, and `()` is a value.
  - Refused: a type as a value that runs compute, as Zig's, by which a struct could not be read before the program is run.
- **It stands wherever the type would**: in a signature, a field, a generic argument, an `impl`. It makes a value, takes one apart, and stands before a dot, `TyId.first()`, `Tile.Wall`, with the arguments it holds, as `Self` does. One for what is no struct, no enum and no type with functions stands where a type does alone: a value of `comptime Pair = (x: i32, y: i32)` is written `(x: 1, y: 2)`. It is imported, seen and `@deprecated` as any item.
- **It has no parameters**, `comptime Table<T> = Map<Id<T>, T>`, until a program needs one.
- **It is declared in a module alone.** In a body a name stands for a type [that is read of another](#reflection), known by its traits, so a type written out there is an error.
- **An error says the type, `Id<TyKind>`, and not the name it was written by**, which would have to be carried through every type that is inferred. What it names is checked where it is declared, used or not.

### Reflection

```
fn debug<T>{Out}(x: &T) {
    Out.print(T.name)
    comptime for f in T.fields {                // a turn for each field, checked with its own type
        Out.print(f.name)
        debug(&x.${f.name})
    }
}

fn show<T>{Out}(x: &T) {
    comptime if T.is_number { print_number(x) } else { debug(x) }
}

trait Clone {
    fn clone(self: &Self) -> Result<Self, OutOfMemory> {
        match self {
            comptime for v in Self.variants {   // an arm for each variant; a struct has one
                v(a) => return v(comptime for f in v.fields { ${f.name}: a.${f.name}.clone()? })
            }
        }
    }
}
```

**What a type tells of itself**

| Of a type parameter | |
|---|---|
| `T.name` | its name |
| `T.fields` | its fields, each with `f.name`, `f.type`, `f.default` and `f.attr<X>()` |
| `T.variants` | its variants, each with `v.name`, `v.index`, `v.fields` and `v.attr<X>()` |
| `T.is_copy`, `T.is_enum`, `T.is_number` | what kind it is |
| `T.id` | a number of its own |

- **`T.variants` holds the variants of an enum, and of a struct or a tuple one**, with the type's name, its markers and its fields, so one body serves them all. `()` is the tuple with no fields. It holds none for any other type. `T.fields` holds the fields of a struct or a tuple, for a body that is of those alone, and none for a type with no fields; asked of an enum it is an error, as its variant says which fields a value has. Each reads the same in the body of a type with `Self`: `Self.fields`.
  - Refused: no variant of a struct, by which each derived function is written twice.
- **`T.is_enum` tells an enum of one variant from a struct**, where the two are written in different ways, as in a file.
- **`T.fields.len()`, `v.fields.len()` and `T.variants.len()` count them, and `v.index` is a variant's place among them**, from 0 in the order declared, each a `usize`. An enum whose variants change places has other indices, so what is written to a file takes a number of its own.
- **`f.default` is an `Option` of what a struct has where it leaves the field out**, a `comptime` value of the field's type, with the arguments of the struct's put in, and `comptime if f.default is Some(value)` binds it. So what reads arguments or a file fills in what the struct's own value would. It is read of a private field too, as its name is.
- **`T.id` is a `u64` that two types share only where they are one**, as Rust's [`TypeId`](https://doc.rust-lang.org/std/any/struct.TypeId.html), so a body that goes through a type which holds itself knows where it was. Another build may give another, so none is written to a file.
- **`comptime F = f.type` names a type**, and a type is written so wherever one is: `let y: F`, `F.default()`.
- **A field's description shows what it is and opens nothing**: `T.fields` gives each with its `name` and its `type` in any module, a private one among them, and `x.${f.name}` is there the error that `x.hp` is, as a paper for C++26 [parts private metadata from private data](https://isocpp.org/files/papers/P3587R0.html).
  - Refused: a private field read and no more, by which a loan of what a `Mutex` guards is had with no lock; an error at `T.fields`, by which a library's `Columns<Player>` takes only a type whose fields are all `pub`; private fields left out, which changes an equality without a word.
  - Cost: a generic function shows no private field of another module, whose type implements `Show` itself.

**A name that is put together**

```
struct Tracked<T> {
    comptime for f in T.fields {
        ${f.name}: f.type,
        ${f.name}_changed: bool,     // hp: i32 becomes hp: i32, hp_changed: bool
    }
}

fn mark<T>(of: &mut Tracked<T>) {
    comptime for f in T.fields { of.${f.name}_changed = true }
}
```

- **It has `${ }` in it, and no quotes.** In the braces stands the `name` of a field or a variant and nothing else, around them the letters of a name, and the pieces touch. So every name can be written, and a plain one has one spelling. One that comes out as a keyword is an error. Rust's unstable [`${concat(…)}`](https://github.com/rust-lang/rust/blob/main/src/doc/unstable-book/src/language-features/macro-metavar-expr-concat.md) is close.
  - Refused: a text in quotes, which looks as if any text were a name; `(a.name + b.name)`, which needs a sum of texts; backticks, as [Nim's](https://github.com/nim-lang/Nim/blob/devel/doc/manual.md#identifier-construction), which elsewhere allow any name.
  - Cost: a search for a name does not find where it is put together.
- **It stands where the name of a field is declared or given a value, where a [loop names a function](#reflection), and after a dot**: `x.${f.name}` is what `x.hp` is, of a value of any type that has the field, for who may see it, for what it lends and moves, and for a call, `x.${f.name}()` being a method's. As [C++26's](https://isocpp.org/files/papers/P2996R13.html) `x.[:member:]`.
  - After the name of a module it is an error, as what a file takes of another is told before a loop runs.
- **No type gets its name so**, as what a `use` names has to be there before a loop runs. A type is built by a generic struct and named by a [binding](#names-for-types), `comptime TrackedPlayer = Tracked<Player>`.

**Functions made by a loop**

```
impl<T: Copy> Vec4<T> {
    comptime for a in Self.fields {
        comptime for b in Self.fields {
            fn ${a.name}${b.name}(self: Self) -> Vec2<T> { Vec2(x: self.${a.name}, y: self.${b.name}) }

            comptime if a.name != b.name {
                fn with_${a.name}${b.name}(self: Self, by: Vec2<T>) -> Self { ... }
            }
        }
    }
}
```

- **`comptime for` and `comptime if` stand in an `impl` of a type and in a `trait`, and hold functions alone.** A function made so is as any other: checked, called and stored as if it were written, and an error in it says which turns made it. One of a trait is checked for each type that takes it, as `self.${a.name}` asks what `Self` holds.
  - An `impl` of a trait takes neither, as what it declares is the trait's to say, and an effect none.
- **Which functions there are is known before any is looked up, and hangs on no argument of a type.** So a loop goes through the fields of a struct that writes them out or the variants of an enum: `Self.fields`, or those of a type it names, `Vec4.fields`. A bound names no `f.type`, as it is read before the fields are.
  - Refused: names made when one is first asked for, by which what an editor lists and which two clash would hang on what was asked before; the text written out and read again, as by [Crystal's macros](https://crystal-lang.org/reference/latest/syntax_and_semantics/macros/index.html), whose errors are at lines that nobody wrote.
- **A condition there compares the `name`s that the loops give**, by `==` and `!=`, with `&&` and `||` between, as nothing is computed yet. What hangs on the build is [`@when`](#code-under-a-condition) before the function.
- **Two of one name are an error**, and so is one that is also written. The loops of one block take at most 10 000 turns, as those of a body.

**Choosing and unrolling**

- **`comptime for` in a body goes through the `fields` or the `variants` of a type alone**, of a parameter or of one that is named, `Vec4.fields`. In a struct it goes through those of its parameters. It is unrolled per type, and each iteration is checked with its own field type. No `break` or `continue` leaves it: which turns there are is settled before the program runs. The loops of one body take at most 10 000 turns, those of a loop inside another counted each time.
- **Every branch of a `comptime if` is checked, its moves and its borrows among it, and the chosen one alone is compiled**, as C++ does [outside templates](https://en.cppreference.com/w/cpp/language/if#Constexpr_if). So the code for each system is checked on every machine, and the branches give one type, as an `if`'s do. In a body that reflects and in a turn of a `comptime for` the chosen one alone is checked, as another may hold for no type but its own.
  - Refused: checking the chosen one alone everywhere, as Zig, where what is wrong for one system is found on it.
- **What `is` binds in the condition of a `comptime if` is a `comptime` value in the branch it guards**, so it stands in `< >` too. Where the condition does not hold, the names stand for nothing and that branch is not checked, as no value could be put in their place. They hold in no member of a struct, which is read as it is declared, before any condition has a value.
- **An `else if` after it is chosen as the program is compiled too**, in a block and in a list alike, as Nim's [`elif`](https://nim-lang.org/docs/manual.html#statements-and-expressions-when-statement) of a `when`; an `if` of the running program is written in the `else`'s braces.
  - Refused: `else comptime if`, as C++'s `else if constexpr`, where a word left out is an `if` of another time.
- **`comptime match` compiles the value of the arm it chooses, and checks every other's as a `comptime if` does.** Its patterns and guards are checked as any `match`'s, so every variant has an arm, whichever is chosen, as in Zig's [`switch`](https://ziglang.org/documentation/master/#switch) on a value known at compile time. An arm binds no name, no `comptime` stands among the arms, and it is an expression alone, in no list, until a program needs any of these.
  - Refused: a chain of `comptime if`, whose last `else` takes a variant added later without a word; a plain `match` that leaves arms uncompiled where its value happens to be known, as Zig's, one text with two meanings.
- **`comptime for` and `comptime if` stand in a list between commas too, where its items are named**: the fields of a generic struct, the fields of a struct's or a variant's value, and the arms of a `match`. As Dart's [`if` and `for` in a literal](https://dart.dev/language/collections) are elements of it.
  - What they hold is more of the list, and the list is checked once they are unrolled: a value still sets every field once, and a `match` covers every variant. The items of a branch that is not chosen are checked one by one, and are none of the list.
  - A call's arguments and an array take neither, as their items have no names, nor does a tuple's value, which would make a new type.
  - Refused: a value set field by field, as from Zig's [`undefined`](https://ziglang.org/documentation/master/#undefined), where a missed field is not found.

**A loop's variant**

- **`v(a)` as a pattern binds in `a` all the variant holds**, read by `a.${f.name}` for each `f` of `v.fields`, and `v(_)` matches the variant whatever it holds. Arms are made for each variant as by Zig's [`inline else`](https://ziglang.org/documentation/0.14.1/#Inline-Switch-Prongs).
  - It binds as the pattern that names every field does: what is copied, moved or lent by one is by the other. `a` alone is no value, and `a.${f.name}` is the field itself, through the reference where the pattern binds one.
  - So `v(a)` of a struct is an error where a field is private to another module, and of one with a destructor where it takes the value apart. `v(_)` is `_` there, and takes any.
- **`v(...)` is a value of the variant**, with every field named, one alone too, and empty parentheses where it has none.
  - Refused: `Eq` and `Show` of an enum written by the compiler, an exception to a derive being an ordinary trait.
- **After an arm of a loop's variant, or a whole loop, an arm no value reaches is no error**: `_ => false` after `v(b) => ...` has nothing left in a struct or an enum of one variant and is needed in every other. In a `match` written out it stays one.

**When it is checked**

- **A function that uses reflection is checked when a type is substituted, not where it is declared.** Ordinary generics with bounds are still checked at the declaration. It is one whose body asks something of a type parameter or computes something of one with `comptime`; its signature is checked where it is declared, as any function's. An error in its body names the types it was found with. A value of a parameter's type has the methods its bounds give before any of the type's own, and `T.checked_from(x)` is the number's where `T` is one.

### Derived types

```
struct Columns<T> {
    comptime for f in T.fields {
        ${f.name}: Vec<f.type>,     // hp: i32 becomes hp: Vec<i32>
    }
}

struct Networked<T> {
    net_id: u32,
    dirty: bool,
    comptime for f in T.fields { ${f.name}: f.type, }
}

impl<T> Columns<T> {
    fn new(heap: Heap) -> Self {
        Self(comptime for f in T.fields { ${f.name}: Vec.new(heap) })
    }
}

mut cols = Columns<Player>.new(heap)
cols.hp.push(100)?
```

- **A type cannot be changed after it is declared, and an attribute never changes one.** A new type is built from an existing one by a generic struct with `comptime for` and `comptime if` in its body, and an enum has none. Inside such a loop the name of a field is [put together](#reflection). Methods of the original type do not carry over.
- **A value is written as the type is, with the loop in its place**, as `new` above is. A `comptime` that starts an argument holds such fields, so a function takes a value picked by one in parentheses of its own: `f((comptime if DEBUG { 1 } else { 2 }))`.
- **`Self` is one type with its arguments**, in a value as where a type is written: inside `impl<T> Columns<T>`, `Self(...)` is a `Columns<T>` and of no other `T`.
- **Which fields the type has is known once each of its arguments is**: `Columns<Player>` has them wherever it is written, and a function over `Columns<T>` reaches them by reflection alone, `self.${f.name}`. Two fields of one name are an error.
- **The members are checked for each type of the struct**, and an error in one names the type. What a type may hold is told from the declaration: every field of a `Columns<T>` is taken to hold what a `T` holds, whichever `comptime if` picks.

### Attributes

```
struct Skip {}                                      // a marker is an ordinary struct
struct Range { min: i32, max: i32 }

trait Validate {
    fn valid(self: &Self) -> bool {
        comptime for f in Self.fields {
            comptime if f.attr<Range>() is Some(r) {
                let v = self.${f.name}
                if v < r.min || v > r.max { return false }
            }
        }
        true
    }
}

@derive(Validate)                                   // short for `impl Validate for Player {}`
struct Player {
    @Range(min: 0, max: 100) hp: i32,
    @Skip cache: Cache,
    name: String,
}

@deprecated("use `push`")                           // a marker the compiler knows
fn append(list: &mut Vec<i32>, x: i32) { ... }
```

There are no macros: comptime and attributes replace them. An attribute is a `@derive` or a marker, and neither rewrites the code it is attached to; what the compiler's own markers ask is held of it. `@when`, which is written as they are, is neither: it says [where an item is there](#code-under-a-condition). Behaviour is added around a function not by an attribute but by an ordinary function that takes a closure, so the effects stay visible:

```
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

**`@derive`**

```
trait SameFields {
    fn same(self: &Self, other: &Self) -> bool {
        comptime for f in Self.fields {
            if self.${f.name} != other.${f.name} { return false }
        }
        true
    }
}

@derive(SameFields)
struct Tower { level: u8, pos: Vec2 }
```

- **`@derive(Trait)` is short for an empty `impl Trait for T {}`**: the type gets the trait's default methods, which use reflection, so a custom derive is an ordinary trait. On a generic type the impl bounds each type parameter by the trait: `@derive(Eq) struct Pair<T>` is `impl<T: Eq> Eq for Pair<T> {}`, and has the type's own bounds beside, and a trait is given its arguments in both: `@derive(Has<i32>)` bounds `T` by `Has<i32>`. `Copy` is refused where a field is not copied.
  - Refused: a bound on each field's type, as precise as can be, which changes with a private field.
- **An impl that takes a default which reflects is checked for its type where it is written, called or not**: a field with no `Eq` makes `@derive(Eq)` an error. An impl over a type parameter is checked for each type it is used with.
  - Refused: a check at the first call, as Zig's, which leaves a wrong derive unseen.
- **The library's `Eq` and `Show` have such defaults**: two structs are equal where each field is, and `${tower}` is `Tower(level: 1, pos: Vec2(x: 1.0, y: 2.0))`. Two values of an enum are equal where they are of one variant and each field is, and its text is the variant as it is written after its enum, `Rect(w: 1.0, h: 2.0)`, `Circle(2.0)` or `Empty`, as Rust's derived [`Debug`](https://doc.rust-lang.org/std/fmt/trait.Debug.html) writes them. `Option` and `Result` have both this way, so an `assert` prints one.
- **A default's body sees the fields of `Self` as the module of the impl that takes it does**: a derive written beside its type may build and change it, where in any other function of another module a private field is [an error](#reflection), read or written. It holds for the fields of `Self` alone: what the body names besides is resolved in the trait's module.

**Markers**

- **A marker is an ordinary struct value attached to a field, a type, a function, a variant or a variant's field.** It does nothing by itself: reflection reads it. One without fields is written without parentheses, and what it is attached to has one of a type at most. Its value is a `comptime` value of the module it is written in, computed whether it is read or not.
- **`f.attr<X>()` is an `Option<X>` known as the program is compiled**, `None` where there is no `X`. `v.attr<X>()` reads that of a variant, and its fields' are read as any field's. `T.attr<X>()` reads the marker of a type, unless a bound gives `T` a function of the name.
- **A marker names what its module names, and nothing of the block or the type it stands in**: `Self` is an error there, and `Player.TOP` is written for `Self.TOP`. So one has one value, where a block of `List<T>` has a `Self` for each `T`.
  - Refused: `Self` where a block has no parameters, by which a parameter added to a type breaks its markers.
- **One that says nothing of what it is written on is an error that says where it stands**, and so is one written twice, two `@derive` aside: a second is left of an edit or a merge, and says nothing.

**The compiler's own markers**

| Marker | On | What it says |
|---|---|---|
| `@must_close` | a type, a type parameter, a trait | [a value is closed by a call](#destructors) |
| `@must_read` | a struct, an enum | a name of a value that nothing reads is [a warning](#syntax) |
| `@non_exhaustive` | an `export enum` | it may gain [variants](#enums) |
| `@sealed` | an `export trait` | its own package alone [gives it to types](#traits) |
| `@sealed` | an `export struct` with no field | its own package alone [builds one](#modules), and takes it apart |
| `@default` | the implementation of an effect | [`main` starts with it](#side-effects) |
| `@unsized` | a type parameter, a trait, an associated type | [a type of no size of its own](#destructors) is taken |
| `@exact` | a type parameter of a struct or an enum | its [lifetimes](#lifetimes) are exact |
| `@layout(c)` | a struct | [`unsafe` code relies on its layout](#unsafe-code) |
| `@lang(name)` | an item of the library | the compiler must find it, as `Option` or `Destroy` |
| `@prelude` | an `export` item of `core` | every file [sees it](#modules) with no `use` |
| `@intrinsic` | a function with no body | the compiler supplies it |
| `@instruction(spirv: "…", metal: "…")` | a `gpu fn` with no body | [what it is on a GPU](#functions-for-the-gpu) |
| `@uniform(flow: group)`, `takes`, `gives` | a `gpu fn`, but for the declaration in a trait | what of it [is the same for all threads](#functions-for-the-gpu) of a `group` or a `subgroup` |
| `@precise` | a `gpu fn` with a body | its operations on floats are [done as they are written](#functions-for-the-gpu) |
| `@inline`, `@cold` | a function with a body | hints of speed, that change nothing it does |
| `@panics_at_caller` | a function with a body or of a trait, no `gpu fn` | a panic in it names [its caller's line](#panics) |
| `@cases(100)` | a test | [how often it runs](#tests-and-benches) |
| `@deprecated("use `push`")` | what has a name of its own | a program should leave it |

- **One the compiler knows is written in lower case, any other with a capital**, so the spelling says who defines a marker: a word of the language, or a struct, which has a capital as every type.
  - What one of the first takes is a name, not fields: `@layout(c)`, `@derive(Eq)`; `@deprecated` takes a text and `@cases` a number. The compiler knows no other, so a misspelled one is an error, and one it gains later has the name of no program's.
  - Refused: a capital for all, as [Kotlin](https://kotlinlang.org/docs/annotations.html) and [C#](https://learn.microsoft.com/en-us/dotnet/csharp/advanced-topics/reflection-and-attributes/) have, where each is a class: here `@Derive(Eq)` would look like a struct's value and be none.
- **The `@lang` items of `core` are what the language names, and those of `std` what starts a program, gives memory, locks and runs the tests**, so [a package in its place](#packages) has them too. A program has one of each, whichever packages they are in: a second is an error that names the first.
  - Refused: the compiler finding library items by their path, as Zig finds `std.builtin`, which ties it to the library's files.
- **An `@intrinsic` function is the compiler's in any package that declares it**, and the compiler checks what the declaration says.
- **`@deprecated` stands on whatever has a name of its own**: a function, a type, a trait, an effect, a `comptime` binding of a module or of an `impl` block, a field, a variant. A function in an impl of a trait has the trait's name, and is deprecated there. Its text is a literal with no `${}` and not empty, so a reader is told what to use.
- **Each use of what is deprecated is a warning, in the package being built**, ``warning: `append` is deprecated: use `push` `` in an error's form, and the command goes on and ends as it would. No use in a dependency is told, as Cargo caps the lints of what [is not its own](https://rust-lang.github.io/rfcs/1193-cap-lints.html); nor one inside what is deprecated itself, an `impl` block of a deprecated type among it; nor the path of a `use`, which each use after it repeats; nor what a [name that is put together](#reflection) reaches, as a loop over every field asks for none by its name.

### Tests and benches

```
test "two and two are four" fn() { assert(add(2, 2) == 4) }

test "a file is moved" fn{Fs}(heap: Heap) { ... }

@cases(100)
test "a sum has no order" fn(a: i32, b: i32) { assert(add(a, b) == add(b, a)) }

use std.bench.{Bench, hidden}

bench "a key is found" fn(heap: Heap, bench: Bench) {
    let map = filled(heap, 1000)?
    bench.move().run(|| map.get(&hidden(7_u32)))?
}

bench "a list is sorted" fn(heap: Heap, bench: Bench) {
    bench.move().run_on(|| shuffled(heap, 1000), |list| list.as_mut_slice().sort())?
}
```

**Tests**

- **A test is an item of any module, beside the code it tests**, and stands in no other item. Every command checks it, `hype test` alone runs it, and no program holds it. It fails by a panic or an error, and the tests after it still run. `test` is a word of the language only at the start of an item, before a text, so a module `test` keeps its name, and so does [`build.test`](#code-under-a-condition).
- **What a test takes and uses is written as a function's, after its name, and `fn` always is**: `fn()` where it is given nothing. It may take what `main` may, `heap: Heap` and effects that have a `@default`, and values made by chance. It may be an `async fn`.
  - Refused: `test "a row is read" { … }`, a second way to write `fn()`; `test "a row is read"(heap: Heap)`, as [MoonBit](https://docs.moonbitlang.com/en/latest/language/tests.html), which leaves out the word that says what it is; `test(heap: Heap) "a row is read"`, by which the names stand in different columns; no parameters, as [Zig](https://ziglang.org/documentation/master/#Zig-Test), by which a heap comes from nowhere.
- **It states no result, and one that is written is an error**: an error that [leaves it](#errors) fails it, whatever its type. So a bare `return` ends one that has passed, and a `Result` that it ends in takes a `?`. `main` keeps its result, as what it returns is the program's status.
  - Refused: `-> Result<(), OutOfMemory>`, which seven tests of ten stated, and an `Ok(())` at the end for it alone.
  - Cost: in this a test is unlike a function.
- **An error is told where it left the test, and then the test's values end**, `src/main.hype:4:18: error: not right`. So the error may refer to them, and a test that fails still removes the folder it made.
- **Its name is a sentence, as no code calls a test**: a text of one line, not empty, with no `${}` and no `\`, one of a kind in its module, so what is written, what is printed and what `--only` takes are one text. It takes no name of the module's, so a function may have the same. In a path, as a debugger shows one, it stands in quotes, `world.map."a row is read"`.
  - Refused: a mark on a function, as Rust's, `@test fn a_row_is_as_wide_as_the_map()`, a sentence written as a name.
- **`@cases(100)` runs it a hundred times, each with other values**, which are its parameters, `test "an order reads back" fn(heap: Heap, order: Order)`: a type is made by `Made` and shown by `Show`, which `@derive` gives. One that fails is made smaller, and printed with each value by its name. As [jqwik](https://jqwik.net/docs/current/user-guide.html)'s `@Property(tries = n)`, and the parameters as Go's [`f.Fuzz`](https://go.dev/doc/security/fuzz/).
  - The number is `comptime`, from 1 on, and stands on every test that takes a value. It is an error on one that takes none and has no `{Random}`, as each run would be alike. A test takes no other marker but `@when`.
  - A value that holds to a rule is a type that is made to, with an `impl Made` of its own.
  - Refused: a function of the library over a closure, which could make nothing smaller, as a panic ends the process.
- **`Random` in a test repeats, marked or not**, and the cases are the same in each run, on every system: their numbers follow from the test's name. So a failure always comes again. `hype test --seed <n>` takes others.
  - Refused: the system's numbers, by which a test fails now and then, for whom did not cause it.
  - Cost: a test that passes finds nothing new by itself, and one of the system's own numbers cannot ask `Random` for them.
- **There is one `assert`, and it looks into the comparison written in it**: `assert(a == b)` that does not hold prints ``assertion `left == right` failed`` and both values, each evaluated once, and lent rather than given away. Swift Testing's [`#expect`](https://developer.apple.com/documentation/testing/expectations) and [pytest](https://docs.pytest.org/en/stable/how-to/assert.html) do so.
  - It does so for `!=`, `<`, `<=`, `>` and `>=` too, of whatever has the operator, a float among them. Any other condition, an `&&` of comparisons among them, panics with `assertion failed`.
  - A type with no `Show` is compared as well, and the panic names the type in the value's place, as a function of any `T` does that asks for no `Show`.
  - Refused: `assert_eq` and five functions like it for the other comparisons, as Rust and [`more-asserts`](https://docs.rs/more-asserts) have, where the shortest name says least and is reached for first.
- **`test_assert(condition)` is `assert` where the tests are built, and nothing anywhere else**: no other program evaluates the condition, a `hype bench` neither. It is a function of `core.panic`, which a file names by a `use`, and follows [`test`](#code-under-a-condition), true in the whole of what `hype test` builds. It is for what the code itself has to hold, as an order that was just made, where a check in each run costs too much. `assert` stays for what a caller may get wrong, and for what `unsafe` code rests on, which a program is not to ship without.
  - Refused: `comptime if test { assert(x) }` for each, which is three lines and may change what the program does.
  - Cost: what no test runs is never checked.
- **The condition of a `test_assert` is checked in every build and may change nothing around it**: it gives nothing away, takes no `&mut` and assigns to nothing of before, uses no effect and does not `return`, so a program does the same with it and without. What begins and ends within the condition may change, as a [paper on C++'s contracts](https://open-std.org/JTC1/sc22/WG21/docs/papers/2024/p3261r0.pdf) has it. So it is no value either, as what a value is called with is evaluated.
  - Cost: what changes behind a `&`, as an `Atomic`, or within a `fn` that it calls, is not seen.
- **`hype test` runs each test in a process of its own, with all its cases**; how, and what it prints, is in [the driver](../compiler/hype/testing/AGENTS.md#hype-test). With `hype`, a test that passed, that uses no effect but `Random` and of whose code nothing has changed is not run again, and is told as `ok (cached)`; `--rerun` runs it.

**Benches**

- **A bench has the rules of a test**: where it stands, its name, its `fn` with no result, its effects, that every command checks it and no program holds it. `hype bench` alone runs it. The tests and the benches of a module share their names, so one name says one thing in a path. It takes no marker but `@when`, and `bench` is a word of the language where `test` is.
- **The body prepares, and what `bench.move().run(|| …)` is given is timed.** What the closure returns counts as used, so the work stays. As Rust's [`Bencher::iter`](https://doc.rust-lang.org/nightly/unstable-book/library-features/test.html), and [MoonBit](https://docs.moonbitlang.com/en/latest/language/benchmarks.html), which has a call beside it for what stays.
  - Refused: a loop, as Go's [`b.Loop()`](https://pkg.go.dev/testing#B.Loop), for which the compiler needs a rule about that loop.
- **A bench takes one `Bench`, and `heap: Heap` where it needs it**, and no values made by chance, as one name would have the times of many inputs. `run` and `run_on` take the `Bench` itself, so a second call does not compile, and the bench is given with `.move()`.
- **What is timed does not wait**, as nothing waits in a plain closure. A bench may be an `async fn`, and wait as it prepares.
