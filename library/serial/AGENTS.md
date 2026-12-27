# `hype.serial`

Values to text and bytes, and back. The language server goes by its JSON, so the bootstrap builds it and it uses only what the bootstrap knows.

`Encode` and `Decode` are derived, and alone see a program's types. They speak to a `Sink` and from a `Source`, of which each format has one:
`json/json_sink.hype` and `json/json_source.hype`, `packed/byte_sink.hype` and `packed/byte_source.hype`, which `saved` goes by too, and `text/text_sink.hype` and `text/text_source.hype`. `page.hype` is how a text is laid out and `cursor.hype` how one is gone through, for JSON and for Hype's syntax, and `name.hype` what a
field is called in each.

**All of it**

- **One derive for each way, and the format is a type parameter.** Refused: a derive for each format, by which a type names every format it is ever written in; a tree of values between,
  which allocates each value twice.
- **`Encode` and `Decode` are two**, as a type that holds a `&Str` is written and never read. As Swift's and serde's.
- **A field that is missing takes its default, `lives: u32 = 3`**, then `None` where it is an `Option`, and is an error else. It is what [arguments](../args/AGENTS.md) do, by the
  same default of the field.
- **An `Option` of what may itself be written as `None` is an error as the program is compiled**, since JSON has one `null` for both.
- **Reading never panics and never trusts.** 128 values deep at most, as `serde_json`. Room for at most 1 MiB is made ahead by a length, as serde does.
- **An error says what, where and in which field**, `items[3].heals: expected a number, at 118`, and owns its text.
- **A type with a rule writes its own `decode`** and fails there. Refused: a marker that names a check.
- **Two fields that a reader could take for each other are an error as the program is compiled**, by what they are called and by what they were, `@Was`, in each format.
- **What is held by many is not written**: `Box` has its value's traits, and no shared pointer has any, as each holder would read back a copy.

**JSON**

