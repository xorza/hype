# A command line, vectors, images, and what a window lacks

2026-12-26. For [`hype.linear`](../../library/linear/AGENTS.md), [`hype.args`](../../library/args/AGENTS.md) [`hype.window`](../../library/window/AGENTS.md)
and the proposal on [images](../proposal-images.md).

## What reflection reads today

Tried with the compiler of `589c45b3`, by programs of a page each.

- **A trait's default parses a command line into a struct**, with flags, optional, repeated and required values, an enum's names and a fallback kept in a marker, and nothing
  added to the language. An enum of commands works where each variant holds one such struct.
- **A field of another name than a field's or a variant's is an error**, so one struct cannot hold the slots of all the variants of an enum.
- **A `&Str` cannot be a value that is read**: "what a result holds of a type parameter comes from the values given of that type alone". A `String` can.
- `f.has` and `f.attr` read markers. A doc comment and a field's default are not seen.

## What a matrix costs

A high-end laptop processor with x86-64 Linux, by `hype bench`, each ±6 to 25%.

| | |
|---|---|
| 4×4 by 4×4 of `f32`, plain fields | 16 to 19 ns |
| the same, plain fields put into `Simd` for the product | 30 to 33 ns |
| the same, an array of 16 loaded by columns | 25 to 27 ns |
| the same, columns held as `Simd[f32, 4]` | 5.4 to 5.9 ns |
| the same with `mul_add` | 4.9 ns |
| 1,000 plain `Vec4` by a plain matrix | 3.1 µs |
| 1,000 plain `Vec4` by a matrix held as `Simd` | 1.8 µs |
| 1,000 plain `Vec3` by a matrix held as `Simd`, with `mul_add` | 1.2 µs |
| 1,000 `Simd[f32, 4]` by a matrix held as `Simd` | 1.4 to 1.5 µs |

So a matrix is worth holding as `Simd`, and a vector is not.

## Command lines

