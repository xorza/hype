# `.hon`: a value of Hype in a file

Hype object notation is how people write and read data: the manifests of a package and of a workspace, and what a program keeps in it, as settings and assets. A file holds one value, as it stands
in a program, and nothing that is run or looked up. This is the format, for whoever writes a reader. [`tests/hon/`](../tests/hon) holds readers to it.

```
// What a game kept.
Save(
    level: 7,
    name: "Ann",
    items: [Key, Potion(20), Map(of: "north", folds: 2)],
    place: None,
    colors: [0xff, 0x20],
)
```

## The grammar

```
file    = value
value   = "true" | "false" | "None" | number | text | char | list | fields | named
list    = "[" [ value { "," value } [ "," ] ] "]"
fields  = "(" [ field { "," field } [ "," ] ] ")"
field   = name ":" value
named   = name [ fields | "(" value [ "," ] ")" ]

name    = ( letter | "_" ) { letter | digit | "_" }          and no word of Hype
number  = [ "-" ] ( whole | float ) [ "_" type ] | [ "-" ] "inf" | "NaN"
whole   = digits | "0x" hex-digits | "0o" octal-digits | "0b" binary-digits
float   = digits [ "." digits ] [ "e" [ "-" ] digits ]
text    = '"' { character | escape } '"'
char    = "'" ( character | escape ) "'"
escape  = "\" ( "n" | "r" | "t" | "0" | "\" | '"' | "'" | "$" | "x" hex hex | "u{" hex-digits "}" )
```

- **A file is in UTF-8**, and has no character that nobody sees, in a text and in a comment neither: a control character but a tab and a line end, a byte order mark, and those that turn the text after them around, U+202A to U+202E and U+2066 to U+2069. A text has them as escapes. A line ends with a line feed, before which a carriage return may stand.
- **Space, line ends and comments may stand between any two parts, with two exceptions.** A comma, a colon, and the bracket after a name stand on the line of what they follow, as a line's end ends a value in Hype. Nothing stands between a `-` and its number, or within a number or a name.
- **A comment runs from `//` to the end of its line.** `///` and `//!` are documentation in Hype, and errors here. `////` is a comment.
- **Letters are those of ASCII.**

## The values

- **A struct is its name and its fields**, `Save(level: 7)`, and its brackets stand there with no field too, `Nothing()`. A file says so what it holds, and another type's is an error.
- **A field stands once, in any order.** One that the type does not have is an error. One that is left out takes its default, is `None` where it may be absent, and is an error else.
- **What may be absent is its value or `None`**, `place: None` or `place: Place(x: 1, y: 2)`. There is no `Some(...)`.
- **A variant is its name**, `Key`, with neither its enum's nor the `.` that stands for it in a program. One field stands behind it without a name, `Potion(20)`, and several with theirs, `Map(of: "north", folds: 2)`.
- **Fields with no name before them** are those that the file names itself, as the dependencies of a package, `(json: Path("../json"))`, and `()` is the value of no parts.
- **A map is a list of its entries**, `[(key: "Bo", value: 1_000)]`, and a key stands once.
- **A number is exact.** One that its type does not hold is an error, as is one with a point or an exponent where the type is one of whole numbers. A whole one in base 10 may stand for a float, `x: 1`. A `_` stands between two digits, `1_000`. `007` is an error, as base 8 is `0o7`, and so are `1.`, `.5`, `1E5` and `1e+5`. A float may be `inf`, `-inf` or `NaN`.
- **A number has its type behind it, `8_usize`, where nothing else says the type**, which is an option of a package. Anywhere else that is an error.
- **A text stands on one line.** `\x` has two digits, up to `7f`, and `\u{...}` one to six. `${` is an error, as it would put a name's value there, and is written `\${`. A `$` alone is itself.
- **At most 128 brackets are open at once.** So a reader needs no more stack than it has.

## The cases

A file in [`tests/hon/valid/`](../tests/hon/valid) is a value, which the `.json` beside it says too: a struct as an object, a variant as `"Key"` or `{"Potion": {"heals": 20}}`, a map as an object, and `None` as `null`. One in [`tests/hon/invalid/`](../tests/hon/invalid) is an error, at the line
that its first comment names, behind which the reason stands. A reader is right where it takes the first and refuses the others there. What it says is its own. Which types they are of is seen in the [package that holds `hype.serial` to them](../tests/hon/src/cases.hype). Of a `Package` they are manifests too, which both compilers read.
