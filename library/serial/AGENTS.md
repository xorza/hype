# `hype.serial`

Values to text and bytes, and back. The language server goes by its JSON.

`Encode`, `Decode` and `Shaped` are derived, and alone see a program's types.

- **One derive for each way, and the format is a type parameter.**
  - Refused: a tree of values between, which allocates each value twice.
- **`Encode` and `Decode` are two**, as a type that holds a `&Str` is written and never read.
- **A field that is missing takes its default, `lives: u32 = 3`**, then `None` where it is an `Option`, and is an error else. It is what [arguments](../args/AGENTS.md) do, by the same default of the field.
- **An `Option` of what may itself be written as `None` is an error as the program is compiled**, since JSON has one `null` for both.
- **Reading never panics and never trusts.** 128 values deep at most, as `serde_json`. Room for at most 1 MiB is made ahead by a length, as serde does.
- **An error says what, where and in which field**, `items[3].heals: expected a number, at line 7, column 12`, and owns its text. The line is counted once, by what read the whole text, so reading pays nothing for it. Of bytes the place is a number of them.
- **An entry of a map is told by its key as it is written**, `scores["Bo"].x`, up to 40 characters of it, and by its number in bytes.
  - Refused: `Show` asked of each key, which many a key has not.
- **A type with a rule writes its own `decode`** and fails there.
- **Two fields that a reader could take for each other are an error as the program is compiled**, by what they are called and by what they were, `@Was`, in each format.
- **What is held by many is not written**: `Box` has its value's traits, and no shared pointer has any, as each holder would read back a copy.

## JSON