- [clig.dev](https://clig.dev/): help by `-h` and `--help` whatever else is given; errors to the standard error; a guess at what was meant, but never run; options in any order, before and after
  a command; no abbreviations of commands; no secret in an option.
- [clap](https://docs.rs/clap/latest/clap/_derive/) takes a doc comment for the help and the field's type for how often an option may stand. [Its FAQ](https://docs.rs/clap/latest/clap/_faq/)
  advises the derive over the builder and says of the whole that "learning everything can seem overwhelming".
- [Swift's ArgumentParser](https://github.com/apple/swift-argument-parser) takes the help as an argument, `help:`, and the default from the property itself.

## Linear algebra

- [glam](https://github.com/bitshifter/glam-rs/blob/main/ARCHITECTURE.md) has no generics, as the storage would be a second parameter, and so some forty types of vectors. Its fields are public, as
  "the memory layout is part of the API". It moved its projections, one for each handedness and graphics API, out of `Mat4` into a [module of their own](https://github.com/bitshifter/glam-rs/blob/main/CHANGELOG.md).

## Deflate, PNG and JPEG

- [libdeflate](https://github.com/ebiggers/libdeflate/blob/master/lib/deflate_decompress.c) says why it is faster than zlib, "typically over 3 times": whole words read and copied, 64 bits kept, two symbols by one
  look into the table, and only whole buffers.
- [fdeflate](https://github.com/image-rs/fdeflate) says that it rivals `zlib-ng` and `zlib-rs` with no `unsafe`, and may stop and go on. [Its `read`](https://github.com/image-rs/fdeflate/blob/main/src/decompress.rs) writes to the
  caller's buffer, whose last 32 KiB are the history.
- [PNG's third edition](https://www.w3.org/TR/png-3/) is a W3C Recommendation of 2025-06-24, with animation and HDR. "Encountering an unknown ancillary chunk is never an error."
- Chromium [took libpng out](https://chromium.googlesource.com/chromium/src/+/32b26f051b8dc7c2ff94f0e207b718761eece3e6) of what Skia is built with there, for the Rust crate `png`, which has a
  [limit of 64 MiB](https://github.com/image-rs/image-png/blob/master/src/decoder/mod.rs) unless told.
- A JPEG's pixels are not fixed by its standard. `zune-jpeg` says that to equal libjpeg-turbo "will never be an aim". [libjpeg-turbo](https://github.com/libjpeg-turbo/libjpeg-turbo/blob/main/doc/libjpeg.txt) computes in
  integers by default, `JDCT_ISLOW`, and spreads the colors by a [triangle filter](https://github.com/libjpeg-turbo/libjpeg-turbo/blob/main/src/jdsample.c), so its pixels can be had exactly.
- [PngSuite](http://www.schaik.com/pngsuite/PngSuite.LICENSE) may be copied "for any purpose and without fee".
- A browser turns a picture as its metadata says, by [default](https://www.w3.org/TR/css-images-3/#the-image-orientation).

### Unpacking, measured

2026-12-26, the best of 27 runs on one fast core of a high-end laptop processor, in MB of what comes out a second. Ours makes its room anew each time, and the other two write to one that is there. The streams are zlib's, by its levels 1 and 6: 6 MB
of source text, 11.7 MB of a program for x86-64, and 9 MB of small noise as a filter of PNG leaves of a photo.

| | text, 1 | text, 6 | program, 1 | program, 6 | photo, 1 | photo, 6 |
|-|-|-|-|-|-|-|
| `hype.deflate` | 700 | 727 | 477 | 527 | 405 | 578 |
| zlib-ng 2, with vectors | 866 | 1,055 | 606 | 687 | 505 | 673 |
| libdeflate | 1,258 | 1,544 | 823 | 951 | 768 | 1,074 |

What it took from a first 110 MB/s: the sum of Adler-32 by columns of 16 bits, as to widen a byte to 32 bits is no instruction here; sums and shifts that wrap in the inner loop, as each place is checked where it is used; and two rules of the
compiler, by which a load of the first part of a vector is a move between registers, and a loop that only counts is left out, as was run for each byte of a `Vec[u8]` that ended. With those two the compiler checks itself with 2.0% fewer
instructions, in 3% less time, and is 6.6% smaller.

### Packing, measured

2026-12-26, on the same core and of the same three files: how many bytes of a hundred are left, and how many MB go in a second, by `Effort.Fast`, `Default` and `Best` and by the others' levels 1, 6 and 9.

| | text, 1 | text, 6 | text, 9 | program, 1 | program, 6 | program, 9 | photo, 1 | photo, 6 | photo, 9 |
|-|-|-|-|-|-|-|-|-|-|
| `hype.deflate` | 26.1, 86 | 23.7, 45 | 23.4, 20 | 37.8, 68 | 35.4, 35 | 35.1, 15 | 36.7, 32 | 36.7, 22 | 36.7, 13 |
| zlib-ng 2 | 35.7, 326 | 23.6, 91 | 23.5, 43 | 47.0, 264 | 35.4, 71 | 34.5, 24 | 68.8, 252 | 42.5, 39 | 42.3, 7 |
| libdeflate | 26.3, 239 | 23.5, 113 | 23.1, 37 | 38.0, 201 | 34.7, 91 | 34.3, 26 | 43.8, 275 | 39.8, 39 | 39.5, 14 |

Half of zlib-ng's speed by `Default`, most of it spent where the chain of places goes through memory. The photo is smaller, as a copy is taken there only if it saves bits. To price each byte by itself, and not all of them by their mean, made
text and programs up to 1% smaller and pictures 1 to 7%. Copies of three bytes, which zlib and libdeflate find too, gave 0.2 to 1.5% more for a tenth of the time, and are left out.

### PNG, measured

2026-12-26, on the same core, beside libpng 1.6 on zlib-ng, in MB of pixels a second. Pictures of 2,400 by 1,600: a photo, the same with an alpha, a drawing of a few shapes, and the photo with 200 colors, read from a palette and written without.

| | photo | with alpha | drawing | 200 colors |
|-|-|-|-|-|
| read, `hype.image` | 348 | 333 | 1,501 | 670 |
| read, libpng | 234 | 262 | 2,434 | 1,105 |
| written, `Fast` | 4,544 KB, 30 | 5,012 KB, 28 | 17.2 KB, 267 | 2,316 KB, 65 |
| written, `Default` | 4,519 KB, 19 | 4,982 KB, 16 | 17.5 KB, 237 | 2,293 KB, 32 |
| written, libpng, level 1 and one filter | 7,757 KB, 187 | 9,209 KB, 230 | 126 KB, 4,588 | 3,285 KB, 315 |
| written, libpng, level 6 | 4,882 KB, 29 | 5,497 KB, 33 | 17.4 KB, 311 | 2,243 KB, 71 |

What it took from a first 66 MB/s: Paeth's filter by bytes alone, a pixel a turn in one vector. `Fast` with that one filter for all rows is as small as every row by its best, so it is the one it has.

### JPEG, measured

2026-12-26, on the same core, beside libjpeg-turbo 3.2.1, in MB of pixels a second. A photo of 2,400 by 1,600, and one of 11 megapixels as its author wrote it, at 0.93 bytes a pixel.

| | quality 85, half colors | the same, progressive | quality 95, all colors | the large one |
|-|-|-|-|-|
| read, `hype.image` | 546 | 233 | 295 | 190 |
| read, libjpeg-turbo without its assembly | 690 | 362 | 392 | 255 |
| read, libjpeg-turbo | 1,435 | 510 | 692 | 361 |

Written, the photo of 2,400 by 1,600 with codes made for it:

| | quality 75, half colors | quality 95, all colors |
|-|-|-|
| `hype.image` | 319 | 185 |
| libjpeg-turbo without its assembly | 272 | 142 |
| libjpeg-turbo | 701 | 334 |

The files are the same to the byte: 490,126 and 1,156,346 bytes. So are 2,592 others, of 143 sizes in gray and color at 9 qualities. `cjpeg -progressive` makes that photo 2.7% smaller at 75 and 5.4% at 95.

The pixels that are read are the same in these, in 660 files that `cjpeg` made, of 16 ways to sample, 10 sizes, and 4 qualities, and in 139 others that were at hand.

What it took from a first 95 MB/s: the transform's turns by whole vectors, the colors by eight with no check for overflow, and a table that gives a short code and its number at once.

## The desktop

- **Files that are dropped**: Wayland by `wl_data_device`, which is bound already, and `text/uri-list`. Windows by
  [`RegisterDragDrop`](https://learn.microsoft.com/en-us/windows/win32/api/ole2/nf-ole2-registerdragdrop), which needs `OleInitialize`.
- **Dialogs**: Linux by the portal's [`FileChooser`](https://flatpak.github.io/xdg-desktop-portal/docs/doc-org.freedesktop.portal.FileChooser.html) over D-Bus, with the window named by
  [`xdg-foreign`](https://flatpak.github.io/xdg-desktop-portal/docs/window-identifiers.html). Its filters are "purely there to aid the user". [SDL](https://github.com/libsdl-org/SDL/blob/main/include/SDL3/SDL_dialog.h) answers later by a call on
  every system.
- **Gamepads**: the kernel [states where each button is](https://github.com/torvalds/linux/blob/master/Documentation/input/gamepad.rst), and "legacy drivers often don't comply". systemd
  [lets the person at the machine](https://github.com/systemd/systemd/blob/main/rules.d/70-uaccess.rules.in) open them. [SDL's list](https://github.com/mdqinc/SDL_GameControllerDB) for the others has 758 entries of Linux and 874 of Windows.
  On Windows [XInput 1.4](https://learn.microsoft.com/en-us/windows/win32/xinput/xinput-versions) is there and knows Xbox's kind, four at most. GameInput knows more, and a game
  ["must incorporate"](https://learn.microsoft.com/en-us/gaming/gdk/docs/features/common/input/overviews/input-nuget) an installer or a DLL of it.
- **Menus**: only macOS has a bar that is the system's. [winit](https://github.com/rust-windowing/winit/blob/master/FEATURES.md) leaves menus to others, and [muda](https://docs.rs/muda) goes by GTK on Linux.
- **GameInput 4.1.327**, by its [package](https://www.nuget.org/packages/Microsoft.GameInput), looked into on 2026-12-26: its header and its loader are under the MIT license, and `GameInputRedist.dll`, 1.3 MB for x86-64, under terms of Microsoft's own. The loader takes the
  newest of `GameInput.dll` and `GameInputRedist.dll` of the system, that of its installer, and one beside the program. Version 4.0 brought the last, and Switch Pro's gamepad, and 4.1 `IGameInputAutomation`, which makes a gamepad for a test.
