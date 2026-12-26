# Deflate, PNG and JPEG

Two packages: `hype.deflate`, which packs and unpacks bytes, and `hype.image`, which reads and writes PNG and JPEG by it. The facts are [here](research/2026-12-26-args-math-images-desktop.md).

## Why

A texture comes as a PNG or a JPEG, and a program has neither. `hype.http` [leaves gzip out](../library/http/AGENTS.md) until there is something to unpack it by. `tests/gpu` and `tests/window` hold a picture to numbers and cannot save one
to be looked at.

## What it looks like

```
use deflate
use image.{jpeg, png}

let picture = png.read(heap, bytes, &ReadLimits())?          // as the file has it: gray or color, 8 bits or 16
let texture = picture.into_rgba8()                           // four bytes a pixel, for a GPU
file.write(png.write(heap, &texture, Effort.Default).as_slice())?

let page = deflate.unpack(heap, Format.Gzip, body, bytes_max: 10_000_000)?
```

## The libraries

```
// hype.deflate
export enum Format { Raw, Zlib, Gzip }
export enum Effort { Fast, Default, Best }
export fn unpack(heap: Heap, format: Format, bytes: &[u8], bytes_max: usize) -> Result[Vec[u8], UnpackError]
export fn pack(heap: Heap, format: Format, bytes: &[u8], effort: Effort) -> Vec[u8]

/// Unpacks what comes piece by piece, and keeps the last 32 KiB of it.
export struct Unpacker { ... }
impl Unpacker {
    export fn new(heap: Heap, format: Format) -> Unpacker
    /// What the next of `input` gives, and how many of its bytes that took.
    export fn step(self: &mut Self, input: &[u8]) -> Result[Step, UnpackError]
}
export struct Step { export read: usize, export bytes: &[u8], export is_done: bool }
export enum UnpackError { Malformed(at: u64), WrongChecksum, CutShort, TooLarge }
export struct Crc32 { ... }          // new, add, get; Adler32 alike

// hype.image
export struct Image { export width: u32, export height: u32, export channels: Channels, export samples: Samples, export color: Color }
export enum Channels { Gray, GrayAlpha, Rgb, Rgba }
/// Row by row from the top, with nothing between the rows.
export enum Samples { Bits8(Vec[u8]), Bits16(Vec[u16]) }
/// What the numbers mean, as the file says it. Nothing is converted by it.
export enum Color { Srgb, Coded(Cicp), Profile(Vec[u8]), Gamma(f64), Unsaid }
export struct ReadLimits { export pixels_max: u64 = 268_435_456 }
export enum ImageError { NotThisFormat, Malformed(at: usize), CutShort, TooLarge, Unsupported(Unsupported) }
// png.read, png.write, jpeg.read alike, and jpeg.write(heap, &image, quality: u8)
```

## Decided

### Deflate

- **Written from the RFCs and in safe code**, as [`hype.http`](../library/http/README.md) is. What is taken from others is how, with the source named: tables that give two symbols at once, 64 bits read at a time, whole words copied. Refused: a translation of zlib, whose speed is of
  another time; `unsafe` for the inner loop, before a measurement asks for it, as [fdeflate](https://github.com/image-rs/fdeflate) has none and says it keeps up with zlib-ng.
- **One loop, that stops and goes on.** It writes into a buffer whose last 32 KiB are the history, as fdeflate's. `unpack` gives it the whole result to write to, and `Unpacker` a buffer that slides. Refused: a second for whole buffers, as libdeflate is, for a gain nobody measured here.
- **`unpack` takes the most it may give**, with no default: 1 KiB can unpack to 1 MiB. `Unpacker` has no bound, as its caller sees each piece.
- **Every checksum is checked.** `Crc32` goes by `mul_carryless` and `Adler32` by `Simd`, so it costs little.
- **Three efforts and no number.** One search with three depths: the first match, a look at the next byte too, and long chains. Refused: zlib's nine, of which people use three; libdeflate's search for the least size, until a program needs it.
- **Several members of a gzip file are one text**, as RFC 1952 has it.
- **Packing piece by piece waits** for a server that packs what it sends.

### Images

- **One package for both formats**, as they give one type. A format is a module, and a program that calls one has no code of the other.
- **`read` gives what the file holds, and `into_rgba8` what a GPU takes.** Refused: always four bytes, as [stb_image](https://github.com/nothings/stb/blob/master/stb_image.h) is mostly used, by which 16 bits are lost without a word.
- **The picture is upright**: where Exif says that it was turned, `read` turns it, as [browsers do](https://www.w3.org/TR/css-images-3/#the-image-orientation). Refused: a field that says it, which who does not know of it shows a photo on its side by.
- **Colors are told and not converted.** A conversion waits for a program that shows more than sRGB.
- **A file that is broken or cut short is an error, and no part of a picture.** What PNG calls ancillary is passed over where it is wrong, as its third edition asks. Refused: what is there and gray for the rest, as browsers show, which is right where a person waits.
- **`ReadLimits` is checked against the size in the header, before anything is allocated.**
- **PNG**: every kind, the interlaced too. An animation gives its still picture, until a program needs the rest.
- **JPEG**: baseline and progressive, of 8 bits, gray and color. CMYK, 12 bits, arithmetic coding and the lossless kind are `Unsupported`.
- **A JPEG's pixels are those of libjpeg-turbo with its defaults, to the bit**, though no standard asks it. Those are integers, so it can be had, and each test is an equality where it would else be a tolerance. Refused: another rounding, as
  `zune-jpeg` has, which nothing could be held to. Cost: some speedups are not ours to take.
- **A PNG is written by the filter that gives each row the least sum**, and by one filter for `Fast`. **A JPEG is written as baseline, with half the colors each way below a quality of 90**, and the tables made for the picture.

## What is not known

- **How fast it is.** Nothing here was tried. The first batch measures against zlib, libdeflate and zlib-rs, and the third against libpng. Checked sums and bounds are what may cost: less than zlib's speed stops the plan, for a look at what the compiler makes of the loop.

## The plan

1. **Unpacking**, with the checksums, `Unpacker` and the measurement. Held to Python's `zlib` over texts, noise, runs and each kind of block, whole and cut at every byte. By `@cases`, broken bytes give an error and never a panic.
2. **Packing**, read back by Python's `zlib` too, with sizes held to zlib's levels 1, 6 and 9 within a bound the test states.
3. **PNG read**, held to [PngSuite](http://www.schaik.com/pngsuite/), which is kept in the repository, and to what Python makes of its numbers.
4. **PNG written**, and `tests/window` and `tests/gpu` save the picture of a case that fails.
5. **JPEG read**, baseline and then progressive, to the bit of `djpeg`.
6. **JPEG written**, read back by `djpeg`.
7. **`hype.http` asks for gzip and unpacks it**, by its own option, as `content-length` is then another. `tests/http` has a server that packs.

The compiler keeps [its own CRC-32](../compiler/hype/link/src/elf/crc32.hype): it depends on no package but `std`.
