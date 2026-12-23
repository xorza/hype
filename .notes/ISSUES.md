# Open issues

- The `run` and `run_native` tests of the `driver` in Rust take about 1.5 seconds each, over the second a test may take: each
  is 400 runs of the compiler, which checks the whole library in every one.
- `cargo gate-self` takes 40 seconds on a high-end x86-64 laptop, over the 30 a suite may take, 7 of them for the tests of
  the repository's packages. It is bound by the processor: the compiler in Hype, whose code is not optimized, compiles
  itself for each target and checks the library again for every executable.


- `editors/check_grammars.py` fails 8 files: the grammars of a `.hir` and a `.mir` do not read a function's full name,
  `corpus.lib/main.f` or `main.<main.Loud as main.Destroy>.destroy`, as in `tests/check/tests.hir` and `tests/mir/effects.mir`.
- A pattern that names a `comptime` binding in scope, `x is .Variant(variant: ABSENT, ..)`, binds a new `ABSENT` that every
  value matches, and nothing says so.
- Reflection can lend the private value of a `Mutex[i32]` as an ordinary `&i32` outside the lock. The same
  [reference](research/2026-12-23-language-cases.md#reflection-and-the-lock) reads different values across a call to `lock`.
- A [file](research/2026-12-23-language-cases.md#file-ownership) opened under one `with Fs` can be closed through another,
  even after the first implementation has gone away. `Child` also uses the current `Processes` for handles from `start`.
- `Fs.open` returns an ordinary `i32`. A caller can leave it unclosed or pass it to `Fs.close` more than once.
- A [destructor](research/2026-12-23-language-cases.md#implicit-cleanup) can write to `Out` through a stored `&fn()`.
  A function with no declared effects can perform that write by letting its parameter go out of scope.
- Safe public functions in `std.platform` read the clock and perform file and process operations without the
  corresponding effects. They also expose mutable runtime state through `system.shared_word`.
- An `IntoIterator` impl with `IntoIter = i32` checks until used in a loop. A type that implements both iteration
  traits can give [different sequences](research/2026-12-23-language-cases.md#iteration) in a loop and through `into_iter()`.
- Adding an inherent method can [change an existing call](research/2026-12-23-language-cases.md#method-lookup) to a
  trait method into a call to the new method without a diagnostic.
- `proposal-packages.md` says both that two repositories declaring the same package name fail the build and that
  the higher version wins silently. The unsafe grant identifies a dependency by that name alone.
- `DESIGN.md` describes a receiver that owns storage as borrowing from `self`. Both compilers treat a struct
  with a `Vec[u8]` and a `&Str` as a [view](research/2026-12-23-language-cases.md#a-view-with-owned-storage).
- The [ownership rules](../DESIGN.md#ownership) allow moving an element and require `@derive(Copy)` for a struct.
  Both compilers reject moving an array element and accept a handwritten `Copy` impl.
- The [language examples](../DESIGN.md) use `else` on a `Result`, name the sole field of `Error.Parse` at construction
  and decrement the unsigned depth of `crawl` at zero. The list of known attributes omits `@non_exhaustive`.
- `DESIGN.md` states the overflow and division panic rules without limiting them to integers, and describes a float
  as taking both a point and an exponent or neither. The parser accepts either alone.
- The destructor of `Inherited` in `platform.windows_child` closes system handles. Destructors in the run cases,
  including `destroy.hype` and `main_error.hype`, write to standard output through `system.write`.
- The generated parser of `editors/tree-sitter-hype` overflows a 16-bit index: since the grammar reads `from`,
  `ts_field_map_slices` holds indices up to 67928 where `TSMapSlice` takes 65535, so 189 forms of a `fn` get the fields of
  other nodes. Each is a function with eleven or more of its optional parts at once, and the C compiler only warns.
