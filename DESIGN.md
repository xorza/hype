# Hyperion

File extension: `.hype`. Library type and function names in the examples are placeholders.

## Goals

- Safe, strictly typed, compiled.
- Fast compilation. Runtime speed grows with backend optimizations.
- If it compiles, it works: as many checks as possible at compile time.
- Comptime metaprogramming: inspecting types and generating methods.
- No global state.
- A signature shows everything a function can affect.
- Consistent syntax.
- All-in-one and very simple.

## Implementation

- Its own compiler and backend in a single executable, without LLVM.
- Written in Rust: a strict compiler catches errors by itself, and porting to Hyperion later is almost mechanical.
- No compatibility with Rust libraries.
- The standard library is not built into the compiler. It is fetched from a repository like any other package.

## Effects and resources

### Side effects

A function can affect only three things:

- its return value;
- data it received through `&mut`;
- the outside world, through effects declared in its signature after `uses`.

Reading the outside world also requires an effect. Effects are files, network, clock, random numbers, output.

```
fn total(items: &[Item]) -> i32                          // computes only
fn load(path: &Str) -> Result[Config, Error] uses Fs     // may read files
fn fetch(url: &Str) -> Bytes uses Net                    // may use the network

fn total(items: &[Item]) -> i32 {
    load("a.toml")                                       // error: total does not declare Fs
}
```

- A function may call only functions whose effects are included in its own.
- An effect is not a value: it cannot be stored in a field or captured by a closure.
- Trait methods can do only what the trait declares.
- A closure's effect set is inferred from its body.
- `main` declares the effects the program needs.
- An effect's implementation is replaced with a `with` block.
- A function with no `&mut` and no effects is deterministic: the same arguments give the same result.
- There is no `Cell` or `RefCell`: data can be changed only through `&mut`, so `&` means read-only. The only exception is the allocator.

```
trait Shape { fn area(self: &Self) -> f32 }    // no implementation can use the network

fn main() uses Fs, Net {
    let cfg = load("a.toml") else default_config()
}

with Fs = mem_fs(files) {
    let cfg = load("a.toml")?
}
```

### Allocators

There is no global allocator. The allocator is passed as an argument when a container is created, and the container remembers it: a value is freed automatically at the end of its block, and there is nowhere else to get the allocator from at that point. The heap comes into `main` as an argument.

```
fn main(heap: Heap) uses Fs {
    mut names = Vec.new(heap)        // Vec[String]: on the heap
    names.push(make_name(heap))      // no allocator needed when adding

    let arena = Arena.new(heap)
    mut tmp = Vec.new(&arena)        // Vec[i32, &Arena]: tied to arena
    mut ids = Vec.new(&arena)        // a second container on the same arena
}                                    // tmp and ids are freed before arena
```

- The allocator is part of the container's type: `Vec[T]` is on the heap, `Vec[T, &Arena]` is on an arena. This is how the compiler stops a container from outliving its arena.
- `Heap` takes zero bytes, so a heap container stores nothing. An arena container stores a reference.
- Memory can be allocated through `&arena`, because several containers live on one arena. Allocators are written in unsafe code.

### Destructors

Memory is freed automatically at the end of a block. Everything else is closed explicitly, so the code has no implicit effects.

- A destructor cannot have effects.
- A type whose cleanup needs an effect (a file, a socket) has no destructor. It is closed with an explicit call.
- An unclosed value of such a type is a compile error. `.drop()` is not allowed on it.
- `defer` postpones a call until the block exits, including exits through `?` and `fail`.

```
fn read(path: &Str) -> Result[Config, Error] uses Fs {
    let f = open(path)?
    defer f.close()
    parse(&f.read_all()?)
}

fn bad() uses Fs {
    let f = open("a.txt")?
}                                // error: f is neither closed nor passed on
```

### Unsafe code

- All language guarantees hold for code without `unsafe`. Inside an `unsafe` block the author is responsible for them.
- An external function is declared with the effects its author assigns to it. The compiler takes this on trust.
- A package must allow `unsafe` in its manifest (`unsafe = true`); otherwise it is a compile error. The manifests show which dependencies have to be trusted.

```
extern fn write(fd: i32, buf: *u8, len: usize) -> isize uses Out

unsafe {
    let p: *mut u8 = raw_alloc(64)      // raw pointers
    *p = 1
    write(1, p, 64)                     // external function call
}
```

## Basics

### Syntax

- There are no semicolons: a statement ends at the end of the line. A line continues if it ends with a binary operator, a comma or an open bracket, or if the next line starts with a dot.
- The last expression of a block is its value.
- A value cannot be lost silently: an unused result is a compile error. It can be discarded only explicitly, with `.drop()`.
- Names are always accessed with a dot.
- Generics are written in square brackets. Parameterized types are declared only as generics; functions over `Type` are for reflection and attributes.
- A fixed-size array is an ordinary generic, `Array[T, N]`. A slice is written `[u8]`, a literal `[1, 2, 3]`.

