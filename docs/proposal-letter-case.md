# Upper and lower case

By the tables of Unicode, 3.3 KB in a program that asks for them. Facts are
[here](research/2026-12-24-c-musl-paths-case-bench.md#upper-and-lower-case).

## Decided

- **`text.to_upper(heap)` and `text.to_lower(heap)` give a `String` by the whole rules**: `ß` is `SS`, and a sigma that ends a word is `ς`.
- **`a.eq_ignoring_case(b)` compares two texts and takes no heap.**
- **`c.to_upper()` and `c.to_lower()` of a `char` give an iterator of characters**, as Rust's, since one may become three. Cost: a text put together
  from them has the wrong sigma at the end of a word, which the documentation of both says.
- **No rule of a language**: Turkish, Azeri and Lithuanian have other pairs, and `to_upper` is not told which it is. Refused: the system's language,
  by which one program gives two results.

## Mine, to be refused

- **`eq_ignoring_case` compares by Unicode's whole folding**, so `ß` is `SS`, as `to_upper` has it, and what is equal stays so in a later version.
  Refused: Go's simple one, by which a text differs from its own upper case. It does not see that `é` in one character and in two are the same, which
  takes other tables.
- **`char` and `Str` have `to_ascii_upper`, `to_ascii_lower` and `eq_ignoring_ascii_case` for formats**, as the names of HTTP's headers. None of them
  is there today.
- **The tables are runs of one distance, with a list of those that become several**, written by a script from Unicode's files as the
  [widths](../compiler/rust/crates/source/src/width/table.py) are, of the same version, which `core` states as `UNICODE_VERSION`.
- **They stand in `core`**, and the search is by halves with a way past it for ASCII.

One batch. Every character is held to Unicode's files, and a text to its upper case's lower.