- **What is ambiguous is an error, as in [Go's second version](https://go.dev/blog/jsonv2-exp)**: two members of one name, half a surrogate and anything after the value are errors.
  Two members of one name inside a member that no field has are passed with it: to find them is to keep every name.
- **A member that no field has is passed, and `read_strict` makes an error of it**, as serde and Go. Whoever sends it may add to it and break no one. Cost: a misspelled name of an
  `Option`, or of a field with a default, is told by `read_strict` alone.
- **A variant is `{"Potion": {"heals": 20}}`, and `"Key"` where it has no field**, as in serde and Swift. `@JsonTag(name: "type")` makes it `{"type": "Potion", "heals": 20}`, for what
  others define. Refused: `{"Potion": 20}` for one field, which a second field changes. The tag may stand anywhere, so the object is gone through for it first, and none of its fields is kept in a tree.
- **`None` is `null`, and `@JsonOmit` leaves the member out**, as some formats tell the two apart, which the
  [language server protocol](https://microsoft.github.io/language-server-protocol/specifications/lsp/3.17/specification/) does. It stands on the field, as Go's `omitzero` and serde's
  `skip_serializing_if`, so one struct may have both. Refused: one of the two for every `None`; an option of the writer, which knows no field.
- **`@JsonNames` and `@JsonName` are for JSON alone**: its names are given by others, and those of the other formats are ours. A name is spelled as the program is compiled. A word starts after a `_` and
  at a capital, and capitals in a row are one, `HTTPServer` as `httpServer`, as in [Heck](https://docs.rs/heck/latest/heck/).
- **A number is written with all its digits**, a `u64` past 2^53 too, and read exactly. Cost: JavaScript rounds it, so an id for a browser is a text.
- **A NaN or an infinity is the error `NotFinite`**, as in Go. Refused: `null`, as serde, by which a number is lost and nothing says so.
- **`Pretty` breaks at each member by two spaces, and a list of numbers alone stays on its line** up to 100 columns. No option for the width of a step.
- **A map is an object where its key is a text, a whole number or a variant with no field**, and any other key is an error as the program is compiled. A `Map` has no order, so for equal bytes of
  equal values take an `OrderedMap`.
- **`Json` is an enum of what JSON has, with the digits of its numbers kept**, and its members in the order of their names. It is for what has no type of its own, and reading to a struct makes none.
- **`JsonForm` makes the lines of a [log](../std/AGENTS.md#the-log) JSON**, and has no effect, as an effect that a package uses is one that each program which names it has to grant. Refused: a `Log` of
  its own here, by which reading a file of settings would take a grant of `Out`. The fields stand in an object of their own, so none has the name of the time, and of two of one name the inner stands.
- **Held to [JSONTestSuite](https://github.com/nst/JSONTestSuite)**, whose texts are in `json/suite.hype`. Where the suite leaves the answer open or takes two members of one name, our rule stands there.

**Bytes**

What they are is in the documentation of `packed.hype`, and `packed/tests.hype` holds it.

- **A whole number takes 1 to 9 bytes, with its length in the first**, small ones as themselves, and one with a sign by zigzag. It is as small as LEB128 and was
  [read up to 1.4 times as fast](../../docs/research/2026-12-26-serialization.md#what-it-costs), as [vu128](https://john-millikin.com/vu128-efficient-variable-length-integers) found too. Refused: LEB128; bincode's marks, 10 to
  26% larger; whole widths, by which the [benchmark's](https://github.com/djkoloski/rust_serialization_benchmark) log is 1.4 times as large.
- **How a list of structs goes is the caller's to say, `ByRows` or `ByColumns`.** The user's choice. Rows are for short messages and what is read often. Columns are for long lists that are packed after: the same log was no
  smaller by itself, and 21% smaller by gzip and 16% by zstd.
- **Columns are kept by the format alone**, which has a buffer for each field as it writes and a place in each as it reads. So one body of a type does both, and a type that writes itself goes by columns with its rule held.
  Cost: a list has the lengths of its columns before it. Refused: a list that goes over its items once for each field, by which every type has the code of both ways and the rule of an item is passed over.
- **The outermost list that has structs goes by columns, and those in it by rows**, so a short list has no lengths of its own. Refused: a column for each number at any depth, in the fewest bits, as
  [bitcode](https://github.com/SoftbearStudios/bitcode), 3 to 11% smaller than rows in the benchmark: several times the code, and its speed is of vector code, which our compiler does not make.
- **A list of bytes or of floats goes by one copy, and one of structs field by field**, some 0.4 µs for a triangle of 12 floats. Refused: one copy of structs that lie in memory as they are written: it is `unsafe` code, which every program that
  names the package would have to allow, also one that only reads JSON; and nothing tells a derived `decode` from one with a rule, which such a copy passes over. The bytes are the same either way.
- **A type with nothing in it takes one byte**, so a length always costs what it says, and none has more room made for it than there are bytes.
- **Texts are copied out.** Refused: values read in place, as [rkyv](https://rkyv.org), which are 1.4 to 1.6 times as large in the benchmark and are types of their own.
- **`packed` has no head, no name and no check.** Read as another type it gives an error or a wrong value, never worse, and its documentation begins with that.
- **`ReadError` is one pointer**, as [serde_json's](https://github.com/serde-rs/json/blob/master/src/error.rs), since each value comes back beside one: the log was read in half the time so.

**The schema**

Its bytes are in the documentation of `saved.hype`, with what may change in a type that still reads an older file.

- **`saved` has the names and kinds of its types before the value, and a field is found by its name**, as in [Avro](https://avro.apache.org/docs/1.12.0/specification/#schema-resolution). So nobody
  numbers a field. Refused: numbers, as [Protocol Buffers](https://protobuf.dev/programming-guides/proto3/#updating), a second name for each field that must never be used again; a number of a version with markers
  for each change, as [`revision`](https://docs.rs/revision/latest/revision/), by which every change is written down by hand.
- **What may change is what no value is lost by**, and any other change is `OtherType` with the field and both kinds before a value is read, also where the list is empty. So a type that broke its files says so at the first of them.
- **The rules are the same in both ways**, so an older program reads a newer file. A variant that it does not know is an error where a value is it, as nothing stands for one.
- **A file of today is read as `packed` is**, since its schema is the very bytes of the type's own, which are computed as the program is compiled. For an older one the names are looked up
  once, ahead, and it is read in 1.4 times the time.
- **A type tells its `shape` beside its `encode`**, and by itself where both are derived. Writing holds it to that, at 1.5 times the time of `packed`, and panics where it does otherwise: such a file could never be read.
  Refused: the check in debug alone, by which a release writes it.
- **The schema stands in each file or message.** Left out until a program needs it: a hash in its place for many short messages, as Avro has.
- **A type that holds itself is known by `T.id`**, a number that two types share only where they are one, as Rust's [`TypeId`](https://doc.rust-lang.org/std/any/struct.TypeId.html). Refused: its name, which two modules may both have, and by
  which a file would be read wrong.
- **The format may change, and an old file is then not read**, as [no version promises anything](../../docs/DESIGN.md#packages). `saved/first_version.hype` holds bytes written down, so a change is seen and not made by accident. That a program reads what an earlier form *of its own types* wrote is what the format is for, and stays.

**Hype's syntax**

What it looks like is in the documentation of `text.hype`. The parser of the compiler takes what it writes, which the language server's `values.hype` holds.

- **`text` is written by the rules of the language's own syntax**: a variant with one field has it without its name, `Potion(20)`, one with none is its name, and `Some(3)` is written so. It is no program, as a
  `String` is made by a heap. Cost: a variant that gains a second field, and a field that becomes an `Option`, are written another way, so an older text of either is an error.
- **A map is a list of its entries, `[(key: "a", value: 1)]`**, as the language has no literal of a map and gives the entries of one so. Refused: `{"a": 1}`, which is no expression of the language.
- **A variant stands without its enum**, as `Show` writes it, and `Item.Potion(20)` is read too, where the enum is that one.
- **It reads what a person writes**: comments, `0xff`, `1_000`, and a comma at the end. A number has no suffix, as its type is known, and a text stands on one line and has no `${name}`.
- **`Pretty` breaks at each field by four spaces**, and a list of numbers alone stays on its line up to 100 columns, as in JSON. Refused: just what `hype fmt` gives, which puts a short struct on one line, so one
  changed field changes a line of ten.
- **A struct's name is written, and what is read must have the name of the type there**, or the one it had by `@Was`. The user's choice. `Sve(level: 7)` is an error that says the name it expected, as is a struct with no
  name, so there is one way to write it. Refused: no names, as [Zig's](https://ziglang.org/documentation/master/std/#std.zon).
- **A field that is not known is an error**, as a person wrote it.
- **It is not `Show`**, which is for people and which a type may write as it likes.

**Left out until a program needs one**: a list written or read as it comes, from a file; a checksum and packing; [CBOR](https://www.rfc-editor.org/rfc/rfc8949) and [MessagePack](https://msgpack.org), each one more `Sink` and `Source`.
