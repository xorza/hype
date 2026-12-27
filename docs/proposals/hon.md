# `.hon`: one format for data

Data that people write and read has one format, a value as it stands in Hype: the manifests, `package.hon` and `workspace.hon`, and the settings, assets and dumps that `hype.serial` writes. A `.hype` file is code and nothing else. That a file is one value, and its ending, are the user's choice. Nothing is built yet. It comes after the
[brackets](brackets-and-effects.md), as the grammars of both change, and before the first release.

```
// package.hon
Package(
    name: "mona.game",
    version: "0.3.0",
    has_unsafe: true,
    macos: 26,
    allow_unsafe: ["hype.std"],
    allow_effects: (Net: ["mona.http"]),
    options: (audio: false, tracks_max: 8_usize),
    dependencies: (
        std: Path("../std"),
        json: Git(url: "https://example.org/mona/json", name: "mona.json", at: Tag("v1.4.0"), hash: "h2:..."),
        args: Workspace,
    ),
    set_options: (json: (comments: true)),
)
```

## Why

- **There are two formats that look alike.** A manifest is lines of `key = value`. What `hype.serial` calls the syntax of Hype is one value, with commas and a `:`. Neither reads the other's file.
- **The manifest's is nowhere stated.** `DESIGN.md` says "each value a Hype literal". What that takes in is what the compiler happens to do: it leaves the escapes of a text unread, so a folder `"..\u{2f}std"` is looked for by those letters.
- **`.hype` names code and data.** An editor, a search and a person cannot tell which a file is.
- **A manifest can say what makes no sense**: a dependency with a `tag` and a `commit`, a pin that sets options. Each has an error of its own.

## The format

A file holds one value, in UTF-8, with the rules of a source file for characters that nobody sees, for comments and for line ends.

```
value   = "true" | "false" | "None" | number | text | char | list | fields | named
number  = [ "-" ] literal [ "_" type ] | [ "-" ] "inf" | "NaN"      a literal of Hype: 0xff, 1_000, 2.5e3
text    = a text of Hype on one line, its escapes among it, with no ${ }
char    = a character of Hype: 'a', '\n'
list    = "[" [ value { "," value } [ "," ] ] "]"
fields  = "(" [ field { "," field } [ "," ] ] ")"
field   = name ":" value
named   = name [ fields | "(" value ")" ]                            Save(level: 7), Key, Potion(20)
name    = a name of Hype, and no word of the language
```