```
let total = price
    .scale(2)
    .round()

fn area(w: i32, h: i32) -> i32 { w * h }

names.insert(name.move(), 1).drop()      // the result is not needed
save(&item).drop()                       // the error is ignored, and that is visible

Vec.new(alloc)
Os.Linux
std.fs.read(path)

struct Pair[T] { a: T, b: T }
let v = Vec[i32].new(alloc)
let buf: Array[u8, 64] = Array.filled(0)
struct Grid { cells: Array[Array[u8, 8], 8] }
```

### Bindings

`mut` is the only word for mutability: before a name or after `&`.

```
let x = 5          // immutable
mut y = 5          // mutable
comptime N = 64    // computed at compile time, immutable

fn count(mut n: i32) -> i32
let (a, mut b) = pair
```

### Conditions and loops

`if` and `match` are expressions. There is no ternary operator.

```
let size = if n > 10 { "big" } else { "small" }

for p in &players { ... }
for i in 0..10 { ... }
while queue.len() > 0 { ... }
loop {
    let msg = next()
    if msg.done { break }
}
```

- No parentheses around the condition; braces are required.
- `loop` does not return a value.
- Loops have no labels. Nested loops are exited through a function with `return`.

### Modules

A file is a module. It does not need to be declared anywhere: the path in `use` matches the path to the file.

```
src/
  main.hype
  player.hype          // module player
  world/
    map.hype           // module world.map
```

```
use player.Player      // a single name: written as Player from here on
use world.map          // a module: written as map.load(...) from here on

pub struct Player { pub name: String, hp: i32 }     // hp is visible only inside the module
pub fn spawn(heap: Heap) -> Player { ... }
fn pick_name() -> &Str { ... }                      // only inside the module

comptime MAX_PLAYERS = 10      // allowed
mut counter = 0                // error outside a function
```

- There are no glob imports (`use world.map.*`), no renaming on import and no re-exports. Every name has one place of declaration and one spelling, so a plain search finds it.
- Everything is private by default. `pub` makes it visible outside.
- At module level the only allowed binding is `comptime`. This is what guarantees the absence of global state.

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

mut v = Vec.from(alloc, [1, 2, 3])
let first = &v[0]
v.push(4)                  // error: v is borrowed by first
print(first)
```

### Ownership

Ownership and borrowing work as in Rust. The model is proven and familiar to both people and agents.

Moving and copying are written explicitly wherever a variable is given away by value: in assignments, arguments and struct fields. A bare variable name means a copy and is allowed only for copyable types.

```
let n = count              // copy: a number
let b = a.move()           // move; a is no longer available
let c = b.clone()          // copy that allocates; b stays
let r = &b                 // borrow
let d = b                  // error: Player is not copyable

players.push(c.move())
big_table.drop()           // free memory before the end of the block
```

- `.drop()` destroys a value immediately. The variable is unavailable afterwards.
- `.move()` and `.drop()` are language operations and cannot be overridden. `.clone()` is an ordinary method the type implements itself.
- Copied automatically: numbers, `bool`, characters, `&T` references, and tuples and arrays of those. A struct is copied only with `@derive(Copy)`. `&mut T` is never copied.
- `.move()` is not needed for a temporary value or when returning from a function.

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

There is no lifetime syntax. The compiler infers lifetimes by these rules:

- Function: the result depends on all reference parameters.
- Method of a struct that owns memory: the result depends on `self`.
- Method of a view struct (only references and plain values): the result depends on what the struct refers to.
- Struct with references: one shared lifetime for all its references.

```
fn pick(a: &Str, b: &Str) -> &Str          // from a and b
fn name(self: &Player) -> &Str             // from self
fn first(self: &Vec[T, A]) -> &T           // from self: Vec owns its buffer, even on an arena

struct Parser { input: &Str, pos: usize }
fn next(self: &mut Parser) -> &Str         // from input

let a = p.next()
let b = p.next()                           // allowed: a is tied to input, not to p
```

## Types

### Structs and methods

Struct fields are always named: there is no `struct Meters(f32)` form. Methods are declared in an `impl` block. The `self` parameter is written with an explicit type, like any other. Type parameters are declared once per block. A trait is implemented the same way.

```
struct Player { name: String, hp: i32 }

impl Player {
    fn new(heap: Heap, name: &Str) -> Player { ... }     // no self: Player.new(...)
    fn name(self: &Self) -> &Str { &self.name }
    fn heal(self: &mut Self, amount: i32) { self.hp += amount }
    fn retire(self: Self) { ... }                        // takes the value
}

