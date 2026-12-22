# Text and numbers

What the library needs before Hype's lexer and parser are written in Hype: taking a text apart, searching it,
and reading numbers. A map and sorting wait
for their first user. The facts and sources are in [`research/`](research/2026-12-22-tests-and-text.md).

```
let line = text.trim()
let (before, after) = line.split_once('=') else { return Err(ConfigError.NoValue) }
let port = u16.parse(after.trim())?
for word in line.split_whitespace() { ... }
let end = line.find('(') else line.len()
let name = &line[0..end]
```

## Decisions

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

## Changed

- **`split_once` gives `(before: &Str, after: &Str)`**: the language has no tuple without names.
- **`&mut text[a..b]` of a `&mut Str` is taken**: nothing writes through a `&mut Str`, so it needs no rule.

## Decided on the way

- **`Pattern` has one function, which says what is looked for**, a character or a text, and one search reads
  both. A trait's result depends on `self` alone, so it cannot write a character's bytes to a buffer it is
  handed and give them back.
- **`Option` has `Show`**, by the derived form: `library/AGENTS.md`.
- **`is_ascii_whitespace` leaves out U+000B**, as [WHATWG](https://infra.spec.whatwg.org/#ascii-whitespace) and
  Rust do.
