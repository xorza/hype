# hype.core

What every program has, and which asks the system for nothing. What holds for each package of the library is [here](../AGENTS.md), and what asks the system in
[`std`](../std/AGENTS.md).

- **An `@intrinsic` of `core` that has a body is an ordinary function a backend may have an instruction for**, as those of
  `simd.hype`: the interpreter and the bootstrap run the body and learn nothing new, and it says what the
  operation gives. As Rust's intrinsics with a [fallback
  body](https://doc.rust-lang.org/unstable-book/language-features/intrinsics.html). Refused: each operation in the
  interpreter too, written twice.
- **The tests of `core` run with the workspace's**, as what says which test to run is an item of `std`. Refused: a copy of
  it in `core`, which would have to ask the system for its argument.
- **The benches stand in `std.bench`, those of `core`'s code too**, as `core` cannot name what times one, and the bootstrap
  leaves out a file that has one. Cost: a private part has none beside it.
- **What `core` has for `std` alone is an `export`**, as they are two packages:
  `text_buffer.show_buffered`. Refused: a word by which one package shows an item to another it names.
- **`list.insert(at, value)` and `list.remove(at)` keep the order and panic past the end**, as `list[at]` does. Refused, until
  needed: one that puts the last value in the gap.
- **A sorted slice is searched by `count_before`**, which gives the place, and one comparison says whether the value stands
  at it. Refused: a second search beside it.
- **`text.replace(heap, wanted, other)` gives a `String`, and an empty `wanted` panics**, as `split` does. Refused: `other`
  before each character and at the end, as Rust and Python have it, which no caller means.
- **A `Map` fills three in four of its places.** Refused: seven in eight, as a search for a key that is not there goes
  through 32 of them then and not 8, a tenth of the compiler's check.
- **An `Arena` keeps where it is behind a pointer**, as it allocates through `&`.
- **An `Atomic` is 8 bytes whatever it holds**, so one form of each operation serves all. Linux waits on the low 4 of
  such a word, as in [glibc's semaphore](https://sourceware.org/git/?p=glibc.git;a=blob;f=nptl/sem_waitcommon.c).
- **`Atomic.compare_swap` gives a `Result`, with what is held where it is refused**, as Rust's `compare_exchange`, so a loop
  goes on from there. `add`, `sub` and `swap` give what was held before.
- **The containers are written in Hype over raw pointers.** Refused: a list the compiler knows, more for
  each compiler to write.
- **What holds values in a row has `Eq`, `Ord`, `Hash` and `Show` where they have it, and has it by the slice's own**: `[T]`, `Array`
  and `Vec` compare, hash and show alike, and a `Deque` as they do, so one stands for another in a test or a `Map`. A `Box` has what its value has, and `()` all
  four. A row shows as `[1, 2, 3]`, each value as it stands inside another, as Swift's
  [`description`](https://developer.apple.com/documentation/swift/array/description). Refused: a row
  with no `Show`, as Rust's `Display` has it, where an `assert` names the type and not the values.
- **A `Map` goes through its keys in the order they came in**, as Python's
  [`dict`](https://docs.python.org/3/library/stdtypes.html#mapping-types-dict), as no result may depend on a random seed
  or on how a key hashes. Refused: no stated order. Cost: a removed key leaves a gap, closed when as many are gaps.
- **A `Set[T]` is a `Map` with no values**, so its values are found as keys are and stand in the order they came in, those of `union`,
  `intersection` and `difference` too, which lend them and make no set. Refused: `Map[T, ()]` alone, which the compiler wrote 27 times and each
  reader has to take for a set.
- **A `Deque[T]` is a ring whose room is a power of two**, that takes and gives a value at both ends. Refused: a second end for `Vec`, whose values
  are then no slice; a list of links, as [`std::list`](https://en.cppreference.com/w/cpp/container/list), which asks for memory with each value.
- **`OrderedMap[K, V]` is a B-tree of up to 11 keys a node**, as Rust's
  [`BTreeMap`](https://doc.rust-lang.org/std/collections/struct.BTreeMap.html), walked from either end and by `iter_from(&key)` from a key on.
  Refused: a `Map` whose keys are sorted at each change. Cost: a key among 100,000 is found in [82 ns, where a `Map` takes 9.5](../../docs/research/2026-12-27-core-measured.md#searches). A key is searched by what stands among
  the keys as it does, an `OrderOf[K]`, so one of `String` by a `&Str`.
- **A `SlotMap[T]` names each value by an `Id[T]`, a slot and its version, which finds nothing once the value is gone.** It stands where another language has
  a counted reference, which [`DESIGN.md`](../../docs/DESIGN.md) refuses, and an index into a `Vec` that names whatever took the place of what is gone. Refused: one type of id for
  all, as [`thunderdome`](https://docs.rs/thunderdome/latest/thunderdome/) has, by which a widget's finds an item. Cost: the id of one `SlotMap[Item]` may
  find an item in another; a number of the map in each id would catch it, for four bytes more in every one.
- **A slot whose versions have run out is not taken again**, so an id is never another's, which [`slotmap`](https://docs.rs/slotmap/latest/slotmap/) and
  [Bevy](https://docs.rs/bevy/latest/bevy/ecs/entity/struct.EntityGeneration.html) do not promise, as theirs start over. Cost: a slot lost after four billion values.
- **The slots stand in `Runs`, each run twice the last, and never move**, as in Odin's
  [`handle_map`](https://github.com/odin-lang/Odin/blob/master/core/container/handle_map/dynamic_handle_map.odin): the slowest `add` of a million took
  [0.2 to 0.3 ms](../../docs/research/2026-12-27-slot-map.md), where a `Vec` that is copied took 6.5. Refused: the values side by side, as `DenseSlotMap`, for a second step at each
  search. Cost: the memory is kept until the map ends, as a run given back would forget the versions of its slots.
- **A bit for each slot says where a walk goes**, 64 slots at a time, so a walk of a map with one in ten left takes a fifth of a full one. Refused: a way of its own
  for slots that are all taken, which was tried and gained nothing. Cost: a full walk takes 2 ns a value, and that of a `Map` 1.
- **`update(id, |item, others| ...)` moves the value out and lends it beside the map**, whose slot awaits it, so a closure that clears the map or puts another in its
  place ends no value that is lent. Refused: `get_two_mut(a, b)`, which does for two and no third; `detach` and `reattach`, as `slotmap` has, where one forgotten leaves the
  item out. Cost: two moves of the value.
- **A `SideTable[T, V]` is of one kind, for data that most items have and that few have**: a number by slot, and the values side by side. Refused:
  `slotmap`'s `SecondaryMap` and `SparseSecondaryMap`, among which each user has to choose. Its `insert` gives what the table does not hold after it, also what an older id
  had, as users of `slotmap` [ask for](https://github.com/orlp/slotmap/issues/55). It is told of no value that leaves the map, and `sweep(&map)` ends those that are gone. Refused:
  a table the map keeps, by which each `remove` reaches every table. Cost: `remove` changes the order.
- **The numbers of a `SideTable` stand in pages of 256, each made as one of its slots is first used**, as
  [EnTT](https://github.com/skypjack/entt/wiki/Entity-Component-System) has them. Refused: a number for each slot up to the last, by which the first value
  for the last of a million took [13 to 20 ms](../../docs/research/2026-12-27-slot-map.md#as-built), and takes 0.05 at most now. Cost: 1 KiB for a table of one value.
- **What finds by a key is equal to another where both hold the same**, of a `Map` and a `Set` in whatever order they were filled, as Python's
  [`dict`](https://docs.python.org/3/library/stdtypes.html#mapping-types-dict) and Rust's `HashMap`, and shows as `{"a": 1}`, a `Set` as `{"a"}`, the way both write them. Neither has a `Hash`
  or an `Ord`, which two that are equal and filled in another order would have to share. `for` over one given away gives what it owns, a key too.
- **A key is hashed by rustc's FxHash until a block of 512 places is full, and then by SipHash-1-3 with a key of the map's own**, which the system
  gives. Keys that someone chose to be slow, 30,000 of them, take 1.2 ms for 660, and others what they took: keys nobody chose fill no such
  block. No result depends on it, as a map goes through its keys in the order they came. .NET's
  [`Dictionary`](https://raw.githubusercontent.com/dotnet/runtime/main/src/libraries/System.Private.CoreLib/src/System/Collections/Generic/Dictionary.cs)
  goes over to a random hash so. Refused: the steps of a search alone as the sign, by which keys that come each to a free place build a run
  that a search for one that is not there goes through; [SipHash](https://doc.rust-lang.org/std/collections/struct.HashMap.html) from the first key, as
  Rust, which each program pays for and which asks the system before the first key; a second map that is safe, which the one who needs it has to
  know of. Cost: 48 bytes a map, and some 1.5 ns a search for a number.
- **Bytes are copied by `runtime_copy`, in blocks of 64**, which the backend copies as it does a struct. It is code of `core`, so both processors have
  the one, and `copy_from`, `push_all`, `filled` and a list that grows go by it. A number of bytes that is written in the call is copied in its place.
  Refused: a loop by value, 20 ms for 100 MB, which take 8 so; the processor's own instruction for it, which one of the two always has.
- **A slice is sorted where it lies, and equal values stay as they came**, by merges that take no memory, as Go's
  [`sort.Stable`](https://pkg.go.dev/sort#Stable). Refused: a merge sort with room for half, which takes an allocator at
  each call; a sort that is not stable beside it, a second to choose from. Cost: more steps for a long slice.
- **A path is a `&Str`, and its parts are functions of `core.path`.** Refused: a type, which each call that takes a path
  would convert to. A `/` parts names on every system, and on Windows a `\\` too.
- **On Windows a path is absolute with a drive and a separator, `C:/a`, or as a share, `//server/share`**, and `/a` is not, as it
  is read from the drive a program runs on: joined to a folder it is on that one's drive or share. A path with a drive stays itself,
  and `C:` joined with `a` is `C:a`. As [Rust](https://doc.rust-lang.org/std/path/struct.Path.html#method.is_absolute),
  [Go](https://pkg.go.dev/path/filepath#IsAbs) and Python
  [since 3.13](https://docs.python.org/3/library/os.path.html#os.path.isabs). Refused: one answer to `/a` on every system, which says
  that a path is fixed where it is not. Cost: it differs between the systems, as they do.
- **`Box` is reached through two functions the compiler finds**, so the pointer and its `unsafe` stay
  here.
- **What a text states whole is read by the trait `Parse`**, as a number is: an `Ip`, an `Address`, a `Date` and a `Method` of `http`, each with an error of
  its own that has a text, as Rust's [`FromStr` for `IpAddr`](https://doc.rust-lang.org/std/net/enum.IpAddr.html). A number in an address has no zeros before it, a
  port neither, which some read as the mark of base 8. Refused: an `Option`, a second shape for one thing. A `Url` takes a heap, and the names of `tls` borrow
  their text, which the trait cannot give.
- **`panic` and `assert` are supplied by the compiler, so each is placed where it is called**: a call of
  `panic`, and an `assert` of a comparison that does not hold, becomes one of the library's `panic_at` and
  `assert_failed_at` with the place. Refused: a hidden parameter, as Rust's
  [`#[track_caller]`](https://rustc-dev-guide.rust-lang.org/backend/implicit-caller-location.html), a rule
  of the language for two functions.
- **A search takes a character or a text, by one trait, `Pattern`**, and a condition has a name of its own,
  `find_where(|c| c.is_ascii_digit())`. Refused: a closure under the same name, which the compiler does not
  take where a trait is asked for; a text alone, where a `char` is made one first. The trait says what is
  looked for and one search reads both: a result depends on `self` alone, so it cannot give a character's
  bytes in a buffer it is handed.
- **A text is split into parts of itself, as they are asked for, with no memory.** `""` split by `,` is one
  empty part: there is one more than there are commas. Splitting by an empty text is a panic, as Zig has it.
  Refused: the characters, as Go; those and an empty text at each end, as Rust.
- **A line ends at `\n` or `\r\n`, and one at the end of the text opens no line.**
- **White space is Unicode's 25 characters for `trim` and `split_whitespace`**, as in Rust and Go, and
  `trim_ascii` is for a format that names its own, source code among them. Cost: two, and who reads a format
  has to choose. They are written out in the code: a table and its script are more than the list.
- **The search for a text is Two-Way**, linear for any text and with no memory. Refused: comparing at each
  place, quadratic for a text someone chose to be.
- **A `char`'s method says `ascii` where Unicode has a wider answer.** A name of a format, as a header of HTTP, is compared by
  `eq_ignoring_ascii_case`.
- **`text.to_upper(heap)` and `text.to_lower(heap)` go by Unicode's whole rules**: `ß` is `SS`, and a sigma that ends a word is `ς`.
  Refused: a rule of one language, as Turkish has for `i`, which neither is told; the system's language, by which one program
  gives two results; a case for titles, until a program asks.
- **`a.eq_ignoring_case(b)` compares by Unicode's whole folding, and `text.fold_case(heap)` gives the text it compares by**, for the
  key of a `Map`, as Python's [`casefold`](https://docs.python.org/3/library/stdtypes.html#str.casefold). Unicode
  [promises](https://www.unicode.org/policies/stability_policy.html) that no folding changes. Refused: the comparison alone, as Go
  has it, by which people take `to_lower`, and `straße` and `STRASSE` are two keys; Go's folding of a character to one, by which
  104 differ from their own upper case, where here `ı` alone does. Cost: `é` in one character and in two are not the same.
- **`c.to_upper()` and `c.to_lower()` of a `char` give an iterator**, as Rust's, as one may become three. Cost: a text put together
  from them has the wrong sigma at the end of a word.
- **The tables of upper and lower case are written by the script of the widths**, `unicode.hype`, so the two are never of different
  versions, and `UNICODE_VERSION` says which. The folding has none, as it is the lower case of the upper case but for five runs.
  A program that calls nothing of it has none of them, and one that calls `to_upper` or `to_lower` has 3 or 4 KB
  ([measured](../../docs/research/2026-12-24-c-musl-paths-case-bench.md#upper-and-lower-case)).
- **An `Iterator` has `map`, `filter`, `take`, `skip`, `enumerate`, `zip`, `rev` and `collect`**, under
  [Rust's](https://doc.rust-lang.org/std/iter/trait.Iterator.html) names, each a method of the trait that gives a struct over
  it. What it gives of two is a tuple with names, `(at:, item:)` and `(first:, second:)`, as a `Map`'s `(key:, value:)`. Refused: only
  what a `for` cannot say, as in [Go](https://pkg.go.dev/slices), by which a list made of another takes three lines. Cost: two
  ways to write most loops, and one with a closure that captures is held in a name only once the closure has one.
- **A list is made by `collect(heap)`, a method of the iterator.** Refused: `Vec.from_iter(heap, …)`, whose `T` would have to be the
  iterator's `Item`, which no bound says.
- **`left_min` says how many are left at the least**, so `collect` asks for room once; an iterator that knows nothing says 0. Refused:
  the most beside it, as Rust's [`size_hint`](https://doc.rust-lang.org/std/iter/trait.Iterator.html#method.size_hint), which nothing
  asks for.
- **`rev` is a `DoubleEndedIterator`'s**, of a slice, a list given away, a `Map`, a text's characters and a range of integers.
  **A range is an iterator itself**, as `(0..count).rev()` is written of one. It holds no mark that it is at its end: past the
  last value a `RangeInclusive` goes from a number to a smaller one.
- **`any`, `all`, `find` and `position` of an `Iterator` take a `&mut fn`**, as Rust's take an
  [`FnMut`](https://doc.rust-lang.org/std/iter/trait.Iterator.html#method.all): one call runs at a time, so the closure may change what is
  around it. Refused: a `&fn`, by which a check that notes what it found is a loop written by hand.
- **`b.then(|| x)` is `Some(x)` or `None`**, as Rust's [`then`](https://doc.rust-lang.org/std/primitive.bool.html#method.then),
  and calls the closure only where `b` is `true`. Refused: `then_some(x)` beside it, a second spelling that computes `x` either
  way. Cost: a result that is a reference takes `move ||`, as a closure captures by reference.
- **`parse_digits(text, base)` reads a `u64` in a base from 2 to 36, with no sign**, and `T.checked_from` makes
  it any other type. Refused: `parse` with a base, which means nothing for a float.
- **`Writer.write` takes a `Fmt`, not a `T: Show`**: given a `T`, it could keep it, so the borrow check
  would hold every value to the writer.
- **A float is written and read with whole numbers of any size, as
  [Steele and White](https://dl.acm.org/doi/10.1145/93542.93559) do**: exact, with no table and no heap.
  Refused: [Ryū](https://dl.acm.org/doi/10.1145/3192366.3192369), faster, for ten kilobytes of tables in
  each program that prints a float, and
  [Eisel and Lemire's](https://arxiv.org/abs/2101.11408) reading, for as many, with the slow way still beside
  it. Of a text's digits 768 are read, and whether one after them is not zero.
- **`sin`, `exp`, `ln`, `pow` and the others of a float give the exact result, rounded once**, so every system and the compiler give one
  number, however it is worked out. They are methods of `core`, as they ask the system for nothing. Refused:
  [musl's](https://git.musl-libc.org/cgit/musl/tree/src/math), off by less than one place in the last digit, where a better way to work it out changes what programs
  compute; the system's, which differ.
- **Those of an `f32` are [CORE-MATH](https://core-math.gitlabpages.inria.fr/)'s**, under its MIT license, computed in `f64`.
- **Those of an `f16` are the `f64`'s, rounded again**, which is the exact result [rounded once for every
  input](../../docs/research/2026-12-25-f16.md#is-it-rounded-once), all 65,536 of each held by a test. Refused: the `f32`'s, wrong for 29 of them; code of its own,
  faster, until a program needs it.
- **An `f16` has a module of its own, and `core` names the type nowhere else but in an `impl` for it**, as [the bootstrap](../../compiler/c/AGENTS.md)
  knows no such type. `Piece.F16` holds an `f32`, which has the number exactly, and `parse` hands the bits over by a pointer. `show_f16` and `parse_f16_bits` are exported for the
  compiler, which the bootstrap builds, so it prints and reads one with no `f16`.
- **Those of an `f64` have a first step in two floats, right to 2^-72 of the result, and one second step for all**, in numbers of 320 bits, which
  says on which side of the middle between two floats the result is, [Ziv's](https://dl.acm.org/doi/10.1145/114697.116813) way. The bound the first is trusted to is
  2^-68, 16 times what [was measured](../../docs/research/2026-12-24-hidden-tags-and-library.md#functions-of-floats) at the most. `asin`, `acos`, `atan` and `atan2` are one function of a point. Refused:
  CORE-MATH's, a second and a third step of its own for each function, some 690 KB of C where these are 45 KB, with inputs listed one by one.
  Cost: [13 to 65 ns](../../docs/research/2026-12-27-core-measured.md#elementary-functions), and one call in some 20,000 takes 6 to 17 µs.
- **One of these that changes is run against [MPFR](https://www.mpfr.org/)** by `tests/elementary.py`: one of an `f32` for each of the 2^32 there are, by `--each`,
  and the others for some million random numbers of each kind and CORE-MATH's lists of the hardest, of which CI takes some thousands. The case `tests/cases/run/float_functions` has sums of the results of
  each and the hardest ones, by MPFR. The lists are of a
  [copy](https://github.com/mockingbirdnest/core-math) of CORE-MATH's repository, as the server of that turns most who ask away. Refused: a proof of each step, kept beside it.