impl[T, A] Vec[T, A] {
    fn first(self: &Self) -> &T { ... }
}

impl Shape for Circle {
    fn area(self: &Self) -> f32 { 3.14 * self.r * self.r }
}
```

### Enums

```
enum Shape {
    Circle { r: f32 },
    Rect { w: f32, h: f32 },
    Empty,
}

let area = match shape {
    Shape.Circle { r } => 3.14 * r * r,
    Shape.Rect { w, h } => w * h,
    Shape.Empty => 0.0,
}
```

- Variant data is named fields only. There is no positional form `Circle(f32)`.
- The exception is the built-in `Some(x)`, `Ok(x)` and `Err(e)`.
- `match` must cover every variant; otherwise it is a compile error. Arms are separated by commas.

### Tuples

A tuple is a struct without a name. Fields are always named. Destructuring goes by name; order does not matter.

```
fn range(xs: &[i32]) -> (min: i32, max: i32)

let r = range(&xs)
print(r.min)
let size = (w: 800, h: 600)

let (min, max) = range(&xs)
let (min: lo, max: hi) = range(&xs)      // under different names
for (key, value) in &scores { ... }
```

- There are no unnamed tuples and no access by index (`.0`).
- Methods and traits cannot be added to a tuple: use a struct for that.
- Two tuples are the same type if their names, types and field order match.
- The empty `()` means "no value".

### Traits

As in Rust, without the complex parts.

- Included: methods, default implementations, bounds on parameters, associated types, operator overloading, `dyn`.
- Not included: specialization, generic associated types, `impl Trait` in arguments.

```
trait Shape { fn area(self: &Self) -> f32 }
fn total[T: Shape](xs: &[T]) -> f32
```

### Numbers

Overflow is always a panic, the same in debug and release builds. There are no implicit conversions.

```
let a: u8 = x + 10              // panic if the result does not fit
let b = x.wrapping_add(10)      // wrapping only explicitly
let c = i64.from(n)             // conversion only explicitly
```

### Strings

`Str` is built into the language: non-owning UTF-8, the type of a string literal. The owning `String` lives in the library and needs an allocator.

```
let s: &Str = "hello"
mut t = String.new(alloc)
```

### Closures

Rust syntax. Capture is by reference; `move` captures by value. `return` is not allowed in a closure: it always exits the function it is written in.

```
let bonus = 10
players.each(|p| p.hp += bonus)
```

## Errors

`Option[T]` and `Result[T, E]` are ordinary generics with no special notation. An absent value is written `None`. A success value is wrapped automatically; an error is returned with `fail`.

```
fn find(id: u32) -> Option[Player]

fn parse(s: &Str) -> Result[i32, Error] {
    if s.is_empty() { fail Error.Empty }
    42
}
```

`?` after an expression propagates the error or the absence upward. On an `Option` it works only in a function that returns `Option`. An error of a different type is converted by `?` automatically if the conversion is declared through `From`.

```
let dmg = world.find(id)?.weapon()?.damage

impl From[ParseError] for Error {
    fn from(e: ParseError) -> Error { Error.Parse { cause: e.move() } }
}
let n = parse_int(text)?         // ParseError becomes Error
```

`else` after an expression gives a default value or an exit. `catch` does the same for `Result` and gives the error a name. `if let` binds a value if it is present.

```
let w = player.weapon() else default_weapon()
let p = world.find(id) else { fail Error.NotFound }

let cfg = load(path) catch e {
    print(&e)
    return
}

if let p = world.find(id) { print(p.hp) }
```

A panic ends the program immediately, without stack unwinding; this simplifies the backend. It is the only thing a function can do without showing it in its signature. At compile time a panic becomes a compile error.

## Comptime

`comptime` appears in only three positions: a binding, `if`, `for`. A `comptime` value can be used in types; a `let` value cannot.

```
comptime MAX = 64
comptime table = build_table()

comptime if MAX > 32 { ... }       // the branch is chosen at compile time
comptime for f in fields { ... }   // the loop is unrolled at compile time

fn fill(buf: &mut Array[u8, MAX])

mut t = table                      // a mutable variable with a compile-time initial value
```

There are no macros. Comptime and comptime attributes replace them. An attribute is written with `@`.

```
@derive(Eq)
struct Player { name: String, hp: i32 }
```

## Not decided yet

- Whether comptime can create types or add fields to them.
- Closure types: closures that mutate captures or run once.
- Comptime details: reflection, what attributes can do, string interpolation.
- Threads: spawning as an effect, `Mutex`, whether async is needed.
- Backend: platforms after Linux, debug info.
- Packages: manifest format, version pinning.
- Tooling: formatter, tests, error format for agents.
