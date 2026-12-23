# Hype language probes (2026-12-23)

[Findings and recommendations](2026-12-23-language-audit.md). Each example is a separate package. The inputs are
small on purpose. The variants below change one thing at a time. All the checks used both `bootstrap check` and
`hype check`. Output is from both `bootstrap interpret` and `hype run`, in line order. A rejected example was only checked.

For a package next to `library/`, put the example in `src/main.hype` and use this `package.hype`. In the method
example, the part after `//- dep` goes in `src/dep.hype`. The test packages used distinct names and paths to the same
library. None enabled `unsafe` in its own code.

```hype
name = "audit.example"
allow_unsafe = ["hype.std"]
dependencies = (std: (path: "../library/std"))
```

## Reflection and the lock

The same loan read `42` and then `99`. No other thread ran. Direct access in
`fn inspect(m: &Mutex[i32]) -> i32 { m.value }` was rejected as private.

```hype
use std.sync.Mutex
use std.out.{Out, print}
fn inspect[T](x: &T) -> &i32 {
    comptime for f in T.fields {
        comptime if f.name == "value" { return &x.get(f) }
    }
    loop { }
}
fn main() uses Out {
    let m = Mutex.new(42_i32)
    let loan = inspect(&m)
    print(*loan)
    m.lock(|n| *n = 99)
    print(*loan)
}
```

## File ownership

Both providers have the same type. Each records the last number closed, initially zero. Only the first opened a
file. The output was `0 7`. Replacing the inner `with` by just `file.close()` gave `7 0`. No system file was opened.

```hype
use std.fs.{Fs, File, OpenMode}
use std.io_error.IoError
use std.string.String
use std.vec.Vec
use std.alloc.Heap
use std.sync.Atomic
use std.out.{Out, print}
use std.panic.panic
struct Fake { last_closed: &Atomic[i32] }
impl Fs for Fake {
    fn open(self: &Self, path: &Str, mode: OpenMode) -> Result[i32, IoError] { 7 }
    fn close(self: &Self, file: i32) { self.last_closed.store(file) }
    fn read(self: &Self, file: i32, into: &mut [u8]) -> Result[usize, IoError] { panic("read") }
    fn write(self: &Self, file: i32, bytes: &[u8]) -> Result[(), IoError] { panic("write") }
    fn is_folder(self: &Self, path: &Str) -> Result[bool, IoError] { panic("folder") }
    fn list(self: &Self, heap: Heap, path: &Str) -> Result[Vec[String], IoError] { panic("list") }
    fn make_folder(self: &Self, path: &Str) -> Result[(), IoError] { panic("make") }
    fn remove(self: &Self, path: &Str) -> Result[(), IoError] { panic("remove") }
    fn real_path(self: &Self, heap: Heap, path: &Str) -> Result[String, IoError] { panic("real") }
}
fn main() uses Out {
    let a = Atomic.new(0_i32)
    let b = Atomic.new(0_i32)
    with Fs = Fake(last_closed: &a) {
        let file = File.open("test", OpenMode.Read) catch _ { return }
        with Fs = Fake(last_closed: &b) { file.close() }
    }
    print("${a.load()} ${b.load()}")
}
```

The output was also `0 7` with the following body, in which the first provider was gone before the second ran.

```hype
fn main() uses Out {
    let a = Atomic.new(0_i32)
    let b = Atomic.new(0_i32)
    let file = with Fs = Fake(last_closed: &a) {
        File.open("test", OpenMode.Read) catch _ { return }
    }
    with Fs = Fake(last_closed: &b) { file.close() }
    print("${a.load()} ${b.load()}")
}
```

## Implicit cleanup

Output was `on drop`. The explicitly parenthesized call `(self.send)()` gave the same result.

```hype
use std.out.{Out, print}
use std.ops.Destroy
struct Event { send: &fn() }
impl Destroy for Event {
    fn destroy(self: &mut Self) { self.send() }
}
fn quiet(e: Event) { }
fn main() uses Out {
    quiet(Event(send: || print("on drop")))
}
```

## Clock

Both checkers accepted this function. Replacing the import by `use std.clock.Clock` and the body by
`Clock.now().ns` required `uses Clock`. Adding it passed. This was a check alone.

```hype
use std.platform.system
fn read() -> i64 { system.now_ns() }
```

## A callback with an effect list

Output was `also Out`. The type names the implementation the caller supplies. It leaves out what the closure
brought with it.

```hype
use std.out.{Out, print}
use std.clock.Clock
fn invoke(f: &fn() uses dyn Clock) uses Clock { f() }
fn main() uses Out, Clock { invoke(|| print("also Out")) }
```

## A view with owned storage

This passed. Removing `from self` from `cached` failed because the compiler treated the type as a view.
The two calls to `word` were allowed together.

