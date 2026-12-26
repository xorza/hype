# Lists whose items are named by ids

`SlotMap` of `core` owns values that come and go, and gives each an `Id` that is never taken for another's. `SideTable` holds more about some of them,
by the same ids. They stand where another language has a counted reference, which [`DESIGN.md`](DESIGN.md) refuses. Nothing is built yet. The measurements and what other
libraries do are in [the research](research/2026-12-27-slot-map.md). Types are written by the [brackets](proposal-brackets-and-effects.md); it comes after them, but for the first step of its plan, which needs nothing of theirs.

```
mut items: SlotMap<Item> = SlotMap.new(heap)
let orc = items.add(Item(name: "orc", health: 10))     // an Id<Item>
let sword = items.add(Item(name: "sword", health: 4))

items[orc].health -= items[sword].health               // a panic where one is gone
if items.get(orc) is Some(item) { ... }                // where it may be gone
items.remove(sword).drop()

mut burning: SideTable<Item, Burning> = SideTable.new(heap)
burning.insert(orc, Burning(seconds: 3.0)).drop()
for (id:, value:) in &burning { ... }                  // those that burn alone
```

## Why

- An index into a `Vec` names whatever took the place of what is gone, and no one is told. An index of the user interface, of a game or of a graph lives long
  enough for it.
- `items[a].x -= items[b].x` does not compile, where `items` is a `Vec`, a `Map` or a type of a package, and does where it is a slice. Neither do `items[a].x = items[b].x` and `items[a].hit(items[b].x)`.
  The compiler calls `index_mut`, which lends the whole of `items`, before the right side or the arguments run.

## Decided

### The language

