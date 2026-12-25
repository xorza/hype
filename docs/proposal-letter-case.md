# Upper and lower case

By the tables of Unicode: by estimate 2.5 KB in a program that calls `to_upper`, 4 KB in one that calls `to_lower`, `eq_ignoring_case` or `fold_case`,
and 7 KB for all of them. Facts are [here](research/2026-12-24-c-musl-paths-case-bench.md#upper-and-lower-case).

## Decided

- **`text.to_upper(heap)` and `text.to_lower(heap)` give a `String` by the whole rules**: `ß` is `SS`, and a sigma that ends a word is `ς`.
- **`a.eq_ignoring_case(b)` compares two texts and takes no heap.**
- **`text.fold_case(heap)` gives the text by which `eq_ignoring_case` compares**, for the key of a `Map`, and not to be shown. As Python's
  [`casefold`](https://docs.python.org/3/library/stdtypes.html#str.casefold). Refused: the comparison alone, as Go has it, by which people take
  `to_lower`, and `straße` and `STRASSE` are two keys. Cost: one more name.
- **`c.to_upper()` and `c.to_lower()` of a `char` give an iterator of characters**, as Rust's, since one may become three. Cost: a text put together
  from them has the wrong sigma at the end of a word, which the documentation of both says.
- **No rule of a language**: Turkish, Azeri and Lithuanian have other pairs, and `to_upper` is not told which it is. Refused: the system's language,
  by which one program gives two results.

## Mine, to be refused

- **`eq_ignoring_case` compares by Unicode's whole folding**, so `ß` is `SS`, as `to_upper` has it. What is equal stays so in a later version: Unicode
  [promises it](https://www.unicode.org/policies/stability_policy.html) of text in its form NFKC, and no character's folding has changed since 5.1.
  Refused: Go's simple one, by which 104 characters differ from their own upper case, where here `ı` alone does; comparing the lower cases, by which
  `ß` is not `SS`. It does not see that `é` in one character and in two are the same, which takes other tables.
- **A sigma ends a word by the [standard's](https://www.unicode.org/versions/latest/core-spec/chapter-3/) rule**: a cased letter before it, none after
  it, and what is `Case_Ignorable` between passed over, a character that is both among them. So `Σ` alone is `σ`.
- **`char` and `Str` have `to_ascii_upper`, `to_ascii_lower` and `eq_ignoring_ascii_case` for formats**, as the names of HTTP's headers. A `char`'s
  give a `char`, and a `Str`'s take a heap and give a `String`. None of them is there today, and they take the place of what is written by hand in
  `portable_name`, `completion`, `symbol_table`, `framing` and `windows_command`, where a text is at hand.
- **No case for titles**, which 58 characters have apart from their upper case, until a program asks. `c.to_upper()` of a first letter is wrong for
  those.
- **The tables are runs of one distance, with a list of those that become several**, written from Unicode's files by the script of the
  [widths](../compiler/rust/crates/source/src/width/table.py) and from the same folder, so the two are never of different versions. `core` states it
  as `UNICODE_VERSION`, a text, `"18.0.0"`, and the list of white space names that version too. The folding has no table of its own but 5 runs: it is
  the lower case of the upper case for every other character, as in
  [Rust](https://github.com/rust-lang/rust/blob/master/library/core/src/unicode/unicode_data.rs). Two more tables say beside which characters a sigma
  ends a word.
- **They stand in `core`**, and the search is by halves with a way past it for ASCII, as methods of `char` and `Str` that ask the system for nothing.
  A program that calls none of them has none of the tables.

One batch. The script writes a sum of what each of the three gives for all 1,112,064 characters, worked out from Unicode's files and not from the
tables, and a `test` of `core` computes the same. Two texts are equal by `eq_ignoring_case` where their `fold_case` is one. By another, each character
equals its upper and its lower case by `eq_ignoring_case`, but `ı`, whose upper case is `I`. The sigma, `ß`, `İ` and `ŉ` are a case of `tests/run/`.
`library/AGENTS.md` no longer says that upper and lower case wait for a user. The first build is measured: the size of a program that calls none of
it, and what reading the tables adds to a check of one line.
