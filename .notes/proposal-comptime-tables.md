# Data known at compile time

A `&` to a `comptime` value, or to a constant written in place, refers to data of the executable and lives as long as the
program. A table may hold texts and references. Facts are in
[`research/`](research/2026-12-23-optimizing-backend.md#tables-known-at-compile-time).

```hype
comptime PRIMES: Array[u32, 4] = [2, 3, 5, 7]
comptime NAMES = ["red", "green", "blue"]

fn primes() -> &[u32] { &PRIMES }             // now an error: the copy ends with the call
fn weekend() -> &[Day] { &[.Sat, .Sun] }      // a constant in place
fn name(color: usize) -> &Str { NAMES[color] }

sort(&mut PRIMES)                             // an error: `PRIMES` is known at compile time and never changes
```

Now each use copies the whole table to the stack, `PRIMES[i]` too, and the copy ends with its statement.

## Decisions

- **`&NAME` of a `comptime` binding refers to the binding's own data**, and so do `NAME[i]`, `NAME.len()` and
  `for x in &NAME`, which copy nothing more than they read. Refused: the copy kept, by which a function gives a table through a
  closure, or builds it on the heap.
- **Only where its type is `Copy`.** A value with a destructor would end once for each use, and an `Atomic` would be one
  place that every use changes. Rust [does so](https://doc.rust-lang.org/reference/destructors.html#constant-promotion) of
  a value with neither a destructor nor interior mutability. A `&` to another is of a copy, as now, and the error where it
  lives too short says that the type is not `Copy`. Cost: a plain struct needs `@derive(Copy)` to be lent for good.
- **A constant in place is lent for good too: `&[1, 2]`, `&5`, `&Point(x: 0, y: 0)`.** It is a literal, one with a `-`
  before it, a `comptime` binding's name, or a struct, a tuple, an array or a variant of constants, of a type that is
  `Copy` and names no type parameter. As [Rust](https://doc.rust-lang.org/reference/destructors.html#constant-promotion).
  Refused: `comptime` names alone, the smaller rule. Cost: whether a value lasts is no longer said by a name.
- **An operator and a call make no constant**: `&(a + 1)`, `&(1 / 0)` and `&f()` are of a value that ends with its
  statement, whatever they hold. So nothing is computed where a reference is taken, and nothing can fail there. Rust took
  operators and calls in, and [had to narrow it](https://rust-lang.github.io/rfcs/3027-infallible-promotion.html), as a
  division by zero in a branch that never runs stopped the build. `comptime` is how a program asks for a value to be
  computed.
- **A `comptime` parameter of a generic is no binding here**: `&N` is of a copy. Its data would be each instance's own.
  Refused until a program needs it.
- **`&mut NAME` is an error**, and so is a method that takes `NAME` by `&mut`, of any type: it changed a copy that nobody
  saw. `NAME[0] = 3` is one already. `mut mine = NAME` makes a copy to change. Refused: a warning, as Rust's
  [`const_item_mutation`](https://doc.rust-lang.org/rustc/lints/listing/warn-by-default.html#const-item-mutation), after
  which the change is still lost. `&mut [1, 2]` stays, a new value with no name to mistake it for.
- **Whether two of them have one address is not said**, as of [Rust's
  constants](https://doc.rust-lang.org/reference/items/constant-items.html), so equal data may be written once.
- **A `comptime` value may hold references**: to texts, to other such data, and to constants in place, so
  `comptime NAMES = ["a", "b"]` and `comptime SMALL: &[i32] = &[1, 2]` are values. What it cannot hold is a reference to a block of the
  heap, a `fn` or a `dyn`, which stay "not checked yet", and one to a local of the run, an error that says what ended.
  Refused: a table of positions in one long text, which every program would write anew.

## In the compilers

Both change together: the one in Hype uses its tables by reference, and is built by the other.

```rust
struct Global { def: Option<DefId>, ty: TyId, bytes: Run, links: Run }   // `def`: none for a constant in place
struct GlobalLink { at: u64, target: LinkTarget, offset: u64 }           // the pointer at `at` in the bytes, 8 of them
enum LinkTarget { Text(Symbol), Global(GlobalId) }

Rvalue::Lend(GlobalId)          // a reference to the data: no loan, no end
```

- **`Operand::Global` goes.** A `comptime` name is the place behind a `Lend`: `K[i]` reads `(*_2)[_3]`, and naming a value
  whole copies out of that place. So there is one way to its bytes, a value held in one or two words is read as any other,
  and the copy of a table for each index is gone.
- **A constant in place is written to its bytes from the `Hir`**, field by field at its offsets, by a `ConstantWriter`.
  Refused: a run of the interpreter for each, which compiles a body to give what is already written.
- **The interpreter keeps such data beside its texts**, held from the call on, and a write to it is undefined, as to a
  text. Its result finds the target of each pointer among those, and makes the links.
- **An address in data is a second kind of `DataRelocation`**, beside the distance a table's slot is: eight bytes, to a
  datum and an offset in it. The ELF file does not move, so the linker writes the address. In the Mach-O file such data
  stands in `__DATA_CONST`, in the chain the loader follows for the imports. The PE file gets a relocation table, of its
  64-bit [kind](https://learn.microsoft.com/en-us/windows/win32/debug/pe-format), where it has any. Refused: distances in
  place of addresses, as a `&Str` in a table is then no `&Str`.

## Plan

- [ ] **1. A name's own data.** `Rvalue::Lend`, with `Operand::Global` gone: the lowering, the borrow check, the
  interpreter, and the machine code, in both compilers. Cases: a table returned, kept in a struct and passed on; one of a
  number and of a tuple; two references held at once; an index that copies one element, in the `Mir`; a type that is not
  `Copy`; an unsafe write through a pointer to it, by the interpreter. Tables bound in a body and in a generic function.
- [ ] **2. `&mut NAME` is an error**, with its text, in both. Cases: `&mut`, a method by `&mut self`, a part of it, a type
  that is not `Copy`, and `mut mine = NAME` beside each.
- [ ] **3. Constants in place.** `ConstantWriter`, in both. Cases: each form, nested; `-1`; what is none, by an operator,
  a call, an index and a type parameter, each an error where it is kept; one in a branch that never runs; padding as
  zeros.
- [ ] **4. References in data.** Links, from the interpreter to the three formats, in both. The reader of executables in
  `corpus` checks each. Cases: a table of texts, of slices of different lengths, one inside another, the same text twice;
  an array over a page, whose chain goes on; a local, a block of the heap and a `fn`, each refused. Run on all four
  systems by CI.
- [ ] **5. The code in Hype uses it.** The loops over `LANG_ITEMS` and `LANG_OPERATORS`, and `sources_at`, which gives
  each source to a closure, and gives back `&[.Inner(0)]` or a list of the program's. A `match` stays where it is clearer.
- [ ] **6. The text.** In `DESIGN.md`: the rules under [Lifetimes](../DESIGN.md#lifetimes) and with `comptime`. In
  [`codegen`](../compiler/rust/crates/codegen/AGENTS.md): that the PE file has no relocation table, as nothing in it is an
  address. If [`from static`](proposal-result-sources.md) has landed, its lines on tables. Then this proposal is deleted.
