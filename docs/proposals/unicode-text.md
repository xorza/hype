# Unicode's rules for text

`hype.unicode`: where a text may be cut, when two texts are the same, and in which order one is drawn that runs from right to left. Nothing is built yet. It needs no package but `core`. The facts are [here](../research/2026-12-27-time-zones-and-unicode-text.md#unicodes-rules-for-text). [Fonts and text layout](../todo.md) stand on it.

## Why

A `char` is a code point, and people see more in one: `é` may be two and a family of emoji seven. So a field that deletes one `char` leaves half a letter, and an `é` typed on one machine is not found on another. No text can be broken into lines, nor Arabic and Hebrew be drawn, without these rules.

## What it looks like

```
use unicode.bidi.{Bidi, Direction, first_strong}
use unicode.graphemes.graphemes
use unicode.line_breaks.line_breaks
use unicode.normal.nfc
use unicode.words.{is_word, word_parts}

graphemes("e\u{301}🇫🇷").count()                              // 2
let before = graphemes(&text[..cursor]).next_back()         // what the left arrow steps over

for part in word_parts("can't stop") { }                    // "can't", " ", "stop"
let count = word_parts(text).filter(|part| is_word(*part)).count()

for stop in line_breaks("so-called\nend") { }               // at 3; at 10, which is forced; at 13, the end

nfc(heap, "e\u{301}") == nfc(heap, "é")                      // true

mut bidi = Bidi.new(heap)
bidi.read(paragraph, first_strong(paragraph) else Direction.LeftToRight)
bidi.runs(line, &mut runs)                                  // the parts of one line, from the left on
```

## The library

```
// graphemes
export fn graphemes(text: &Str) -> Graphemes               // each a `&Str`, from either end

// words
export fn word_parts(text: &Str) -> WordParts              // all of the text: words, and what stands between
export fn is_word(part: &Str) -> bool                      // whether it has a letter or a digit

// line_breaks
export fn line_breaks(text: &Str) -> LineBreaks            // the last is the end, which is forced; none of an empty text
export struct LineBreak { export at: usize, export is_forced: bool }

// normal
export fn nfc<A: Alloc>(alloc: A, text: &Str) -> String<A>
export fn nfd …   export fn nfkc …   export fn nfkd …
export fn is_nfc(text: &Str) -> bool
export fn nfd_chars(text: &Str) -> NfdChars                // the same with no memory of its own, for a comparison

// bidi
export enum Direction { LeftToRight, RightToLeft }
export fn first_strong(text: &Str) -> Option<Direction>
export fn paragraphs(text: &Str) -> Paragraphs             // as the rules of direction part a text
export fn mirrored(c: char) -> Option<char>                // `(` for `)`
export struct Bidi { … }                                   // keeps its memory for the next paragraph
impl Bidi {
    export fn new(heap: Heap) -> Bidi
    export fn read(self: &mut Self, paragraph: &Str, direction: Direction)
    export fn runs(self: &Self, line: Range<usize>, out: &mut Vec<Run>)     // a `line` that is not in the paragraph is a panic
}
export struct Run { export range: Range<usize>, export direction: Direction }
```

Each module has its iterator with it, and `tables.hype` finds a character in the files of `assets/`, for all of them. `UNICODE_VERSION` is exported as `core`'s is.

## Decided

**Where a text is cut**

- **What is cut is given as parts of the text, each a `&Str`**, as the crate `unicode-segmentation` does, and not as places, as ICU does. Lines are the exception, as a break has a kind, and a line is made of many.
- **There is no type for a cursor.** `graphemes(&text[at..])` goes on from a place and `graphemes(&text[..at]).rev()` goes back, as a cut at a boundary [moves no other](../research/2026-12-27-time-zones-and-unicode-text.md#tried), for words too. Refused: a second set of functions with a place in the whole text, as `GraphemeCursor`. Cost: `at` has to be a
  boundary, which one that came from these functions is.
- **Graphemes are the extended ones alone**, as the standard advises for all general use. Refused: the older ones behind a `bool`, as `unicode-segmentation` has.
- **`word_parts` gives what stands between words too**, as a double click on a space selects it. `is_word` picks the words. Refused: a second function that gives words alone.
- **The rules are the standard's own, with nothing changed for a language.** Another, as looser breaking of lines for Japanese, waits for a program.
- **No dictionary**, as those of ICU4X are megabytes, so a line of Thai, Lao, Khmer or Burmese breaks at spaces alone, and their words, as those of Chinese and most of Japanese, are cut at each grapheme. Cost: a double click there selects one letter, and a line of Thai that is too long breaks between two graphemes, which layout sees to.
  It can be a package of its own later.
- **`std.terminal.cells` stays as it is**, by [its own reason](../../library/std/AGENTS.md): a terminal counts characters.

**When two texts are the same**

- **`==` compares bytes, as ever, and a program that wants more brings both to one form.** Refused: `==` by meaning, as Swift has it, by which a comparison goes through tables and two equal texts have other lengths.
- **A function for each form**, so a program with `nfc` has none of the tables of `nfkc`. Refused: a value that names the form, as Go's `norm.NFC`, by which it has all.
- **The documentation says NFC for what is kept and compared, and warns of NFKC**, which makes `x²` into `x2`.
- **Marks are put in order with no memory**, by going over a row of them once for each class that is in it, 55 at the most. So a text of a million marks takes a time that grows with its length, and `nfd_chars` allocates nothing. Refused: a limit of 30 marks, as the standard's stream-safe form, which changes the text.

**Direction**

- **`Bidi` takes a paragraph first, and then each line of it**, as the standard has it: levels are of the paragraph, and the order is of the line, which is not known before the text is broken. A paragraph is read once however often the window changes its width.
- **The direction of the paragraph is asked for and has no default**, as it is a decision of the program: `first_strong` finds it from the text, and what a text of digits alone has is up to the person's language.
- **A run says its direction and no level**, as that is what a shaper takes, and the runs come in the order they are seen.
- **`Bidi` keeps its lists, and `runs` fills the caller's**, so a frame allocates nothing. Refused: new lists at each call, as `unicode-bidi`. A paragraph with nothing from right to left in it is found in one pass and is one run.

**The package**

- **Graphemes stand here with the rest, and not in `core`**, as Rust and Go have them outside of their libraries. Refused: `text.graphemes()` in `core`, as in Swift, which has no `assets/`, as the compilers hold its text, so some 60 KB of numbers in source would be read for every program. Cost: a program that edits text names a package, and who does not know of it cuts by `chars`.
- **Functions, and no methods of a `Str`**, as [no package but `core` adds one](../DESIGN.md) to a built-in type.
- **A table for each module**, in two steps, 12 to 21 KB, so a program pays for what it calls. Refused: one for all, 34 KB in place of 65 where all are used, which a program that counts graphemes would have whole.
- **They lie as bytes in `library/unicode/assets/`, by [`embed_bytes`](embed.md)**, written by `library/scripts/unicode.py` with those of `core` and `std`, so all are of one version, to which a test holds them. So the package comes after embedded files. Refused: numbers in Hype source, as `core` has its own, some 330 KB for the four that cut a text and
  tell its direction, which is parsed in each build of each program that names the package. Cost: a changed table is not read in a diff, which the standard's cases are for.
- **Each iterator goes forward and back in a time that grows with the text**, also over a million flags, where a search back from each for the first of its row would not. So what one has counted stays in it.
- **It is written from the standard's rules and held to all of the standard's cases.** Refused: a translation of a crate, as the cases say more than a source to compare with.

**Left out until a program needs one**: sentences; the order in which a country sorts names, whose table is larger than all of these together; scripts, which come with [fonts](../todo.md), and into this package; hyphens that a dictionary knows.

## The plan

1. **Graphemes and words**, with the script, the package, its place in `workspace.hon` and its line in `library/AGENTS.md`. Tests: each rule by one text of its own, both ways, and a million flags, marks and joiners. A test by chance holds that no cut at a boundary moves another.
2. **The forms.** Tests: the 20,171 lines of the standard's file by a script; Hangul, which is computed; what is composed twice; a million marks in the worst order.
3. **Lines.** Tests: each rule; the end of an empty text; `\r\n`; a number with signs; a break that would part a grapheme, as a space and a mark over it may, which layout passes over.
4. **Direction.** Tests: levels 125 deep and one more; brackets; a line that ends in spaces; digits in Arabic; a paragraph read after a longer one, which leaves nothing behind.
5. **`library/unicode/tests/cases.py`, a line of the job `library` of CI, fetches the standard's files and compares every case**, by the [rule](../../library/AGENTS.md#its-tests-and-scripts) for what is not kept here, 21 MB. It runs from batch 1 on, with what there is.
6. **Benches** of each over English, Arabic, Hindi, Chinese and emoji, beside the crates that Rust programs take.
7. **The rules go to `library/unicode/AGENTS.md`**, and this file is deleted.