- **What is ambiguous is an error, as in [Go's second version](https://go.dev/blog/jsonv2-exp)**: two members of one name, half a surrogate and anything after the value are errors. Two members of one name inside a member that no field has are passed with it: to find them is to keep every name.
- **A member that no field has is passed, and `read_strict` makes an error of it**, as serde and Go. Whoever sends it may add to it and break no one.
  - Cost: a misspelled name of an `Option`, or of a field with a default, is told by `read_strict` alone.
- **A variant is `{"Potion": {"heals": 20}}`, and `"Key"` where it has no field**, as in serde and Swift. `@JsonTag(name: "type")` makes it `{"type": "Potion", "heals": 20}`, for what others define. The tag may stand anywhere, so the object is gone through for it first, and none of its fields is kept in a tree.
- **`None` is `null`, and `@JsonOmit` leaves the member out**, as some formats tell the two apart, which the [language server protocol](https://microsoft.github.io/language-server-protocol/specifications/lsp/3.17/specification/) does.
- **`@JsonNames` and `@JsonName` are for JSON alone**: its names are given by others, and those of the other formats are ours. A name is spelled as the program is compiled. A word starts after a `_` and at a capital, and capitals in a row are one, `HTTPServer` as `httpServer`, as in [Heck](https://docs.rs/heck/latest/heck/).
- **A number is written with all its digits**, a `u64` past 2^53 too, and read exactly.
  - Cost: JavaScript rounds it, so an id for a browser is a text.
- **A NaN or an infinity is the error `WriteError.NotFinite`**, as in Go.
- **`Pretty` breaks at each member by two spaces, and a list of numbers alone stays on its line** up to 100 columns.
- **A map is an object where its key is a text, a whole number or a variant with no field**, and any other key is an error as the program is compiled. A `Map` has no order, so for equal bytes of equal values take an `OrderedMap`.
- **`Json` is an enum of what JSON has, with the digits of its numbers kept**, and its members in the order of their names. It is for what has no type of its own, and reading to a struct makes none.
- **`JsonForm` makes the lines of a [log](../std/src/log/AGENTS.md) JSON**, and has no effect, as an effect that a package uses is one that each program which names it has to grant. The fields stand in an object of their own, so none has the name of the time, and of two of one name the inner stands.
- **Held to [JSONTestSuite](https://github.com/nst/JSONTestSuite)**, whose texts are in `json/suite.hype`. Where the suite leaves the answer open or takes two members of one name, our rule stands there.

## Bytes

- **A whole number takes 1 to 9 bytes, with its length in the first**, small ones as themselves, and one with a sign by zigzag. It is as small as LEB128 and was [read up to 1.4 times as fast](../../docs/research/2026-12-26-serialization.md#what-it-costs), as [vu128](https://john-millikin.com/vu128-efficient-variable-length-integers) found too.
- **How a list of structs goes is the caller's to say, `ByRows` or `ByColumns`.** The user's choice. Rows are for short messages and what is read often. Columns are for long lists that are packed after: the same log was no smaller by itself, and 21% smaller by gzip and 16% by zstd.
- **Columns are kept by the format alone**, which has a buffer for each field as it writes and a place in each as it reads. So one body of a type does both, and a type that writes itself goes by columns with its rule held.
  - Cost: a list has the lengths of its columns before it.
- **The outermost list that has structs goes by columns, and those in it by rows**, so a short list has no lengths of its own.
  - Refused: a column for each number at any depth, in the fewest bits, as [bitcode](https://github.com/SoftbearStudios/bitcode), 3 to 11% smaller than rows in the benchmark: several times the code, and its speed is of vector code, which our compiler does not make.
- **A list of bytes or of floats goes by one copy, and one of structs field by field**, some 0.4 µs for a triangle of 12 floats. The bytes are the same either way.
  - Refused: one copy of structs that lie in memory as they are written: it is `unsafe` code, which every program that names the package would have to allow, and it passes over the rule of a type.
- **A type with nothing in it takes one byte**, so a length always costs what it says, and none has more room made for it than there are bytes.
- **Texts are copied out.**
  - Refused: values read in place, as [rkyv](https://rkyv.org), which are 1.4 to 1.6 times as large in the benchmark and are types of their own.
- **`packed` has no head, no name and no check.** Read as another type it gives an error or a wrong value, never worse, and its documentation begins with that.
- **`ReadError` is one pointer**, as [serde_json's](https://github.com/serde-rs/json/blob/master/src/error.rs), since each value comes back beside one: the log was read in half the time so.

## The schema

Its bytes are in the documentation of `saved.hype`, with what may change in a type that still reads an older file.

- **`saved` has the names and kinds of its types before the value, and a field is found by its name**, as in [Avro](https://avro.apache.org/docs/1.12.0/specification/#schema-resolution). So nobody numbers a field.
  - Refused: numbers, as [Protocol Buffers](https://protobuf.dev/programming-guides/proto3/#updating), a second name for each field that must never be used again.
- **What may change is what no value is lost by**, and any other change is `OtherType` with the field and both kinds before a value is read, also where the list is empty. So a type that broke its files says so at the first of them.
- **The rules are the same in both ways**, so an older program reads a newer file. A variant that it does not know is an error where a value is it, as nothing stands for one.
- **A file of today is read as `packed` is**, since its schema is the very bytes of the type's own, which are computed as the program is compiled. For an older one the names are looked up once, ahead, and it is read in 1.4 times the time.
- **What a type is made of is a trait of its own, `Shaped`**, which `saved` asks for beside `Encode` or `Decode`, and any format of the key of a map. So a type that writes itself tells its shape once, for both ways, and one that is only JSON tells none.
  - Cost: `@derive(Shaped)` on each type in a file that `saved` writes.
- **Writing holds a value to the shape of its type** and to the lengths it says, at twice the time of `packed`, and panics where it does otherwise: such a file could never be read.
- **The schema stands in each file or message.** Left out until a program needs it: a hash in its place for many short messages, as Avro has.
- **A type that holds itself is known by `T.id`**, a number that two types share only where they are one, as Rust's [`TypeId`](https://doc.rust-lang.org/std/any/struct.TypeId.html).
- **The format may change, and an old file is then not read**, as [no version promises anything](../../docs/DESIGN.md#packages). `saved/first_version.hype` holds bytes written down, so a change is seen and not made by accident. That a program reads what an earlier form *of its own types* wrote is what the format is for, and stays.

## `.hon`

What it looks like is in [`docs/HON.md`](../../docs/HON.md), whose cases a [package of their own](../../tests/hon/src/cases.hype) goes over. A file of it is a value that the compiler's parser takes.

- **`hon` is written by the rules of the language's own syntax**: a number of JSON with the one exponent it has, `1E+5` as `1e5`, a variant with one field has it without its name, `Potion(20)`, and one with none is its name. It is no program, as a `String` is made by a heap.
- **An `Option` is its value or `None`**, so a field that becomes one breaks no file. No enum of a program has a variant `None`, which is the language's name.
- **A map is a list of its entries, `[(key: "a", value: 1)]`**, as the language has no literal of a map and gives the entries of one so.
- **A variant stands without its enum**, as `Show` writes it.
- **It reads what a person writes**: comments, `0xff`, `1_000`, and a comma at the end.
- **`Pretty` breaks at each field by four spaces**, and a list of numbers alone stays on its line up to 100 columns, as in JSON.
- **A struct's name is written, and what is read must have the name of the type there**, or the one it had by `@Was`. The user's choice. `Sve(level: 7)` is an error that says the name it expected, as is a struct with no name, so there is one way to write it.
- **A field that is not known is an error**, as a person wrote it.
- **It is not `Show`**, which is for people and which a type may write as it likes.

**Left out until a program needs one**: a list written or read as it comes, from a file; a checksum and packing; [CBOR](https://www.rfc-editor.org/rfc/rfc8949) and [MessagePack](https://msgpack.org), each one more `Sink` and `Source`.
