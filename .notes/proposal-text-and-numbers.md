# Text and numbers

What the library needs before Hype's lexer and parser are written in Hype: taking a text apart, searching it,
and reading numbers. It follows [`hype test`](proposal-hype-test.md), which tests it. A map and sorting wait
for their first user. The facts and sources are in [`research/`](research/2026-12-22-tests-and-text.md).

```
let line = text.trim()
let (key, value) = line.split_once('=') else { return Err(ConfigError.NoValue) }
let port = u16.parse(value.trim())?
for word in line.split_whitespace() { ... }
let end = line.find('(') else line.len()
let name = &line[0..end]
```

## Decisions

### Text

- **`&text[a..b]` is a part of a text, by bytes, as a slice's.** A place inside a character is a panic, so a
  `Str` is UTF-8 always, as in Rust. It is the language's, as a slice of a slice is. Refused: a method, a
  second spelling; a position of its own type, as Swift's, where the lexer keeps numbers. There is no `&mut`
  one, through which bytes that are no text could be written.
- **A search takes a character or a text, by one trait of the library's, `Pattern`.** A condition has a name
  of its own, `find_where(|c| c.is_ascii_digit())`. Refused: a closure under the same name, which the compiler
  does not take where a trait is asked for; a text alone, where a `char` is made one first.
- **A place found is an `Option[usize]`**, never -1.
- **A text is split into parts of itself, lazily, with no memory**: `split`, `split_once`, `split_whitespace`,
  `lines`. A `""` split by `,` is one empty part, as everywhere: there is one part more than there are commas.
- **To split by an empty text is a panic**, as Zig has it. Refused: the characters, as Go; those and an empty
  text at each end, as Rust; `chars()` gives them. An empty text is found at the start, and every text starts
  with it.
- **A line ends at `\n` or `\r\n`, and a line end at the end of the text opens no line.**
- **White space is Unicode's, 25 characters, for `trim` and for `split_whitespace`**, as in Rust and Go.
  `trim_ascii` stands beside it, for formats that name their white space, source code among them. Cost: two,
  and who reads a format has to choose. The 25 are written out in the code: a script for a list this short is
  more than the list.
- **The search for a text is Two-Way**, linear for any text and with no memory. Refused: comparing at each
  place, simple, and quadratic for a text someone chose to be.
- **`char` is asked by methods, for ASCII at first**: `is_ascii_digit`, `is_ascii_letter`, and `digit(base)`,
  which gives the digit's value. A name says `ascii` where Unicode has a wider answer. That one takes
  Unicode's tables, which wait for a user, as upper and lower case do. `is_whitespace` alone is Unicode's, as
  `trim` is.
- **A slice gets `get`, `starts_with` and `ends_with`**: a lexer looks at bytes, and past the end is an
  answer.

### Numbers

- **`i32.parse(text)` is of a trait, `Parse`, which the language gives every number type**, as it gives them
  `Add`. A type of a program implements it too, with an `Error` of its own. Refused: a function with no trait,
  which generic code cannot call; library functions that give an `i64`, where each caller narrows it.
- **An error is a `ParseError`: `Empty`, `NotANumber` with the place of the first wrong byte, or
  `OutOfRange`.** Refused: too large and too small apart, as Rust: the text starts with `-` or not.
- **The whole text is the number: a sign, `+` too, then digits.** No white space and no `_`, so what is read
  is what was meant. An unsigned type takes no `-`.
- **`parse_digits(text, base)` reads a `u64` in a base from 2 to 36, with no sign**; `T.checked_from` makes it
  any other type. Refused: `parse` with a base, which means nothing for a float.
- **A float is read as the nearest there is, of two as near the even one, by whole numbers of any size**, as
  it is written: every float the library prints reads back as itself. Refused: Eisel and Lemire's way, faster,
  for ten kilobytes of tables in each program that reads one, and the slow way still beside it.
- **A float's text is what the language writes and what `Show` does**: digits on both sides of a point, an
  exponent, `inf` and `NaN`. `5` is one too. Refused: `5.` and `.5`, which no literal is. One past the largest
  is `OutOfRange`, as a literal is; one nearer to zero than the smallest is zero.

## Plan

Each batch ends green, its lines of `DESIGN.md` and of `library/AGENTS.md` with it.

- [ ] **1. `&text[a..b]`**: the check, a panic of its own, "not at a character's edge", in the interpreter and
  both backends, and at compile time. Tests: `tests/run/` with each place in characters of one to four bytes,
  `0..0` and the end; a panic case for a start inside a character, for an end inside one, and past the end;
  `tests/check/` for `&mut`.
- [ ] **2. Characters and slices**: `chars`, which goes from both ends, the `char` methods, and the slices'
  three.
- [ ] **3. Searching**: `Pattern`, `find`, `rfind`, `find_where`, `contains`, `starts_with`, `ends_with`,
  `strip_prefix`, `strip_suffix`. Tests: Two-Way against comparing at each place, for every text and every
  pattern of two letters up to a length, which reaches each of its cases.
- [ ] **4. Splitting and trimming.** Tests: each of the 25 and the characters beside them, a `\r` alone, a
  text that is all white space.
- [ ] **5. `Parse` for integers**, given by the language, and `parse_digits`. Tests: both ends of `i8`, `u8`,
  `i64`, `u64`, `u7` and `i1`, each and one past it; every error, with its place. `DESIGN.md`'s examples call
  `parse_int` today.
- [ ] **6. `Parse` for floats.** `Big` takes its size as a parameter, as reading needs a larger one than
  writing. Tests: the halfway cases, the smallest and the largest, more digits than decide, and a sweep of bit
  patterns written and read back, which holds the writing to its promise too.

Done when the library has what [`hype_syntax`](../crates/hype_syntax) asks of Rust's text.

## Risks

- **Every width gets `parse` from the compiler, whose range check the library cannot write for a type
  parameter.** The library reads the digits and the sign, and the compiler's body narrows them.
- **Unicode's white space has changed before.** The table names its version, as the one of widths does.
- **More digits than decide a float need a bound**: past 768, one more digit that is not zero says all the
  rest do.
