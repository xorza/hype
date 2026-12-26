# Base 16, base 64, percent-encoding and UUIDs

Four modules of `std`: `hex`, `base64`, `percent` and `uuid`. The facts are [here](research/2026-12-26-encodings-log-terminal.md).

## Why

The repository writes base 16 in four places, and base 64 and percent-encoding in one each, private to it. A program that shows a hash, reads a token or names a row of a database writes them again.

## What it looks like

```
use std.{base64, hex, percent, uuid}
use std.uuid.Uuid

Out.print("${hex.of(&digest)}  ${path}")                            // nothing is allocated
let token = String.from(heap, base64.of(&bytes, Alphabet.Url))
let bytes = base64.read(heap, token.as_str(), Alphabet.Url)?
let link = String.from(heap, "/find?q=${percent.of(words, Keep.Nothing)}")

let row = Uuid.by_time()                                            // 01a2b15c-da29-75bd-8361-49f9721f8458
let id = Uuid.parse(text)?
```

## The library

```
// hex: small letters written, either read
export fn of(bytes: &[u8]) -> Hex                                   // has `Show`
export fn read(heap: Heap, text: &Str) -> Result[Vec[u8], TextError]
export fn read_into(text: &Str, into: &mut [u8]) -> Result[(), TextError]     // of just that many bytes
// base64
export enum Alphabet { Standard, Url }
export fn of(bytes: &[u8], alphabet: Alphabet) -> Base64            // has `Show`
export fn read(heap: Heap, text: &Str, alphabet: Alphabet) -> Result[Vec[u8], TextError]
// percent
export enum Keep { Nothing, Slashes }
export fn of(text: &Str, keep: Keep) -> Percent                     // has `Show`
export fn read(heap: Heap, text: &Str) -> Result[String, TextError]
/// The byte of the text that cannot stand where it does, or its length where more is missing.
export struct TextError { export at: usize }

// uuid
@derive(Copy, Eq, Hash, Ord)
export struct Uuid { bytes: Array[u8, 16] }                         // `Show`, `Parse`
impl Uuid {
    export fn by_time() -> Uuid uses Clock, Random                  // version 7
    export fn by_chance() -> Uuid uses Random                       // version 4
    export fn from_bytes(bytes: Array[u8, 16]) -> Uuid
    export fn as_bytes(self: &Self) -> &[u8]
}
```

## Decided

- **They are in `std`**, as `hype.tls`, `hype.http`, the compiler and the language server all need one of them. As Go. Refused: a package of its own, which each of those then depends on for a page of code.
- **What is written is a `Show` over the bytes**, `hex.of(&digest)`. It goes into a line, a `String` or a file with one way to write it, and allocates nothing. Refused: a function that gives a `String`, a second way.
- **One value has one text in base 64.** Padding has to be there in `Standard` and may not be in `Url`, as tokens have it; bits under it are 0; a space or a line end is an error. Refused: to read it loosely, by which two texts that differ are [one value](https://eprint.iacr.org/2022/361). Cost: a text broken into lines is joined first.
- **Base 16 is read in either case**, as people paste both. Two texts of one value are then possible, and a program that compares does so by the bytes.
- **`percent.of` leaves letters, digits and `-._~`, and by `Keep.Slashes` the `/` too**, with capitals after the `%`, as [RFC 3986](https://www.rfc-editor.org/rfc/rfc3986#section-2.3). Refused: the eight sets of the URL Standard, one for each place, of which the wrong one is easily picked: what is escaped too much is still read right.
- **A `+` is a `+`.** That it is a space holds in what a form sends alone, which waits for a program.
- **`Uuid.by_time` is the one for the key of a row**, with 12 bits of the time below the millisecond, so those of one thread come in order as far as the clock tells them apart. Nothing is kept between two calls. Refused: a counter, which is state for all of the program. **`by_chance` is for an id that shall not tell when it was made.** Neither is a secret, as the RFC has it: a token is made by `Random.fill`.
- **No name `Uuid.new`**, by which nobody chooses. Versions 1, 3, 5, 6 and 8 are read and shown, as any 16 bytes are, and not made.
- **A UUID is read with its hyphens, in either case, and in no other form.** Refused: braces and `urn:uuid:`, as [Go's package](https://pkg.go.dev/github.com/google/uuid) reads.
- **`hype.tls` keeps its base 64**, translated and held to its source, which reads keys and looks nothing up by them. The documentation of `base64` says that it is not for secrets.
- **Left out until a program needs one**: base 32 and 58, a text written or read as it comes, vector code. 0.8 GB/s and more is no program's slow part here.

## The plan

1. **`hex`**, with the manifest's `hex.hype`, `collections/sha256` and the tests of `hype.http` going by it.
2. **`base64`**, held to the RFC's vectors, each length from 0 to 200 there and back, and each single changed character read as an error or as another value.
3. **`percent`**, with the language server's `uri.hype` going by it, which then writes capitals.
4. **`uuid`**: the RFC's examples, and the bits of both versions under a `Clock` and a `Random` that are set.
