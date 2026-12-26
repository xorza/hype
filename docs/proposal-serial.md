# Values to text and bytes, and back

A package, `hype.serial`: a type says once that it can be written and read, and four formats do it. The facts are [here](research/2026-12-26-serialization.md).

## Why

A program that saves its state, sends a message or reads its settings writes that code by hand today. `compiler/hype/lsp` has 519 lines of JSON that no other package can use.

## What it looks like

```
use serial.{Decode, Encode, Layout, Lists, Was, json, packed, saved, text}

@derive(Encode, Decode)
struct Save {
    level: u32,
    @Was(name: "hero_name") name: String,   // an older save calls it so
    lives: u32 = 3,                         // an older save has none
    items: Vec[Item],
    place: Option[Place],
}

@derive(Encode, Decode)
enum Item { Key, Potion(heals: u32) }

file.write(saved.write(heap, &save, Lists.ByRows).as_slice())?     // with its schema: a later `Save` reads it
let save: Save = saved.read(heap, bytes)?

let bytes = packed.write(heap, &save, Lists.ByRows)     // with none: the smallest, for the same types alone
let line = json.write(heap, &save, Layout.OneLine)?
let shown = text.write(heap, &save, Layout.Pretty)
```

`json`, on one line and `Pretty`:

```
{"level":7,"name":"Ann","lives":3,"items":["Key",{"Potion":{"heals":20}}],"place":null}

{
  "level": 7,
  "name": "Ann",
  "lives": 3,
  "items": [
    "Key",
    {
      "Potion": {
        "heals": 20
      }
    }
  ],
  "place": null
}
```

`text`, on one line and `Pretty`:

```
Save(level: 7, name: "Ann", lives: 3, items: [Key, Potion(20)], place: None)

Save(
    level: 7,
    name: "Ann",
    lives: 3,
    items: [
        Key,
        Potion(20),
    ],
    place: None,
)
```

## The four formats

| | For | A changed type | Read by people |
|---|---|---|---|
| `json` | other programs | by names | yes |
| `text` | settings and assets, in Hype's own syntax | by names | yes |
| `saved` | files, and messages between versions | by the schema in it | no |
| `packed` | memory, a cache, two halves of one program | **never** | no |

`saved` is a head, the schema and then the very bytes of `packed`.

## The library

```
export trait Encode {
    fn encode[S: Sink](self: &Self, to: &mut S) { ... }
    /// The items of a list, in the order that `S` has them.
    fn encode_items[S: Sink](items: &[Self], to: &mut S) { ... }
}
export trait Decode {
    fn decode[S: Source](from: &mut S) -> Result[Self, ReadError] { ... }
    fn decode_items[S: Source](from: &mut S, len: usize) -> Result[Vec[Self], ReadError] { ... }
    /// What a field is of which nothing was written and that has no default: `None` of an `Option`.
    fn where_missing() -> Option[Self] { None }
}
/// Where a value goes, piece by piece, and where it comes from. Each format is one of either.
export trait Sink { ... }
export trait Source { ... }

/// What a field or a variant was called in older data.
export struct Was { export name: &Str }
/// How the names of a type's fields and variants are spelled in JSON, and the name of one alone.
export struct JsonNames { export spelling: Spelling }
export struct JsonName { export name: &Str }
/// An enum's variant is told by a member of this name beside its fields.
export struct JsonTag { export name: &Str }
export enum Spelling { Camel, Pascal, Kebab }

export enum Layout { OneLine, Pretty }
/// How a list of structs goes to bytes: a value after another, or a field of all of them after another.
export enum Lists { ByRows, ByColumns }

export struct ReadError { export kind: ReadErrorKind, export at: usize, export path: String }
export enum ReadErrorKind { CutShort, WrongKind, OutOfRange, Missing, Unknown, Twice, TooDeep, NotUtf8, Malformed, MoreAfter, OtherFormat }

// json
export fn write[T: Encode](heap: Heap, value: &T, layout: Layout) -> Result[String, NotFinite]
export fn read[T: Decode](heap: Heap, text: &Str) -> Result[T, ReadError]
export fn read_strict[T: Decode](heap: Heap, text: &Str) -> Result[T, ReadError]    // a member of no field is an error
export struct Json { ... }                                  // a value of any shape, with `Encode` and `Decode`
// text
export fn write[T: Encode](heap: Heap, value: &T, layout: Layout) -> String
export fn read[T: Decode](heap: Heap, text: &Str) -> Result[T, ReadError]
// saved and packed
export fn write[T: Encode](heap: Heap, value: &T, lists: Lists) -> Vec[u8]
export fn write_to[T: Encode](value: &T, lists: Lists, out: &mut Vec[u8])     // after what is there, in room the caller keeps
// saved, whose head says how its lists go
export fn read[T: Decode](heap: Heap, bytes: &[u8]) -> Result[T, ReadError]
// packed, which is told what it was written with
export fn read[T: Decode](heap: Heap, bytes: &[u8], lists: Lists) -> Result[T, ReadError]
```

## Decided

