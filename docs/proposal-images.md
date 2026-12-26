# PNG and JPEG

`hype.image`, which reads and writes PNG and JPEG by [`hype.deflate`](../library/deflate/AGENTS.md), which is there. The facts are [here](research/2026-12-26-args-math-images-desktop.md).

## Why

A texture comes as a PNG or a JPEG, and a program has neither. `hype.http` [leaves gzip out](../library/http/AGENTS.md) until there is something to unpack it by. `tests/gpu` and `tests/window` hold a picture to numbers and cannot save one
to be looked at.

## What it looks like

```
use deflate.format.Effort
use image.{jpeg, png}

let picture = png.read(heap, bytes, &ReadLimits())?          // as the file has it: gray or color, 8 bits or 16
let texture = picture.into_rgba8()                           // four bytes a pixel, for a GPU
file.write(png.write(heap, &texture, Effort.Default).as_slice())?
```

## The libraries

```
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

- **How fast PNG is read**, beside libpng. [Unpacking](research/2026-12-26-args-math-images-desktop.md#unpacking-measured) goes at three quarters of zlib-ng's speed, and what a row's filter takes is not known.

## The plan

3. **PNG read**, held to [PngSuite](http://www.schaik.com/pngsuite/), which is kept in the repository, and to what Python makes of its numbers.
4. **PNG written**, and `tests/window` and `tests/gpu` save the picture of a case that fails.
5. **JPEG read**, baseline and then progressive, to the bit of `djpeg`.
6. **JPEG written**, read back by `djpeg`.
7. **`hype.http` asks for gzip and unpacks it**, by its own option, as `content-length` is then another. `tests/http` has a server that packs.

The compiler keeps [its own CRC-32](../compiler/hype/link/src/elf/crc32.hype): it depends on no package but `std`.