```hype
use std.vec.Vec
struct Reader { text: &Str, cache: Vec[u8] }
impl Reader {
    fn cached(self: &Self) -> &[u8] from self { self.cache.as_slice() }
    fn word(self: &mut Self) -> &Str { self.text }
}
fn twice(r: &mut Reader) -> bool {
    let a = r.word()
    let b = r.word()
    a == b
}
```

## Method lookup

Output was `1`. Adding just `impl Point { pub fn score(self: &Self) -> i32 { 2 } }` in `dep` changed it to `2`.

```hype
use dep.{Point, point}
use std.out.{Out, print}
trait Count { fn score(self: &Self) -> i32 }
impl Count for Point { fn score(self: &Self) -> i32 { 1 } }
fn main() uses Out { print(point().score()) }
//- dep
pub struct Point {}
pub fn point() -> Point { Point() }
```

## Iteration

Output was `1` and then `0`. Writing `Both(n: 2).into_iter()` as the loop input produced only `0`.

```hype
use std.iter.{Iterator, IntoIterator}
use std.out.{Out, print}
struct Both { n: i32 }
impl Iterator for Both {
    type Item = i32
    fn next(self: &mut Self) -> Option[i32] {
        if self.n == 0 { return None }
        self.n -= 1
        self.n
    }
}
impl IntoIterator for Both {
    type IntoIter = Both
    fn into_iter(self: Self) -> Both { Both(n: 1) }
}
fn main() uses Out {
    for n in Both(n: 2) { print(n) }
}
```

This separate package passed until a function tried `for i in Wrong() { }`. That failed at the loop.

```hype
use std.iter.IntoIterator
struct Wrong {}
impl IntoIterator for Wrong {
    type IntoIter = i32
    fn into_iter(self: Self) -> i32 { 0 }
}
```

## Constant in a pattern

Output was `42`. The binding inside `Some` hid the outer constant.

```hype
use std.out.{Out, print}
comptime LIMIT = 1_i32
fn main() uses Out {
    let x = Some(42_i32)
    if x is Some(LIMIT) { print(LIMIT) }
}
```

## Tuple cleanup

Output was `21`. The field `a` was destroyed before `z`.

```hype
use std.out.{Out, print}
use std.ops.Destroy
use std.sync.Atomic
struct D { n: i32, state: &Atomic[i32] }
impl Destroy for D {
    fn destroy(self: &mut Self) { self.state.store(10 * self.state.load() + self.n) }
}
fn main() uses Out {
    let s = Atomic.new(0_i32)
    let t = (z: D(n: 1, state: &s), a: D(n: 2, state: &s))
    t.drop()
    print(s.load())
}
```

## Cleanup on failure

This passed. Replacing the whole `catch` expression with `validate(&f)?` failed at the error exit.
Adding `defer f.close()` before that version failed at the deferred close because the success path had
already transferred ownership.

```hype
use std.fs.{File,Fs}
fn validate(f: &File) -> Result[(), i32] { fail 1 }
fn transfer(f: File) -> Result[File, i32] uses Fs {
    validate(&f) catch e {
        f.close()
        fail e
    }
    f
}
```

## Further checks

| Input | Observation |
| --- | --- |
| `Handle[@unsized A, @unsized B]` with fields `a: &A` and `b: &B` | `Handle[fn() uses dyn Out, dyn Named]` required `Named` to be an effect. `Handle[(fn() uses dyn Out), dyn Named]` accepted the trait. |
| `fn first() -> Label` ending in `a[0].move()` on an owned two-element array of noncopyable labels | Rejected. The diagnostic said the array ends as a whole. |
| `v[0].move()` on a `Vec[i32]` | Rejected even for a copyable element. The place is behind a reference. |
| `impl Copy for P { }` on `struct P { x: i32 }` | Allowed two bare copies of the same binding. |
| `if s is Some(_) { print(&s) }` on a local `Some(String.from(heap, "hello"))` | Printed `Some(hello)`. Testing the tag preserved the noncopyable payload. |
| A function returning `Result[i32, i32]` with tail `Err(1)` | Rejected. Binding `let e: Result[i32, i32] = Err(1)` then returning `e` printed `Err(1)` in the caller. |
| `defer take(give()?)` and `defer sink(fail 1)` in fallible functions | Both rejected because the argument would leave the deferred call. |
| `defer f.close()` followed by `f.close()` on a file | Rejected at the deferred use. |
| `fn ignore(f: fn()) { }` and a separate `fn two(f: fn())` calling it twice | Ignoring the callback passed. The second call failed because the first had moved it. |
| `comptime TOTAL = Atomic.new(0_i32)` and a function returning `TOTAL.add(1)` | Two calls printed `0` and `0`. No shared counter persisted. |
| `f64.parse` on `"1.5"`, `"1e2"`, `"1.5e2"`, `"1"` | `Ok(1.5)`, `Ok(100.0)`, `Ok(150.0)`, `Ok(1.0)`. |
| `1.0_f64 / 0.0` and `i32.checked_from(0.0_f64 / 0.0)` | `inf` and `None`. |
