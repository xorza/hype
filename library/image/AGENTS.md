# `hype.image`

Pictures read from the bytes of their files and written to them, in safe code. PNG is written from its [third edition](https://www.w3.org/TR/png-3/).

`image.hype` has the picture. A format is a module, and its parts lie in the folder beside it: of `png.hype`, `parts.hype` goes over the chunks and keeps what counts, and `canvas.hype` makes rows of what comes out of `hype.deflate`, by
`filter.hype`, and pixels of the rows, by `layout.hype`. `turn.hype` reads Exif.

- **One package for all formats**, as they give one type. A program that calls one has no code of the other.
- **`read` gives what the file holds, and `into_rgba8` what a GPU takes.** Refused: always four bytes, as [stb_image](https://github.com/nothings/stb/blob/master/stb_image.h) is mostly used, by which 16 bits are lost without a word.
- **The picture is upright**: where Exif says that it was turned, `read` turns it, as [browsers do](https://www.w3.org/TR/css-images-3/#the-image-orientation). Refused: a field that says it, which who does not know of it shows a photo on its side by.
- **Colors are told and not converted.** A conversion waits for a program that shows more than sRGB.
- **A file that is broken or cut short is an error, and no part of a picture.** What PNG calls ancillary is passed over where it is wrong, as its third edition asks. Refused: what is there and gray for the rest, as browsers show, which is right where
  a person waits.
- **What libpng, Go and browsers all let pass, passes here**: a color past the end of the palette is black, and data after the last row is not looked at.
- **`ReadLimits` is checked against the size in the header, before room is made**, and so is whether so few packed bytes can give so much: Deflate makes 1,032 bytes of one at the most. A file of 100 bytes that says it is a gigabyte is `CutShort`.

## PNG

- **Every kind is read, the interlaced too.** An animation gives its still picture, until a program needs the rest.
- **A filter is undone a pixel a turn, in one vector of 16 bytes**, all four by one loop, as [libpng](https://github.com/pnggroup/libpng/blob/libpng16/intel/filter_sse2_intrinsics.c) does. Paeth's needs no more than 8 bits of a number: the third of
  its distances counts only where the other two are to both sides, and is what they differ by. With it a photo is read [faster than by libpng](../../docs/research/2026-12-26-args-math-images-desktop.md#png-measured).
- **It is held to [PngSuite](http://www.schaik.com/pngsuite/)**, each file to what the decoder of `test_data.py` makes of it, which is written apart from this one. Refused: the files beside the tests, which a test has no way to read but by the system.
- **A row is written by the filter that leaves the least**, by the sum of how far its bytes are from 0, as the format's authors
  [advise](https://www.w3.org/TR/png-3/#12Filter-selection), and by Paeth's for `Effort.Fast`. A palette is not looked for, and a picture whose samples are 16 bits is not made one of 8: the file holds what the picture does.
- **A gamma that PNG has no number for is a panic**, as no file gives one: it was made by the program.