What is built is decided in the [package's own document](../library/serial/AGENTS.md): what holds for every format, and JSON. Beside that:

- **A type with nothing in it takes one byte** in the formats of bytes, so a length always costs what it says.

**Hype's syntax**

- **`text` is written by the rules of the language's own syntax**: a variant with one field has it unnamed, `Potion(20)`, as [`DESIGN.md`](DESIGN.md) has it, and one with none is its name. Hype's parser and `hype fmt` take it. It is no program, as a `String` is made by a heap and a list by a call. `inf` and `NaN` are written as `Show` does.
- **A variant stands without its enum**, as `Show` writes it, and `Item.Potion(20)` is read too. Cost: a variant that gains a field is written another way, so an older text of it is an error.
- **It reads what a person writes**: comments, `0xff`, `1_000`, and a comma at the end.
- **`Pretty` breaks at each field by four spaces**, and a list of numbers alone stays on its line up to 100 columns, as in JSON. Refused: just what `hype fmt` gives, which puts a short struct on one line, so one changed field changes a line of ten.
- **A struct's name is written, and a name that is read must be that of the type there**, or one it had by `@Was`. The user's choice. `Sve(level: 7)` is the error `Unknown` at the name, which says what is expected. A struct with no name is an error too, so there is one way to write it. Refused: no names, as Zig's.
- **A field that is not known is an error**, as a person wrote it.
- **It is not `Show`**, which is for people and which a type may write as it likes.

**Bytes**

- **A whole number takes 1 to 9 bytes, with its length in the first**, small ones as themselves, and one with a sign by zigzag. It is as small as LEB128 and was read up to 1.4 times as fast. Refused: LEB128; bincode's marks, 10 to 26% larger; whole widths, by which the benchmark's log is 1.4 times as large.
- **`u8`, `i8`, `bool` and floats stand as they are**, a text is its length and its bytes, an enum the place of its variant.
- **How lists of structs go is the caller's to say, `ByRows` or `ByColumns`.** The user's choice. Rows are for short messages and what is read often. Columns are for long lists that are packed after: the same log was no smaller by itself, and 21% smaller by gzip and 16% by zstd. It was 1.1 times as fast to write and took 1.1 times
  as long to read. Cost: `saved.read` has the code of both for each type.
- **Both are one derive**: a list asks its format, and goes over its items field by field. A struct in a field stays whole in its column. Refused: a column for each number at any depth, in the fewest bits, as bitcode, 3 to 11% smaller than rows in the benchmark: several times the code, and its speed is of vector code, which our compiler does not make.
- **A list of floats, of bytes, or of structs of those alone goes by one copy** where its fields lie in memory as they are written, which is looked at and never assumed. For 6 MB of triangles 6 times as fast to write and 50 to read.
- **Texts are copied out.** Refused: values read in place, as rkyv, which are 1.4 to 1.6 times as large in the benchmark and are types of their own.
- **`packed` has no head, no name and no check.** Read as another type it gives an error or a wrong value, never worse, and its documentation begins with that.

**The schema**

- **`saved` holds the names and kinds of its types, and a field is found by its name**, as in Avro. So nobody numbers a field. Refused: numbers, as Protocol Buffers, a second name for each field that must never be used again; a number of a version with markers for each change, as `revision`, by which every change is written down by hand.
- **What may change**: a field added with a default or as an `Option`, taken out, moved, renamed with `@Was`, made an `Option`, or widened, `u8` to `u32`, `f32` to `f64`, a whole number to a float that holds each. Variants may be added, moved and renamed. Anything else is an error that names the field and both kinds.
- **An old program reads a newer file by the same rules**, and a variant it does not know is an error.
- **Where the schema is that of the type itself, it is read as `packed` is.** So a file of today costs its head alone, and one of yesterday was read in 1.7 times the time, by a prototype that looks for each name anew. The names are looked up once here.
- **It begins with four bytes that say what it is, one for the version of the format and one for how its lists go**, so another file is told as one.
- **The schema stands in each file or message.** Left out until a program needs it: a hash in its place for many short messages, as Avro has.
- **For it reflection tells `T.id`**, a number that two types share only where they are one, as Rust's [`TypeId`](https://doc.rust-lang.org/std/any/struct.TypeId.html). A type that holds itself is then listed once. Refused: its name, which two modules may both have, and by which a file would be read wrong.

**Left out until a program needs one**: a list written or read as it comes, from a file; a checksum and packing, which `hype.deflate` does after; CBOR and MessagePack, each one more `Sink` and `Source`.

## The plan

4. **`packed`**, by rows and by columns, with the copy of whole lists. Its bytes are written down in the documentation and held by tests. Bytes cut short and changed at random give an error or a value, never a panic.
5. **`saved`**: the schema and its reading, a test for each change above and each that is refused, in both orders of lists, and files of the first version kept in the repository and read for good.
6. **`text`**: what it writes comes back as it was, and the compiler's parser takes it.
7. **Speed**: benches of the log and the triangles for each format, and what the prototype lost by allocating the name of each member.
