# Values as text and as bytes

2026-12-26. For the proposal on [serialization](../proposal-serial.md).

## What reflection does today

Tried with the compiler of `589c45b3`, by a prototype of some 500 lines.

- **One derive writes and reads JSON and bytes**, by a trait's default that is generic over the format. Structs, enums, lists, options and texts came back as they were.
- **A struct is read with its fields in any order**, by a slot for each, as [for a command line](2026-12-26-args-math-images-desktop.md#what-reflection-reads-today).
- **A list of structs goes field by field by the same derive**, and comes back the same.
- **No list of the fields' names can be built**, as a `comptime for` stands in no array. A reader is asked of each name in turn, `is_it(name, index)`.
- **An error that holds a `&Str` ties every value read to what it was read from**, so an error owns its text.
- **A name is turned into another as the program is compiled**: `user_id` into `userId`, and a hash of a type's names.
- **Nothing tells two types of one name apart.** `T.name` says `Tree` for a `Tree` of any module, and a `fn` is not compared. A list of types that holds a type of its own kind needs it.
- **Whether a struct's fields lie as they are written is seen as it runs**, by their addresses: `Vec3` of three `f32`, and a struct with one in it, lie so.

## What it costs

A high-end laptop processor with x86-64 Linux, by `hype bench`, each ±10 to 25%. The prototype is not tuned.

10,000 records of a web server's log, each of four texts and numbers, 10 fields and a date of 6. The shape is that of the [benchmark for Rust](https://github.com/djkoloski/rust_serialization_benchmark), and the values are not, so sizes and times are not to be held to its own.

| | Size | Write | Read |
|---|---|---|---|
| bytes, a record after another | 549,793 | 0.48 ms | 3.6 ms |
| the same, read as a later type by the schema | | | 5.9 ms |
| bytes, a field of all records after another, by the same derive | 549,793 | 0.43 ms | 3.9 ms |
| the same, written by hand for this type | 549,994 | 0.34 ms | not tried |
| JSON on one line | 2,048,405 | 5.7 ms | 17.5 ms |

Packed after, by the tools' own defaults, gzip of 6 and zstd of 3:

| | gzip | zstd |
|---|---|---|
| a record after another | 152,406 | 137,676 |
| a field after another | 120,519 | 115,431 |
| JSON | 238,897 | 258,950 |

The records are made by chance from few texts, so a real log packs otherwise.

30,000 texts of their own take 1.1 ms to make, some third of a read. The later type had one field fewer, one wider and in another place, and a new one that may be missing. Its fields were found by their names.

125,000 triangles, 6 MB of `f32`:

| | Write | Read |
|---|---|---|
| a number at a time | 10.4 ms | 39 ms |
| by one copy | 1.6 to 1.8 ms | 0.8 ms |

100,000 whole numbers, as they are written:

| | LEB128 | [bincode's](https://docs.rs/bincode/2.0.1/bincode/config/struct.Configuration.html), a mark and 2, 4 or 8 bytes | The length in the first byte |
|---|---|---|---|
| below 100: size, read | 100,000, 85 µs | 100,000, 42 µs | 100,000, 59 µs |
| of up to 32 bits: size, read | 268,364, 797 µs | 337,558, 649 µs | 268,364, 563 µs |
| below 60,000: size, read | 272,294, 429 µs | 299,086, 406 µs | 272,294, 383 µs |

## What others do

- **The [benchmark for Rust](https://github.com/djkoloski/rust_serialization_benchmark)**, of 2026-12-08, its log and its saved game:

  | | Log: size, write, read | Game: size, write, read |
  |---|---|---|
  | bitcode, by columns | 704 KB, 0.16 ms, 1.44 ms | 328 KB, 0.10 ms, 1.12 ms |
  | postcard, by rows with LEB128 | 725 KB, 0.27 ms, 1.95 ms | 367 KB, 0.30 ms, 1.70 ms |
  | wincode, by rows of whole widths | 1,046 KB, 0.14 ms, 1.63 ms | 567 KB, 0.17 ms, 1.56 ms |
  | rkyv, read in place | 1,011 KB, 0.23 ms, 1.81 ms | 604 KB, 0.24 ms, 1.67 ms |
  | serde_json | 1,827 KB, 2.35 ms, 4.64 ms | 1,623 KB, 2.44 ms, 5.56 ms |

- **[bitcode](https://github.com/SoftbearStudios/bitcode)** puts each field of all values together, is made for a compiler that turns loops into vector code, and names a stable format as no goal of its own.
- **[Avro](https://avro.apache.org/docs/1.12.0/specification/#schema-resolution)** writes the schema with the data, finds fields by name, passes what the reader does not know, takes a default for what is missing, and widens numbers. It tells a schema by a hash where many small messages share one.
- **[Protocol Buffers](https://protobuf.dev/programming-guides/encoding/)** writes a number before each field, which its author picks and never uses again.
- **[revision](https://github.com/surrealdb/revision)** writes one number of a version, and the type says by markers in which each field came and went.
- **[vu128](https://john-millikin.com/vu128-efficient-variable-length-integers)** puts the length of a number in its first byte and found LEB128's reader at a fifth of its speed.
- **JSON.** [RFC 8259](https://www.rfc-editor.org/rfc/rfc8259#section-4) leaves open what two members of one name mean. [I-JSON](https://www.rfc-editor.org/rfc/rfc7493#section-2.3) forbids them, and lone halves of surrogates, and warns of whole numbers past 2^53. [Go's second version](https://go.dev/blog/jsonv2-exp) turned from taking two of a name to an error. Of a member that no field has, Rust's [serde](https://serde.rs/container-attrs.html#deny_unknown_fields) and Go say nothing unless told to, and [Kotlin](https://kotlinlang.org/api/kotlinx.serialization/kotlinx-serialization-json/kotlinx.serialization.json/-json-builder/ignore-unknown-keys.html) makes an error of it unless told not to.
- **An enum in JSON** is `{"Circle": {"radius": 1.5}}` in [serde](https://serde.rs/enum-representations.html) and in [Swift](https://github.com/swiftlang/swift-evolution/blob/main/proposals/0295-codable-synthesis-for-enums-with-associated-values.md). serde has three more by a marker, of which `{"type": "Circle", "radius": 1.5}` is common in other languages.
- **The language's own syntax for data**: Zig's [ZON](https://github.com/ziglang/zig/blob/master/lib/std/zon.zig) is a subset of Zig, but for `nan` and `inf`, and names no type. Rust's [RON](https://github.com/ron-rs/ron) looks like Rust, and a struct's name may be there.
- **Limits**: `serde_json` reads [128 values deep](https://github.com/serde-rs/json/blob/master/src/de.rs), and serde makes room for [1 MiB at most](https://github.com/serde-rs/serde/blob/master/serde_core/src/private/size_hint.rs) by a length that it reads.
- **[JSONTestSuite](https://github.com/nst/JSONTestSuite)** has files that a reader of JSON must take, must refuse, and may do either with.
