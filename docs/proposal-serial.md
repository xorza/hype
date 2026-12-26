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

**All of it**

- **One derive for each way, and the format is a type parameter.** Refused: a derive for each format, by which a type names every format it is ever written in; a tree of values between, which allocates each value twice.
- **`Encode` and `Decode` are two**, as a type that holds a `&Str` is written and never read. As Swift's and serde's.
- **A field that is missing takes its default, `lives: u32 = 3`**, then `None` where it is an `Option`, and is an error else. It is what [arguments](proposal-args.md) do, by the same `f.default`.
- **An `Option` in an `Option` is an error as the program is compiled**, since JSON has one `null` for both.
- **Reading never panics and never trusts.** 128 values deep at most, as `serde_json`. A length is held to the bytes that are left, and room for at most 1 MiB is made ahead by one, as serde does. A type with nothing in it takes one byte, so a length always costs what it says.
- **An error says what, where and in which field**, `items[3].heals: expected a number, at 118`, and owns its text.
- **A type with a rule writes its own `decode`** and fails there. Refused: a marker that names a check.
- **`Map` and `OrderedMap` are lists of `(key:, value:)`**, as their own methods give entries, and in JSON an object where the key is a text, a whole number or a variant with no field. Any other key is an error as the program is compiled. A `Map` has no order, so for equal bytes of equal values take an `OrderedMap`.

**JSON**

- **What is ambiguous is an error, as in [Go's second version](https://go.dev/blog/jsonv2-exp)**: two members of one name, half a surrogate and anything after the value are errors.
- **A member that no field has is passed, and `read_strict` makes an error of it.** The user's choice, as serde and Go. Whoever sends it may add to it and break no one. Cost: a misspelled name of an `Option`, or of a field with a default, is told by `read_strict` alone.
- **A variant is `{"Potion": {"heals": 20}}`, and `"Key"` where it has no field**, as in serde and Swift. `@JsonTag(name: "type")` makes it `{"type": "Potion", "heals": 20}`, for what others define. Refused: `{"Potion": 20}` for one field, which a second field changes.
- **A number is written with all its digits**, a `u64` past 2^53 too, and read exactly. Cost: JavaScript rounds it, so an id for a browser is a text.
- **A NaN or an infinity is the error `NotFinite`**, as in Go. Refused: `null`, as serde, by which a number is lost and nothing says so.
- **`Pretty` breaks at each member by two spaces, and a list of numbers alone stays on its line** up to 100 columns. No option for the width of a step.
- **`@JsonNames` and `@JsonName` are for JSON alone**: its names are given by others, and those of the other formats are ours.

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

1. **The language**: `f.has_default` and `f.default`, as in [arguments](proposal-args.md#the-plan), whichever lands first, and `T.id`, in both compilers and `DESIGN.md`.
2. **The traits and JSON**: `Encode`, `Decode`, `Sink`, `Source`, errors, `json` in both layouts and both ways to read, `Json`. Held to [JSONTestSuite](https://github.com/nst/JSONTestSuite), and each type of `core` there and back by `Made` values.
3. **JSON of others**: `@JsonNames`, `@JsonName`, `@JsonTag`, maps. The language server goes by it, and its `json.hype` and `json_writer.hype` go. So the bootstrap in C compiles the package too.
4. **`packed`**, by rows and by columns, with the copy of whole lists. Its bytes are written down in the documentation and held by tests. Bytes cut short and changed at random give an error or a value, never a panic.
5. **`saved`**: the schema and its reading, a test for each change above and each that is refused, in both orders of lists, and files of the first version kept in the repository and read for good.
6. **`text`**: what it writes comes back as it was, and the compiler's parser takes it.
7. **Speed**: benches of the log and the triangles for each format, and what the prototype lost by allocating the name of each member.
