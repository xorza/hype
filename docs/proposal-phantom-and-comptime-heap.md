# Parameters no field names, and a heap in comptime

Two small changes that do not depend on each other. The first, a type parameter that no field names and `@exact`, is
[in `DESIGN.md`](DESIGN.md#lifetimes). Facts are in
[the research](research/2026-12-23-phantom-parameters-and-comptime-heap.md).

```
comptime PRIMES = fn(heap: Heap) -> &[u32] {
    mut is_prime = Vec.new(heap)
    for _ in 0..1000 { is_prime.push(true) }
    mut found = Vec.new(heap)
    for n in 2_usize..1000 {
        if !is_prime[n] { continue }
        found.push(u32.from(n))
        mut multiple = n * n
        while multiple < 1000 {
            is_prime[multiple] = false
            multiple += n
        }
    }
    found.leak()
}
```

## 2. A heap in comptime

- **A `comptime` binding may be a function's body that is given the heap**, `comptime PRIMES = fn(heap: Heap) -> T { }`, as a test
  is, and its value is what the function returns. It takes `heap: Heap` and nothing else, and `uses` nothing. In a module and in a
  body alike. Refused: a heap that comptime code finds by a name, `comptime.heap`, a value from nowhere in a language with no global;
  every function that takes a `Heap` given one where it is called at compile time, by which one call has two forms; an allocator of
  its own type, by which a library over `Heap` is of no use there. A function with no parameter is an error, as a block says that.
- **What it allocates ends with it.** Nothing has to be freed that a program would not free: the machine's memory goes when
  the binding is computed, and the limits of steps and of memory hold as they do now.
- **`found.leak()` gives the values of a `Vec` on the `Heap` as a `&[T] from static`, and of a `String` as a `&Str from static`: the
  list is never freed, and none of its values ends.** That is one meaning at both times. As a program runs, the memory stays until
  its end; as it is compiled, what lives as long as the program is the program's data, so the block is written there, with the
  texts and the other leaked lists it refers to. The name says what it costs where it costs something. Refused:
  - `keep`, which hides that a program which calls it in a loop only grows.
  - A second function for compile time beside it, as Rust has
    [`const_make_global`](https://doc.rust-lang.org/std/vec/struct.Vec.html) beside `leak`. Rust's `leak` gives a `&mut [T]`,
    which data of the program cannot be; this one gives a `&[T]`, so nothing is left to tell the two apart.
  - A mark on a function that runs at compile time alone, `comptime fn`, as C++'s `consteval`. It spreads to each function that
    calls one and to each that is given one, "[a color](https://www.open-std.org/jtc1/sc22/wg21/docs/papers/2022/p2564r3.html)"
    that C++ had to change its rules for. `DESIGN.md` refuses it until a function needs it, and `leak` does not.
  - An array of a stated length alone, which takes a second run to learn how many there are.
  - Every block that the result reaches made data with no word, where a list that ends with the function is then lent by its result.
- **What a binding refers to in a leaked list is of a type that is `Copy`, or a text**, the rule that
  [data known at compile time](DESIGN.md#data-known-at-compile-time) has: an `Atomic` in it would be changed in memory that is only
  read. It is asked of the binding's type and not of `leak`, which a program may call on a list of `String`.
- **A `Vec`, a `Map` or a `Box` is no `comptime` value.** Its destructor would free, as the program runs, what no allocator gave, and it
  would be copied at each use. The same in C++, which took it out as too brittle, and in Rust, where it is an open question. A result
  that refers to a block that was not leaked is an error that names the binding and says so.
- **What is leaked is the same from build to build**: comptime code still sees no address as a number.

## What `DESIGN.md` changes

- "Comptime code has no effects and no `Heap`" becomes "no effects, and a `Heap` where a binding asks for one".
- "A signature shows effects and a `Heap`, so one with neither may": a function that takes a `Heap` may run at compile time too.
- "None to a block of the heap" becomes "to none but a block that was leaked".

## Work

Each item is in both compilers, with its cases in `tests/`.

3. **`comptime NAME = fn(heap: Heap) -> T { }`.** The parser tells it from a type by its body. The checker gives the binding the
   type the function returns, and the machine calls it with a `Heap`. The formatter and the editors' grammars read it. Cases: a
   `Vec`, a `Map` and a `String` used and ended; a use of what was freed; the limits; a second parameter; `uses`.
4. **`leak`.** `Vec.leak` and `String.leak` in `core`, which has no way yet to end a value without its destructor. The machine
   tells a leaked block from one not freed by a mistake, writes as much of it as the list has values, and has a result's links
   follow it as they follow a text: a block is written once, however many refer to it. An empty list is `&[]`. Cases: numbers,
   texts, a list of lists, two references to one block, one to its middle, a list not leaked, a list of `Atomic`, and the same
   function as the program runs.
5. **The first uses**: a table in the repository that is written by hand or built at each start and that comptime can now make.

## Decisions

- **`@exact` is an error by what the fields say, not by another mark**: a struct over a `Mutex[T]` may be marked, though the field has
  it so already. Refused: each mark tried without the others, a walk of every type for each, to find a word that only repeats.
