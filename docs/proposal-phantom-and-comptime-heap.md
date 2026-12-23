# Parameters no field names, and a heap in comptime

A type parameter that no field names and `@exact` are [in `DESIGN.md`](DESIGN.md#lifetimes), and so is
[a `comptime` binding that is given the heap](DESIGN.md#comptime). Facts are in
[the research](research/2026-12-23-phantom-parameters-and-comptime-heap.md).

```
comptime PRIMES = fn(heap: Heap) -> &[u32] {
    mut is_prime = Vec.new(heap)
    for _ in 0_u32..1000 { is_prime.push(true) }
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

- "None to a block of the heap" becomes "to none but a block that was leaked".

## Work

Each item is in both compilers, with its cases in `tests/`.

4. **`leak`.** `Vec.leak` and `String.leak` in `core`, which has no way yet to end a value without its destructor. The machine
   tells a leaked block from one not freed by a mistake, writes as much of it as the list has values, and has a result's links
   follow it as they follow a text: a block is written once, however many refer to it. An empty list is `&[]`. Cases: numbers,
   texts, a list of lists, two references to one block, one to its middle, a list not leaked, a list of `Atomic`, and the same
   function as the program runs.
5. **The first uses**: a table in the repository that is written by hand or built at each start and that comptime can now make.

## Decisions

- **`@exact` is an error by what the fields say, not by another mark**: a struct over a `Mutex[T]` may be marked, though the field has
  it so already. Refused: each mark tried without the others, a walk of every type for each, to find a word that only repeats.
- **The function of a `comptime` value states its result and no type stands after the binding's name**, `comptime A: T = fn(heap: Heap) -> T`,
  which would say one thing twice. Nor a `from`, as what it returns can refer to nothing but the program's data.
- **The parser of the editors' grammar is generated once, with the last change of the syntax**, as each is 14 MB in the history. The machine
  that did this work has the CLI of tree-sitter 0.26.9 and `check_grammars.py` names 0.27.3, which this work may not install: the older one's
  parser is committed, and `tree-sitter generate --js-runtime native` by 0.27.3 in the four grammars is left to do.
