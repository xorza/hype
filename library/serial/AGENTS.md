# `hype.serial`

Values to text and bytes, and back. The language server goes by its JSON, so the bootstrap builds it and it uses only what the bootstrap knows.

`Encode` and `Decode` are derived, and alone see a program's types. They speak to a `Sink` and from a `Source`, of which each format has one:
`json/json_sink.hype` and `json/json_source.hype`. `page.hype` is how a text is laid out, for every format that people read, and `name.hype` what a
field is called in each. The formats still to come are in [the proposal](../../docs/proposal-serial.md).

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
- **`JsonForm` makes the lines of a [log](../AGENTS.md#the-log) JSON**, and has no effect, as an effect that a package uses is one that each program which names it has to grant. Refused: a `Log` of
  its own here, by which reading a file of settings would take a grant of `Out`. The fields stand in an object of their own, so none has the name of the time, and of two of one name the inner stands.
- **Held to [JSONTestSuite](https://github.com/nst/JSONTestSuite)**, whose texts are in `json/suite.hype`. Where the suite leaves the answer open or takes two members of one name, our rule stands there.