- **Each file is an expression that Hype's own parser takes**, so an editor, `hype fmt` and a reader of the language need learn nothing. It is less than Hype: no operator, no call, no name that is declared elsewhere and no `${ }`. So nothing in a file is run or looked up. Refused: a manifest that is a program, as Swift's `Package.swift` and Zig's `build.zig`, by which
  to look at a package is to run its code, and `hype add` cannot change what was computed; TOML and JSON, a second syntax, and JSON has no comment; [RON](https://github.com/ron-rs/ron/blob/master/docs/grammar.md), the same idea with Rust's syntax and with extensions that a file turns on.
- **One value is a file, with the name of its type**, `Package(...)`, as `hype.serial` has it. So a file says what it is, and one in the wrong place is an error that names both. Refused: lines of `name = value`, shorter by a step to the right and the commas, and a second format; no name, as in Zig's ZON.
- **What may be absent is its value or `None`**, `macos: 26`, and never `Some(26)`. So a field that becomes an `Option` breaks no file. Refused: `Some(26)` as `hype.serial` has it now, the same as in a program and longer in each file. An `Option` of an `Option` is an error as the program is compiled already. Cost: this one value is written another way than in code.
- **A variant stands without its enum, always**: `Potion(20)`. `Item.Potion(20)`, which `hype.serial` reads now too, is an error, as a second spelling.
- **A number has a type after it only where nothing else says the type**, which is an option of a package, and is an error anywhere else.
- **A field written twice, and one that the type does not have, are errors.** One left out takes its default.
- **Values nest 128 deep at most**, as `hype.serial` has it.
- **The ending is `.hon`**, Hype object notation, for whatever is in the format. Zig parts [`.zig` and `.zon`](https://ziglang.org/documentation/0.17.1/#import) so. Refused: `.hype` for both.
- **The specification is `docs/HON.md`**, the grammar above with an example of each rule, as others may write a reader. Cases in `tests/hon/`, each a file with the value or the error that is expected, are what the compiler, the bootstrap and `hype.serial` are all held to.

## The manifests

- **What a manifest holds is a struct of Hype, `Package` and `Workspace`, and what it depends on an enum**, with a doc comment and the default at each field. The compiler reads a file by going over the fields of the struct, so the two cannot differ, and the editor shows and completes them from there. It goes by the syntax tree and not by `hype.serial`, which stops at the first error,
  where a manifest is told of all at once. The bootstrap has its own, held by the same cases.

```
enum Source {
    /// A folder, from that of the file.
    Path(folder: String),
    Git(url: String, name: String, at: At, folder: String = "", hash: String),
    /// What the workspace says of this name.
    Workspace,
}

enum At { Tag(version: String), Commit(id: String) }
```

- **`dependencies`, `pins`, `options` and `allow_effects` stay fields whose names the file chooses**, `(std: Path("../std"))`. Refused: a list, `[(name: "std", from: ...)]`, as a map of `hype.serial` is one, longer for what is always a name.
- **A tag or a commit is one field, `at`**, so an entry cannot have both or neither.
- **The options that a build gives to others stand in a field of their own, `set_options`**, and not in the entry, `(path: "../json", options: (comments: true))`. A pin that sets some cannot be written any more, and `Path` has one field and so no label. Refused: options in the entry, by which every entry has a label for the sake of a few.
- **A workspace gives each member a name, and the others take it by that name**, as they do what stands in `dependencies`, which is left to what comes from elsewhere. It is the user's choice. A member still writes `std: Workspace`, and a name in both lists is an error, as is a folder that is named twice, in one list or in both. Of
  the 46 members here 25 stand in both lists today, with one folder. The name is a label, as a dependency's is, and nothing of the package's own. A package fetched from a repository reaches its neighbours by these names too, and `set_options` takes a name of either list. Refused: the last part of the package's name as the label, by which to find `std` the
  manifest of each member is read, in a fetched repository too, and two members may share one; `members` as a list, with each folder written again. Cost: a member that nobody takes has a name as well, and 9 of ours have a folder that is called as another's, `library/http/tests/connect/server` and two more, and are named by more of their path.

```
// workspace.hon
Workspace(
    members: (
        std: "library/std",
        http: "library/http",
        http_client: "library/http/tests/connect/client",
    ),
    allow_unsafe: ["hype.std"],
    dependencies: (
        json: Git(url: "https://example.org/mona/json", name: "mona.json", at: Tag("v1.4.0"), hash: "h2:..."),
    ),
)
```

- **`unsafe` is called `has_unsafe`**, as no field of a struct has the name of a word of the language. The other names stay.
- **Other proposals add fields to these structs, and no syntax**: `files`, a list of `File(...)`, of [files by address](package-files.md).
- **`package.hype` and `workspace.hype` are no files of the language any more.** While one is there and no `.hon`, the error says what it is called now. Nothing converts a file, as there has been no release.
- **The hash of a repository covers its `.hon` files too**, in the new form `h2:` that [embedded files](embed.md) ask for as well. Whichever is built first brings the name, and the other adds what it covers: both come before the first release.
- **`hype fmt` lays out the two manifests as it does code, but for the outermost value, which has a line for each field**, however short. It leaves any other `.hon` file alone, as a program writes those in a layout of its choice.
- **The module `options` of a package is still its manifest**: a name of it leads to `package.hon`.

## The plan

1. **The format**: `docs/HON.md`, `tests/hon/`, and `hype.serial` held to them: `None` or the value, no enum before a variant, a suffix refused, and `text` is called `hon`.
2. **The compiler and the bootstrap read `package.hon` and `workspace.hon`**, by the structs above, with escapes read, and `hype add` and `hype update` write them. A workspace names its members. Every manifest of the repository, and those inside the tests, are rewritten in the same batch, by a script, as no compiler reads both. Tests: each error a manifest had, each field left out, a file of each old name, an entry added to an empty and to a full file with its comments kept, a member taken by its name here and in a fetched repository, and a name and a folder that two entries have.
3. **The hash, `hype fmt`, the grammars of `editors/` and the language server**: a grammar for `.hon`, completion of fields and variants, and a jump from `options.audio`.
4. **`DESIGN.md` has the rules**, its examples and those of each `AGENTS.md` are rewritten, and this file is deleted.
