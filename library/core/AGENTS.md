# hype.core

What every program has, and which asks the system for nothing. What holds for each package of the library is [here](../AGENTS.md), and what asks the system in [`std`](../std/AGENTS.md).

- **An `@intrinsic` of `core` that has a body is an ordinary function a backend may have an instruction for**, as those of `simd.hype`: the interpreter and the bootstrap run the body and learn nothing new, and it says what the operation gives. As Rust's intrinsics with a [fallback body](https://doc.rust-lang.org/unstable-book/language-features/intrinsics.html).
- **The tests of `core` run with the workspace's**, as what says which test to run is an item of `std`.
- **The benches stand in `std.bench`, those of `core`'s code too**, as `core` cannot name what times one.
  - Cost: a private part has none beside it.
- **What `core` has for `std` alone is an `export`**, as they are two packages: `text_buffer.show_buffered`.
- **A sorted slice is searched by `count_before`**, which gives the place, and one comparison says whether the value stands at it.
- **`text.replace(heap, wanted, other)` gives a `String`, and an empty `wanted` panics**, as `split` does.
- **A `Map` fills three in four of its places.**
  - Refused: seven in eight, as a search for a key that is not there goes through 32 of them then and not 8, a tenth of the compiler's check.
- **Threads share an `Arena`, and cut a block from its run by one atomic operation, with no lock.** As [Zig's](https://codeberg.org/ziglang/zig/pulls/31320) since 0.16. The user's choice, so that every allocator is `Sync`.
  - A lock is held to add a run, so the heap is asked for one alone where several threads want it. Zig's asks with no lock, and gives back what it did not need.
  - Cost: a block takes [10 ns in place of 3](../../docs/research/2026-12-31-arena.md), where the heap takes 24. Four threads that do nothing but ask one arena wait for each other, 70 ns a block, so each of such has one of its own.
- **`Limited` holds a part of a program to so many bytes in use at once**, counted as they are asked for, over any allocator. It is of one request or one file, where [the heap's limit](../std/AGENTS.md#the-heap) is of all the program.
- **`Secret(value: key)` of `core.mem` wipes the bytes of a value as it ends, also where nobody reads them after**, where the compiler may leave out other such writes. So no function has to remember a key, as with Rust's [`Zeroizing`](https://docs.rs/zeroize/latest/zeroize/struct.Zeroizing.html). `wipe(&mut bytes)` does the same at once, for a text.
  - Nothing more is promised: a value that moves leaves its bytes behind, and one in a register leaves them there.
  - Refused: a type of `hype.crypto`, which has no `unsafe` code and would need a trait for the zero of each type; registers and the stack wiped too, as Go's [`runtime/secret`](https://pkg.go.dev/runtime/secret), an experiment on Linux alone.
- **`even_timing(|| …)` of `core.timing` runs a closure with the processor told that each instruction is to take the same time whatever its data is**, as Go's [`WithDataIndependentTiming`](https://pkg.go.dev/crypto/subtle#WithDataIndependentTiming). ARM [promises that](https://developer.arm.com/documentation/ddi0595/latest/AArch64-Registers/DIT--Data-Independent-Timing) only while a bit of the thread is set. Where there is no such bit, before ARMv8.4 and on x86-64, the closure just runs. It waits for nothing, as the bit is a thread's and a task goes on in another.
  - **What `hype.crypto` does with a private key runs in it by itself**, a key made of its bytes, a signature, a secret agreed on or decapsulated. So `hype.tls` has it, whose connection waits.
  - Refused: by the program alone, as [Go](https://go.dev/doc/godebug) and [AWS-LC](https://github.com/aws/aws-lc/blob/main/crypto/fipsmodule/cpucap/internal.h) have it, of which who does not know goes without.
  - Cost: a cipher, a MAC and a hash are without ARM's promise where the program does not ask.
- **`Mutex<T>` holds what several threads change, and is entered by a closure**: `counts.lock(|c| c.push(x))` holds the lock for the closure and no longer. A closure that locks the `Mutex` it is called by never returns or ends the program, by the system, and the interpreter reports it.
  - Refused: a guard, a lock held to its block's end and a type that is `Sync` and not `Send`.
- **`Atomic<T>` is a number of 32 or 64 bits, a `bool`, or a type that says how it is a `u64`**, changed through a `&` with no lock: `next.add(1)`. Every operation runs in one order for all threads, as in [Go](https://pkg.go.dev/sync/atomic). `add` panics where the sum does not fit, as `+`.
  - Refused: an order of memory at each call, as Rust's, wrong in ways no test shows; `add` that wraps, the one place where an overflow would pass unseen.
- **`Once<T>` is a value that the first thread to ask for it makes, and that changes no more**: `table.get_or_make(|| made())` gives a `&T`, for which others wait while it is made. As Rust's [`OnceLock`](https://doc.rust-lang.org/std/sync/struct.OnceLock.html), Go's [`sync.OnceValue`](https://pkg.go.dev/sync#OnceValue) and C++'s [`call_once`](https://en.cppreference.com/w/cpp/thread/call_once). A closure that asks the `Once` it makes the value of never returns or ends the program, as one that locks its own `Mutex`.
  - Refused: a value that one thread sets and others wait for, as the locks of macOS and Windows are given back by the thread that took them, so it needs a thing more of each system.
- **An `Atomic` is 8 bytes whatever it holds**, so one form of each operation serves all. Linux waits on the low 4 of such a word, as in [glibc's semaphore](https://sourceware.org/git/?p=glibc.git;a=blob;f=nptl/sem_waitcommon.c).
- **A pointer that threads change is an `AtomicPointer`, which loads and stores it as a pointer**, as Rust has [`AtomicPtr`](https://doc.rust-lang.org/std/sync/atomic/struct.AtomicPtr.html) beside its numbers. As a `u64` it would be none in comptime code, whose pointers have no address.
- **`Atomic.compare_swap` gives a `Result`, with what is held where it is refused**, as Rust's `compare_exchange`, so a loop goes on from there.
- **The containers are written in Hype over raw pointers.**
- **What holds values in a row has `Eq`, `Ord`, `Hash` and `Show` where they have it, and has it by the slice's own**: `[T]`, `Array` and `Vec` compare, hash and show alike, and a `Deque` as they do, so one stands for another in a test or a `Map`. A `Box` has what its value has, and `()` all four.
  - Refused: a row with no `Show`, as Rust's `Display` has it, where an `assert` names the type and not the values.
- **A `Map` goes through its keys in the order they came in**, as Python's [`dict`](https://docs.python.org/3/library/stdtypes.html#mapping-types-dict), as no result may depend on a random seed or on how a key hashes.
  - Refused: no stated order.
  - Cost: a removed key leaves a gap, closed when as many are gaps.
- **`get_or_make(key, make)` of both maps gives the value to change, and makes it where there is none**, by one search, as Rust's [`or_insert_with`](https://doc.rust-lang.org/std/collections/hash_map/enum.Entry.html#method.or_insert_with).
  - Refused: an `Entry` as Rust's, a type with ten methods for what is almost always this one.
  - Cost: the key is given away, so one that is a `String` is made also where it is there.
- **A `Set<T>` is a `Map` with no values**, so its values are found as keys are and stand in the order they came in, those of `union`, `intersection` and `difference` too, which lend them and make no set.
  - Refused: `Map<T, ()>` alone, which the compiler wrote 27 times and each reader has to take for a set.
- **A `Deque<T>` is a ring whose room is a power of two**, that takes and gives a value at both ends.
- **`OrderedMap<K, V>` is a B-tree of up to 11 keys a node**, as Rust's [`BTreeMap`](https://doc.rust-lang.org/std/collections/struct.BTreeMap.html), walked from either end and by `iter_from(&key)` from a key on. A key is searched by what stands among the keys as it does, an `OrderOf<K>`, so one of `String` by a `&Str`.
  - Cost: a key among 100,000 is found in [82 ns, where a `Map` takes 9.5](../../docs/research/2026-12-27-core-measured.md#searches).
- **A `SlotMap<T>` names each value by an `Id<T>`, a slot and its version, which finds nothing once the value is gone.** It stands where another language has a counted reference, which [`DESIGN.md`](../../docs/DESIGN.md) refuses, and an index into a `Vec` that names whatever took the place of what is gone.
  - Cost: the id of one `SlotMap<Item>` may find an item in another; a number of the map in each id would catch it, for four bytes more in every one.
- **A slot whose versions have run out is not taken again**, so an id is never another's, which [`slotmap`](https://docs.rs/slotmap/latest/slotmap/) and [Bevy](https://docs.rs/bevy/latest/bevy/ecs/entity/struct.EntityGeneration.html) do not promise, as theirs start over.
  - Cost: a slot lost after four billion values.
- **The slots stand in `Runs`, each run twice the last, and never move**, as in Odin's [`handle_map`](https://github.com/odin-lang/Odin/blob/master/core/container/handle_map/dynamic_handle_map.odin): the slowest `add` of a million took [0.2 to 0.3 ms](../../docs/research/2026-12-27-slot-map.md), where a `Vec` that is copied took 6.5.
  - Cost: the memory is kept until the map ends, as a run given back would forget the versions of its slots.
- **A bit for each slot says where a walk goes**, 64 slots at a time, so a walk of a map with one in ten left takes a fifth of a full one.
  - Cost: a full walk takes 2 ns a value, and that of a `Map` 1.
- **`update(id, |item, others| ...)` moves the value out and lends it beside the map**, whose slot awaits it, so a closure that clears the map or puts another in its place ends no value that is lent.
  - Refused: `get_two_mut(a, b)`, which does for two and no third; `detach` and `reattach`, as `slotmap` has, where one forgotten leaves the item out.
  - Cost: two moves of the value.
- **A `SideTable<T, V>` is of one kind, for data that most items have and that few have**: a number by slot, and the values side by side. Its `insert` gives what the table does not hold after it, also what an older id had, as users of `slotmap` [ask for](https://github.com/orlp/slotmap/issues/55). It is told of no value that leaves the map, and `sweep(&map)` ends those that are gone.
  - Cost: `remove` changes the order.
- **The numbers of a `SideTable` stand in pages of 256, each made as one of its slots is first used**, as [EnTT](https://github.com/skypjack/entt/wiki/Entity-Component-System) has them.
  - Refused: a number for each slot up to the last, by which the first value for the last of a million took [13 to 20 ms](../../docs/research/2026-12-27-slot-map.md#as-built), and takes 0.05 at most now.
  - Cost: 1 KiB for a table of one value.
- **What finds by a key is equal to another where both hold the same**, of a `Map` and a `Set` in whatever order they were filled, as Python's [`dict`](https://docs.python.org/3/library/stdtypes.html#mapping-types-dict) and Rust's `HashMap`, and shows as `{"a": 1}`, a `Set` as `{"a"}`, the way both write them. Neither has a `Hash` or an `Ord`, which two that are equal and filled in another order would have to share.
- **A key is hashed by rustc's FxHash until a block of 512 places is full, and then by SipHash-1-3 with a key of the map's own**, which the system gives. Keys that someone chose to be slow, 30,000 of them, take 1.2 ms for 660, and others what they took: keys nobody chose fill no such block. No result depends on it, as a map goes through its keys in the order they came. .NET's [`Dictionary`](https://raw.githubusercontent.com/dotnet/runtime/main/src/libraries/System.Private.CoreLib/src/System/Collections/Generic/Dictionary.cs) goes over to a random hash so.
  - Refused: [SipHash](https://doc.rust-lang.org/std/collections/struct.HashMap.html) from the first key, as Rust, which each program pays for and which asks the system before the first key.
  - Cost: 48 bytes a map, and some 1.5 ns a search for a number.
- **Bytes are copied by `runtime_copy`, in blocks of 64**, which the backend copies as it does a struct. It is code of `core`, so both processors have the one, and `copy_from`, `push_all`, `filled` and a list that grows go by it. A number of bytes that is written in the call is copied in its place.
  - Refused: a loop by value, 20 ms for 100 MB, which take 8 so.
- **A slice is sorted where it lies, and equal values stay as they came**, by merges that take no memory, as Go's [`sort.Stable`](https://pkg.go.dev/sort#Stable).
  - Refused: a merge sort with room for half, which takes an allocator at each call.
  - Cost: more steps for a long slice.
- **A path is a `&Str`, and its parts are functions of `core.path`.** A `/` parts names on every system, and on Windows a `\\` too.
- **On Windows a path is absolute with a drive and a separator, `C:/a`, or as a share, `//server/share`**, and `/a` is not, as it is read from the drive a program runs on: joined to a folder it is on that one's drive or share. A path with a drive stays itself, and `C:` joined with `a` is `C:a`. As [Rust](https://doc.rust-lang.org/std/path/struct.Path.html#method.is_absolute), [Go](https://pkg.go.dev/path/filepath#IsAbs) and Python [since 3.13](https://docs.python.org/3/library/os.path.html#os.path.isabs).
  - Refused: one answer to `/a` on every system, which says that a path is fixed where it is not.
- **After `\\?\` a `\` alone parts names**, as Windows takes [such a path as it is written](https://learn.microsoft.com/en-us/windows/win32/fileio/naming-a-file#win32-file-namespaces). So `join` goes from a folder of one by each name of the other path, and a `..` there is a step up, as in [Rust](https://doc.rust-lang.org/std/path/struct.PathBuf.html#method.push).
  - Cost: it differs between the systems, as they do.
- **`Box` is reached through two functions the compiler finds**, so the pointer and its `unsafe` stay here.
- **What a text states whole is read by the trait `Parse`**, as a number is: an `Ip`, an `Address`, a `Date` and a `Method` of `http`, each with an error of its own that has a text, as Rust's [`FromStr` for `IpAddr`](https://doc.rust-lang.org/std/net/enum.IpAddr.html). A number in an address has no zeros before it, a port neither, which some read as the mark of base 8. A `Url` takes a heap, and the names of `tls` borrow their text, which the trait cannot give.
- **`i32.parse(text)` reads a number**, as every number does. The whole text is the number, with no white space and no `_`. An integer takes a sign, `+` too, and digits, and an unsigned type no `-`. A float takes digits, then a point with digits after it, an exponent, both or neither, `1`, `1.5`, `1e2` and `1.5e2`, and `inf` and `NaN`, as `Show` writes them.
  - It is the nearest float there is, of two as near the even one, so what `Show` writes reads back as itself; one past the largest is `OutOfRange`, and one nearer to zero than the smallest is zero. The error is `Empty`, `NotANumber` with the byte that cannot stand where it does, or `OutOfRange`.
- **`panic` and `assert` are supplied by the compiler, so each is placed where it is called**: a call of `panic`, and an `assert` of a comparison that does not hold, becomes one of the library's `panic_at` and `assert_failed_at` with the place.
  - Refused: a hidden parameter, as Rust's [`#[track_caller]`](https://rustc-dev-guide.rust-lang.org/backend/implicit-caller-location.html), a rule of the language for two functions.
- **A search takes a character or a text, by one trait, `Pattern`**, and a condition has a name of its own, `find_where(|c| c.is_ascii_digit())`. The trait says what is looked for and one search reads both: a result depends on `self` alone, so it cannot give a character's bytes in a buffer it is handed.
  - Refused: a closure under the same name, which the compiler does not take where a trait is asked for.
- **A text is split into parts of itself, as they are asked for, with no memory.** `""` split by `,` is one empty part: there is one more than there are commas. Splitting by an empty text is a panic, as Zig has it.
  - Refused: `rsplit_once`. Who looks for the last mark takes what is after it, or all where there is none, and `rfind` says that in fewer words.
- **A line ends at `\n` or `\r\n`, and one at the end of the text opens no line.**
- **White space is Unicode's 25 characters for `trim` and `split_whitespace`**, as in Rust and Go, and `trim_ascii` is for a format that names its own, source code among them. They are written out in the code: a table and its script are more than the list.
  - Cost: two, and who reads a format has to choose.
- **The search for a text is Two-Way**, linear for any text and with no memory.
- **A `char`'s method says `ascii` where Unicode has a wider answer.** A name of a format, as a header of HTTP, is compared by `eq_ignoring_ascii_case`.
- **`text.to_upper(heap)` and `text.to_lower(heap)` go by Unicode's whole rules**: `ß` is `SS`, and a sigma that ends a word is `ς`.
  - Refused: a rule of one language, as Turkish has for `i`, which neither is told; the system's language, by which one program gives two results.
- **`a.eq_ignoring_case(b)` compares by Unicode's whole folding, and `text.fold_case(heap)` gives the text it compares by**, for the key of a `Map`, as Python's [`casefold`](https://docs.python.org/3/library/stdtypes.html#str.casefold). Unicode [promises](https://www.unicode.org/policies/stability_policy.html) that no folding changes.
  - Refused: the comparison alone, as Go has it, by which people take `to_lower`, and `straße` and `STRASSE` are two keys.
  - Cost: `é` in one character and in two are not the same.
- **`c.to_upper()` and `c.to_lower()` of a `char` give an iterator**, as Rust's, as one may become three.
  - Cost: a text put together from them has the wrong sigma at the end of a word.
- **The tables of upper and lower case are written by the script of the widths**, `unicode.hype`, so the two are never of different versions, and `UNICODE_VERSION` says which. The folding has none, as it is the lower case of the upper case but for five runs. A program that calls nothing of it has none of them, and one that calls `to_upper` or `to_lower` has 3 or 4 KB ([measured](../../docs/research/2026-12-24-c-musl-paths-case-bench.md#upper-and-lower-case)).
- **An `Iterator` has `map`, `filter`, `take`, `skip`, `enumerate`, `zip`, `rev` and `collect`**, under [Rust's](https://doc.rust-lang.org/std/iter/trait.Iterator.html) names, each a method of the trait that gives a struct over it. What it gives of two is a tuple with names, `(at:, item:)` and `(first:, second:)`, as a `Map`'s `(key:, value:)`.
  - Refused: only what a `for` cannot say, as in [Go](https://pkg.go.dev/slices), by which a list made of another takes three lines.
  - Cost: two ways to write most loops, and one with a closure that captures is held in a name only once the closure has one.
- **A list is made by `collect(heap)`, a method of the iterator.**
- **`left_min` says how many are left at the least**, so `collect` asks for room once; an iterator that knows nothing says 0.
- **`rev` is a `DoubleEndedIterator`'s**, of a slice, a list given away, a `Map`, a text's characters and a range of integers. **A range is an iterator itself**, as `(0..count).rev()` is written of one. It holds no mark that it is at its end: past the last value a `RangeInclusive` goes from a number to a smaller one.
- **`any`, `all`, `find` and `position` of an `Iterator` take a `&mut fn`**, as Rust's take an [`FnMut`](https://doc.rust-lang.org/std/iter/trait.Iterator.html#method.all): one call runs at a time, so the closure may change what is around it.
  - Refused: a `&fn`, by which a check that notes what it found is a loop written by hand.
- **`parse_digits(text, base)` reads a `u64` in a base from 2 to 36, with no sign**, and `T.checked_from` makes it any other type.
- **`u32.from_le(bytes)`, `from_be`, `n.put_le(into)` and `put_be` are functions of the integer**, as Rust's [`from_le_bytes`](https://doc.rust-lang.org/std/primitive.u32.html#method.from_le_bytes), and take a slice, as Go's [`binary.BigEndian`](https://pkg.go.dev/encoding/binary#ByteOrder) does, since a format holds its bytes as one. Every integer of whole bytes has them, so the three bytes of a length are a `u24`.
- **`Str.utf8_error` says what Rust's [`Utf8Error`](https://doc.rust-lang.org/std/str/struct.Utf8Error.html) does**: how many bytes are a text, and how many after those one U+FFFD stands for. `Str.from_bytes` stays an `Option`, as most who call it need no place.
- **What class of ASCII a byte is of is `char`'s to say**: `char.from(byte).is_ascii_digit()`.
  - Refused: the same methods on `u8`, a second spelling, and one that a block of one type of integers would have to be allowed for.
- **`min` and `max` of floats are methods, by the rule of `Simd`**: a NaN where either is one. `cmp.min` takes what is `Ord`, which no float is.
- **`Writer.write` takes a `Fmt`, not a `T: Show`**: given a `T`, it could keep it, so the borrow check would hold every value to the writer.
- **A float is written and read by Russ Cox's [unrounded scaling](https://research.swtch.com/fp)**, as Go has it in [`uscale.go`](https://github.com/golang/go/blob/master/src/internal/strconv/uscale.go): one table of 10,688 bytes serves both. Whole numbers of any size stay for a text whose first 19 digits do not say which float is nearest, and for digits after the point that are asked for. The tests hold both ways to each other, and each power of the table to the exact one.
  - Refused: a table of 840 bytes from which each power is made, exact for all, at 5.7 ns each; [zmij](https://github.com/vitaut/zmij), as large a table and more code; Clinger's exact case alone, which helps short numbers and no printing.
  - Refused: the table written out in the source. The check of a program takes as long, 3 ms more than with none, and 700 lines of numbers say less than the 40 that make them.
  - Cost: ten kilobytes in each program, as a panic may show a float.
- **An integer has `x.count_ones()`, `x.leading_zeros()` and `x.trailing_zeros()`**, each a `u32` and of the bits its type has: of zero, the last two are the type's width. `x.pow(n)` takes a `u32` and panics where it does not fit, as `*` does; `x.abs()` panics for the smallest number of a type, as `-x` does, and an unsigned type has none.
- **`a.mul_wide(b)` of two `u64` is their product in 128 bits**, a `(high:, low:)`, as the curves of cryptography are made of it. It is an operation of the language, as one instruction gives both halves on x86-64.
- **The functions of a float are methods here**, as they ask the system for nothing. That each gives the exact result, rounded once, is [the language's](../../docs/DESIGN.md#numbers).
- **A float has `x.sqrt()`, `x.floor()`, `x.ceil()`, `x.trunc()` and `x.mul_add(y, z)`, `x * y + z`.**
- **`x.abs()` of a float clears its sign, and `x.round()` is the nearest whole number**, of two as near the one further from zero, as in C and [Rust](https://doc.rust-lang.org/std/primitive.f64.html#method.round).
- **`exp`, `ln`, `log2`, `log10`, `pow`, `sin`, `cos`, `tan`, `asin`, `acos`, `atan` and `atan2` of a float take and give angles in radians.** `y.atan2(x)` is that of the point `(x, y)`, and `x.pow(y)` takes a float. What has no result is a NaN, `(-1.0).ln()` as `(-8.0).pow(0.5)`, and what is special is as [IEEE 754](https://en.wikipedia.org/wiki/IEEE_754) and C have it: `x.pow(0.0)` is 1 for a NaN too.
- **Those of an `f32` are [CORE-MATH](https://core-math.gitlabpages.inria.fr/)'s**, under its MIT license, computed in `f64`.
- **Those of an `f16` are the `f64`'s, rounded again**, which is the exact result [rounded once for every input](../../docs/research/2026-12-25-f16.md#is-it-rounded-once), all 65,536 of each held by a test.
  - Refused: the `f32`'s, wrong for 29 of them.
- **`Piece.F16` holds an `f32`**, which represents the number exactly. The compiler can read and print the bits of an `f16` with `parse_f16_bits` and `show_f16`.
- **Those of an `f64` have a first step in two floats, right to 2^-72 of the result, and one second step for all**, in numbers of 320 bits, which says on which side of the middle between two floats the result is, [Ziv's](https://dl.acm.org/doi/10.1145/114697.116813) way. The bound the first is trusted to is 2^-68, 16 times what [was measured](../../docs/research/2026-12-24-hidden-tags-and-library.md#functions-of-floats) at the most. `asin`, `acos`, `atan` and `atan2` are one function of a point.
  - Refused: CORE-MATH's, a second and a third step of its own for each function, some 690 KB of C where these are 45 KB, with inputs listed one by one.
  - Cost: [13 to 65 ns](../../docs/research/2026-12-27-core-measured.md#elementary-functions), and one call in some 20,000 takes 6 to 17 µs.
- **One of these that changes is run against [MPFR](https://www.mpfr.org/)** by `tests/elementary.py`: one of an `f32` for each of the 2^32 there are, by `--each`, and the others for some million random numbers of each kind and CORE-MATH's lists of the hardest, of which CI takes some thousands. The case `tests/cases/run/float_functions` has sums of the results of each and the hardest ones, by MPFR. The lists are of a [copy](https://github.com/mockingbirdnest/core-math) of CORE-MATH's repository, as the server of that turns most who ask away.

## Several numbers at once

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

`core.simd.Simd<T, N>` is `N` numbers of the type `T` in one value, worked on together by the processor. What others chose, and what it is worth, is [here](../../docs/research/2026-12-24-simd.md).

**The type**

- **It is a type of the library for every target, typed by its parts**, as Rust's [`Simd<T, N>`](https://doc.rust-lang.org/std/simd/struct.Simd.html), and a program written once with it gives the same numbers on each.
  - Refused: one type of 128 bits with the parts in each operation's name, as WebAssembly's, by which a mix of kinds compiles; the processor's own types, as Go's [`archsimd`](https://pkg.go.dev/simd/archsimd), written once for each.
- **`N` is 2, 4, 8, 16, 32 or 64, whatever the processor has**, and a value larger than a register is several of them.
  - Refused: 128 bits at most, half the speed where registers have 256; the number of parts the machine has, as Go's and Highway's, by which a sum of floats depends on the machine.
  - Cost: where registers are of 512 bits a program does not use them.
- **`T` is `u8` to `u64`, `i8` to `i64`, `usize`, `isize`, `f16`, `f32` or `f64`.** Another is an error where the type is written, and another `N` where a value of it is made. What a processor has no instruction for, as a product of `u64`, takes several, and the documentation says so.
- **It is an ordinary value**, copyable, with no `unsafe` and no question to the processor, and computed at compile time too. It lies in memory as `Array<T, N>` does, aligned as it, and `Simd.of` and `to_array` go between them.
- **The compiler makes no vectors of a loop**, as is [decided](../../compiler/hype/codegen/AGENTS.md). Who wants one writes it.

**Its operations**

- **What each does is in [its documentation](src/simd.hype)**; what holds of them all is here.
- **`+`, `-` and `*` of integers panic where a part does not fit**, as a number's, and `wrapping_add` and `saturating_add` stand beside them. So `+` means one thing, and generic code over `Add` takes a vector, as in [Zig's](https://ziglang.org/documentation/master/#Vectors) safe builds. Division is a float's.
  - Refused: a `+` that wraps, as Rust's, one operator with two meanings.
  - Cost: in C a checked sum of `i32` [took](../../docs/research/2026-12-24-simd.md#a-checked-sum) 1.8 times as long as one that wraps.
- **`==` gives one `bool`, as of any value**, and `a.eq_each(b)` and its like a `Mask<T, N>`, a type of its own, as a processor holds it in different ways.
- **Where processors differ there is one answer**, for a NaN in `min`, a place past the end of a `lookup` and the order in which `sum` adds floats. The bits of a NaN alone are the processor's, as a number's.
- **A shift has one count for all parts, and the rounds of AES that undo are not there**, until a program needs more.
- **No operation branches on its parts or makes an address of them**, a check that panics aside, so cryptography may use them.
