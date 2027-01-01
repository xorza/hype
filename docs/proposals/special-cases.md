# What the compiler knows by name

Each function, type and rule that the compiler treats in its own way, read anew on 2027-01-01, held to [`DESIGN.md`](../DESIGN.md#implementation), "The compiler treats no name in its own way where a rule for all would do". Read off `compiler/hype/sema`, and tried on packages outside the library where it says so. The bootstrap was not read, and has to follow each change. What stands under "Decided by the user" is decided, and each item of "To mend" names a pick.

## To mend

2. **A number has `Show` and `Parse`, and an integer `Hash`, known by name with no impl.** *Pick:* impls written in Hype for every `Number` and every `Integer`.

## Decided by the user

6. **`Box` alone is reached through with nothing written**, `b.name`, and goes where one of its `dyn`, `fn` or slice is expected, until a second such type is wanted. It is the clearest breach of the rule. For that day: a marker on a struct that says which field it is reached through, by which no code runs; it has to cover raw pointers, and who may change what is behind them.
  - Refused: a trait, as Rust's [`Deref`](https://doc.rust-lang.org/std/ops/trait.Deref.html), whose calls no line shows.
8. **`assert` and [`test_assert`](gpu-fn.md) look into the comparison written in them, and no other function does**, as `DESIGN.md` says why.
  - Refused: a parameter that takes an expression apart, for any function, a small macro system for one use.

## To stay, and why

- **`Option` and `Result`**, by `?`, `else`, `catch`, `fail`, and `Some` or `Ok` with no dot and no `use`. An error is handled in one way everywhere. `return v` gives an `Ok(v)` in a function that returns a `Result`, and in no other. Rust's trait for `?` on other types is [still unstable](https://doc.rust-lang.org/std/ops/trait.Try.html). What turns one error into another, `From`, is open to all.
- **The traits behind syntax**: `Add` and the other operators, `Eq`, `Ord`, `Index`, `Iterator`, `Destroy`, `Show`, `View`, by which a `&Vec<T>` goes where a `&[T]` is stated, and `Range` for `a..b`. Any type may have them. A list in parentheses, `g[(y, x)]`, is an [`Index` of an array](../DESIGN.md#syntax), for any type too. The numbers have the operators' from the language, as the operation is an instruction.
- **`Copy`, `Send` and `Sync`** are derived from what a type holds, which no body can say, and the last two alone follow a `+`. Any type may state them.
- **`Fmt`**, a text with `${ }`: it refers to the values of its literal, so no field holds one. Any function may take it.
- **`.drop()`, `.move()` and `.await()`** are forms of the language that look like methods.
- **`T.name`, `T.fields`, `T.variants` and the like** read a type, in any package.
- **`Heap`, the bench's timer and a test's cases**, which `main`, `test` and `bench` are given. No `comptime` value may hold a `Heap`, and one asks for it by a `comptime fn` of `core`, a word that is open to any package. An effect it starts with is open to all, by `@default`.
- **What runs a program**, the `@lang` functions of `std` that start it, give memory and start threads, and for a program without `std` two of `core`: a lock, and an allocator that has no memory to give.
- **`core` and `std`**, as their text is the compiler's: `core` is in every package, and `std: Compiler` names the other. A package of either name in the workspace of what is built takes its place.
- **The 18 names that a file sees with no `use`**, which `@prelude` marks in `core` alone, as `DESIGN.md` says why.
- **`@intrinsic` functions with no body**: any package may declare one, and it was tried. Those with a body, the vector ones and `mul_wide`, are of `core` alone, as nothing elsewhere holds the body to what the instruction does.
- **What [`gpu fn`](gpu-fn.md) will bring**: the word, the markers of its five stages, the types whose values only a GPU has, and the parts of a vector, `v.xyz`. Each has its reason there.
- **`target_os` and `target_arch`** are known by name in a condition, `@when`, which is answered before any function is run.

## Decisions

- **A number literal that a method is called on states its type**, `2.0_f64.sqrt()`, where `sqrt` and the other functions of the compiler once took it from the place of the result, and `abs` and `pow` beside them did not. One rule holds for every method, as in Rust.
- **An `UnsafeCell` is never `Sync`**, as Rust's, where a struct of `Sync` fields is so by itself: a package's cell for one thread, made with an honest `unsafe`, would else be shared by threads in safe code, and nothing would tell of it.
- **The marker of item 4 is `@must_read`**, and not `@must_use`: a value with no name is used already or an error, of any type, so what is left to ask is that its name is read. One wording tells of every type.
- **`@panics_at_caller` moves the panics that hold a caller to something, and leaves overflow, division and memory at their own line.** Rust's moves each that is made by a call and none that an operator makes, by which `a[i]` in such a function names the function's own line: here the index is what the caller gave.
- **A check in such a function stays one instruction of the IR**, and its line is read off the chain of what it was put into. Where it stays a function of its own, the check becomes a call as code is made. A branch and a call for each from the start cost the compiler 5 to 8% of its time.
- **Of the traits behind syntax, `Index` and `IndexMut` alone may be marked**, as the compiler calls the functions of the others from no line that a program wrote.
- **A bound tells two impls apart where the last of their two packages knows that it never holds**, by the placement of impls: no other may write the one that is missing. What is only so for now is an error of its own, which names that. The same test picks the impl, so the solver has one rule.
- **A type parameter has the methods of an impl for every type**, after those of its bounds. Without it `fn f<I: Iterator>(i: I)` could not call `i.into_iter()`, which the compiler gave by a case of its own.
- **A trait that only its own package gives to types is marked `@sealed`**, and any package may mark one. The compiler counts on a `Number` being a number, and an impl elsewhere would break that; a rule for its three names would be one more special case. Rust writes the same by a private trait beneath a public one, and has [a word for it in the making](https://rust-lang.github.io/rfcs/3323-restrictions.html).
- **The functions of numbers stand in blocks of a group, `@lang(number)`, `@lang(integer)` and `@lang(float)`**, and a parameter bounded by the group's trait has them. In the trait itself each would need an impl for every width.
- **`<` of a parameter that is a number is the type's own**, so generic code over floats can compare. `Ord` promises an order of all values, which a NaN breaks, and stays refused to floats.
- **`Float` of `core.number` takes the place of `FloatPart` of `core.simd`**: each float is a part of a vector, so the two said one thing.
- **A count of bits is one instruction of any integer**, which gives a `u32`. Made of conversions for the type at hand, it could not stand in a body whose type is a parameter.
- **The conversions are functions of `core`, `T.from`, `T.checked_from` and `T.wrapping_from`**, each bounded by what it takes. `from` takes a `ToNumber<T>`, sealed, so that `u32.from('a')` needs no second function. Swift has the same as [initializers of `BinaryInteger`](https://developer.apple.com/documentation/swift/binaryinteger), and Rust's `num` as [traits](https://docs.rs/num-traits/latest/num_traits/cast/index.html).
  - An argument of a wrong type is told as an unmet bound, with no wording of its own.
