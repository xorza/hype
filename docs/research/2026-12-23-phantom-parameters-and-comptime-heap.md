# Parameters no field names, and a heap in comptime: facts (2026-12-23)

What `@exact` and a `comptime` binding that is given the heap rest on, in [`DESIGN.md`](../DESIGN.md). Each names its source; nothing here is a decision.

## A type parameter that no field names

- **Rust makes it an error and asks for a field of `PhantomData<T>`**, whose type says how `T` is held: `PhantomData<T>`,
  `PhantomData<*const T>`, `PhantomData<fn(T)>`, `PhantomData<Cell<&'a ()>>` each mean another thing for lifetimes, `Send` and
  drop ([the table](https://doc.rust-lang.org/nomicon/phantom-data.html)).
- **Why it is an error**: "there is no default that is always correct but invariance, and invariance is typically too strong", and
  marks for variance were "notoriously hard for people to understand"
  ([RFC 738](https://rust-lang.github.io/rfcs/0738-variance.html)).
- **Kotlin writes variance on the parameter**, `in` and `out`, and a parameter with neither is
  [invariant](https://kotlinlang.org/docs/generics.html#declaration-site-variance).
- **Hype accepts one today and takes it as covariant.** `DESIGN.md` says nothing of it. In the repository they are `BitSet`, `Id`,
  `IdList`, `Ids` and `SideTable` of `collections`, and `Atomic`.
- **So a struct that hides a `T` behind a `*mut u8` is unsound with nothing to show it.** `struct Slot[T] { at: *mut u8 }` with a
  `set(self: &Self, x: T)` takes a `&` to a local where `T = &i64`, and the executable reads it after its block. The `unsafe` in its
  body is right for any one `T`.
- **One field of the repository is there for its type alone**: `replaced: Array[*mut T, 0]` of `Mutex`, which makes it invariant.
- **Measured: such a parameter taken as invariant changes nothing that is written now.** With the rule put in the compiler in Hype,
  the workspace checks with no error, the 298 cases of `tests/run` and `tests/check` print the same as before, and the
  `Slot` above is an error.

## A heap in comptime

- **The machine that runs comptime code has a heap already.** It allocates and frees, holds at most 1 GiB, and tells a use of what was
  freed. What keeps a program from it is that no `Heap` value reaches comptime code. With one made by `unsafe` code, a `Vec`, a
  `Map`, a `String` and `"${x}"` ran in both compilers with no change to them.
- **Measured: a sieve of the primes below 200 000 in a `Vec`** took 1.8 s of `hype check`, inside the limit of 100 million steps.
- **A result that points into a block is "the compiler does not check this yet"** in both compilers.
- **C++20 lets a constant evaluation allocate what it frees before it ends**
  ([P0784R7](https://www.open-std.org/jtc1/sc22/wg21/docs/papers/2019/p0784r7.html)): "transient" allocations. One that outlives it
  was in earlier versions of the paper, with a mark in the destructor, and was taken out as "too brittle".
- **C++26 copies what is left into the program instead**: `define_static_array(r)` gives a `span<T const>`
  ([P3491R3](https://isocpp.org/files/papers/P3491R3.html)). Its elements are "structural" types, which leaves out `string_view`,
  `span` and `optional`, and [a pointer to a literal](https://quuxplusone.github.io/blog/2026/04/24/define-static-array/).
- **Rust, on nightly, does it by a method**: `const X: &'static [u32] = { let mut v = Vec::with_capacity(6); ...; v.const_make_global() }`,
  [merged in January 2026](https://github.com/rust-lang/rust/pull/147893). The operation under it makes a block "immutable global
  memory", and "[at runtime, it does nothing](https://doc.rust-lang.org/core/intrinsics/fn.const_make_global.html)". A block that
  is in the result and was not made global is an error. Its reviewer held it to be
  "[conceptually quite different from `leak`](https://github.com/rust-lang/rust/pull/147893)", and it asks that `T` cannot be
  changed through a `&`; Rust's `leak` gives a `&mut [T]`.
- **A function that runs at compile time alone is a "color"**: in C++ such a one could be called by its like alone, so that "algorithms
  are basically unusable with the consteval rules we have", until callers became so with no word
  ([P2564R3](https://www.open-std.org/jtc1/sc22/wg21/docs/papers/2022/p2564r3.html)).
- **What made it hard there is a block that can still be written**: a `*mut` in a constant is
  [one place for every use of it](https://github.com/rust-lang/rust/issues/129233), and a `Vec` in one would free at run time what
  no allocator gave ([the open question](https://github.com/rust-lang/const-eval/issues/20)).
- **Zig has no allocator for comptime**; [the request](https://github.com/ziglang/zig/issues/1291) is open.