- **`index_mut` is called last: after the place's own parts, and after the right side of an assignment or the other arguments of a method.** So a type of a package is written to as a slice is, whose index is checked at that point already. What is written first still
  runs first. `a += b` reads `a` before `b` runs, so where `b` uses the variable that `a` is reached through, `index` is called before it and `index_mut` after. `f(&mut v[0], v[1].x)`, where the program itself lends, stays an error, as of a slice. Refused: the right side first, as in
  [Rust](https://doc.rust-lang.org/reference/expressions/operator-expr.html#assignment-expressions), a second order for one operator. Cost: a second search in that one case, and an index that is not there panics after the right side has run.

### `SlotMap<T, A: Alloc = Heap>` and `Id<T>`

- **An `Id<T>` is a slot and its version, `u32` each**, copied whatever `T` is, with `Eq`, `Hash` and `Show`, and no way to make one or to read its parts. The version of a slot grows as its value leaves. Refused: one type of id for all, as
  [`thunderdome`](https://docs.rs/thunderdome/latest/thunderdome/) has, by which a widget's finds an item; `Ord`, which would say nothing of the items, until somebody needs it. Cost: the id of one `SlotMap<Item>` may find an item in another, which
  a number of the map in each id would catch, for four bytes more in every one.
- **A slot whose versions have run out is not used again.** So an id is never another's, which [`slotmap`](https://docs.rs/slotmap/latest/slotmap/) and [Bevy](https://docs.rs/bevy/latest/bevy/ecs/entity/struct.EntityGeneration.html) do not promise, as theirs start over. Cost: a slot
  lost after four billion uses.
- **`add(value)` gives the id, and `add_with(|id| ...)` makes a value that holds its own.** Refused: `insert`, which in a `Map` and a `Vec` takes the place from the caller.
- **`get`, `get_mut`, `contains`, `remove`, `clear`, `len`, `is_empty` and `items[id]` do what a `Map`'s do**, and `for` gives `(id:, value:)`. `get` of an id that is gone gives `None`, and `items[id]` panics. The order is that of the slots, which is no order of the program's: a value may
  stand where an older one was. Refused: `values()` and `ids()`, as the pattern `(value:, ..)` picks one.
- **`keep(|id, value| ...)` ends each value for which the closure gives `false`.** Refused: a list of ids to remove, made first.
- **`update(id, |item, others| ...)` hands the closure the item as `&mut`, and the list without it as `&mut`**, and gives what the closure does, or `None` where the item was gone. The value is moved out before and back after, and meanwhile its id finds nothing. Where the closure has cleared the list,
  or put another in its place, the value ends. The slot is marked as awaiting its value, so none is put where it does not belong. Refused: `get_two_mut(a, b)`, which does for two and no third; the item lent in its place, by which a closure that ends the list
  ends what it was lent; `detach` and `reattach`, as `slotmap` has, where one forgotten leaves the item out. Cost: two moves of the value.
- **The slots stand in runs, each twice the last, and never move.** The slowest `add` of a million took 0.2 to 0.3 ms, where a `Vec` that is copied took 6.5, over a third of a frame. Odin's
  [`handle_map`](https://github.com/odin-lang/Odin/blob/master/core/container/handle_map/dynamic_handle_map.odin) stands so. Refused: a `Vec`; the values side by side, as `DenseSlotMap`, for a second step at each search. Cost: a search in no order took 20 to 27 ns, not 14 to 16.
- **A bit for each slot says whether it is taken**, and a walk goes from bit to bit, with a way of its own for 64 slots that are all taken. With one in ten there it took a third of the time. Cost: with all there and no such way, a quarter more.
- **It holds 2^32 - 16 slots**, and an `add` past them panics. Memory is kept until the list ends, by `clear` too. Refused: giving a run back, by which the versions of its slots are forgotten.
- **A `T` that must be closed is refused**, as by a `Vec`: a `Leases` keeps those.

### `SideTable<T, V, A: Alloc = Heap>`

- **It holds a `V` for some of the ids of `T`**, by `insert`, `get`, `get_mut`, `contains`, `remove`, `clear`, `len`, `is_empty`, `table[id]` and `for (id:, value:)`, as a `Map` from ids does. Refused: a `Map<Id<T>, V>` alone, whose search took 5.5 to 7 ns, not 3.5.
- **There is one kind, for data that most items have and that few have.** It keeps a number for each slot, up to the highest id it was given, and the values side by side. So a walk visits only what is there. Refused: two kinds, as `slotmap`'s `SecondaryMap` and
  `SparseSecondaryMap`, among which each user has to choose. Cost: four bytes a slot, and `remove` changes the order.
- **`insert` gives what the table does not hold after it**: the value that was there, that of an item since gone too, or the given one where the table holds that of a later item in the same slot. So nothing is lost with no word, which users of
  `slotmap` [ask for](https://github.com/orlp/slotmap/issues/55).
- **It does not know what has left the `SlotMap`**, and `sweep(&items)` ends the values of ids that are gone. Until then a walk gives them. Refused: a table the `SlotMap` keeps, by which each `remove` reaches every table. Cost: memory, until the sweep or until the slot has a new value.
- Both numbers and values stand in runs as well, so no `insert` copies the table.

### Where they live

- **`core.slot_map` and `core.side_table`**, beside `Map`, and what they share, `Runs<T>`, is `pub` in `core`. Both are plain Hype, with nothing known to the compiler.
- **No ECS**, which is a way to build a program: which data an item has is found by searches over many tables. A package can be built on these.

## For the user to choose

- **`update` does not take a closure that uses an id from outside where the items hold references**, as `struct Item { name: &Str }`: "a reference from `orc` is stored in what `others` reaches, which no `fn` type can show". `Id<T>` names its `T` and holds none, and
  a type parameter that no field uses is exact, by [`DESIGN.md`](DESIGN.md), "A type parameter that no field uses is exact". Items that own their texts, a `String`, are not touched.
  - A marker on such a parameter says that the type holds no `T`, so any lifetime fits. Any package can use it for its own ids. Not tried yet. **Pick**, once a program meets the error.
  - It stays, and the error says to hold a `String`.

## Not in it

- **Written to a file and read back**, with the versions, by `hype.serial`: which slots are free, and in what order they are used again, has to be kept too, which `slotmap` [does not](https://github.com/orlp/slotmap/issues/104).

## The plan

1. **`index_mut` last**, in the compiler and in the bootstrap, with cases in the shared tests: an assignment, `+=`, a method, one place inside another, a `Map`, a right side that changes what is indexed, and an index that is not there. The rule goes to `DESIGN.md`, beside "What is written first runs first".
2. **`Runs<T>`**, with tests at the ends of each run, for a type of no size, and for values with a destructor.
3. **`SlotMap` and `Id`**. Tests: an id after its slot is used again, the last version, `update` whose closure adds, removes, clears, puts another list in its place, and calls `update` again, and each value ended once. Against a `Map` from numbers, over random steps.
4. **`SideTable`**, with the same: a stale id, an older one, `sweep`, and the last value moved into a gap.
5. **Benches** of `add`, a search and a walk, beside those of `Map`. The decisions go to `library/AGENTS.md`, and this file goes.
