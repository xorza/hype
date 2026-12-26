#!/usr/bin/env python3
"""Writes `src/png/suite.hype`: the files of PngSuite, and of each what the decoder below makes of it, which is written from the
specification to be plain and not quick.

    test_data.py <PngSuite, unpacked> > src/png/suite.hype

PngSuite is from http://www.schaik.com/pngsuite/, by Willem van Schaik, who lets it be copied for any purpose.
"""

import base64
import pathlib
import struct
import sys
import zlib

SIGNATURE = b"\x89PNG\r\n\x1a\n"
CHANNELS = {0: 1, 2: 3, 3: 1, 4: 2, 6: 4}
ADAM7 = [(0, 0, 8, 8), (4, 0, 8, 8), (0, 4, 4, 8), (2, 0, 4, 4), (0, 2, 2, 4), (1, 0, 2, 2), (0, 1, 1, 2)]


def paeth(a, b, c):
    p = a + b - c
    return min((abs(p - a), 0, a), (abs(p - b), 1, b), (abs(p - c), 2, c))[2]


def rows(raw, at, width, height, bits):
    """The samples' bytes of each row, and where the next pass starts."""
    row_len, back = (width * bits + 7) // 8, max(bits // 8, 1)
    above, all_rows = bytes(row_len), []
    for _ in range(height):
        kind, row = raw[at], bytearray(raw[at + 1 : at + 1 + row_len])
        at += 1 + row_len
        for x in range(row_len):
            a, c = (row[x - back], above[x - back]) if x >= back else (0, 0)
            b = above[x]
            row[x] = (row[x] + (0, a, b, (a + b) // 2, paeth(a, b, c))[kind]) & 255
        all_rows.append(row)
        above = row
    return all_rows, at


def numbers(row, width, count, depth):
    all_bits = int.from_bytes(row, "big") if row else 0
    total = len(row) * 8
    return [all_bits >> (total - (nth + 1) * depth) & ((1 << depth) - 1) for nth in range(width * count)]


def decode(file):
    """The width, the height, how many numbers a pixel has, how many bits each, all of them, and what the colors are."""
    assert file.startswith(SIGNATURE)
    at, chunks = 8, []
    while at < len(file):
        length, kind = struct.unpack_from(">I4s", file, at)
        data = file[at + 8 : at + 8 + length]
        assert zlib.crc32(kind + data) == int.from_bytes(file[at + 8 + length : at + 12 + length], "big")
        chunks.append((kind, data))
        at += 12 + length
    first = {}
    for kind, data in chunks:
        first.setdefault(kind, data)
    width, height, depth, color, _, _, laced = struct.unpack(">IIBBBBB", first[b"IHDR"])
    raw = zlib.decompress(b"".join(data for kind, data in chunks if kind == b"IDAT"))
    count = CHANNELS[color]
    picture = [None] * (width * height)
    at = 0
    for x0, y0, step_x, step_y in ADAM7 if laced else [(0, 0, 1, 1)]:
        across, down = len(range(x0, width, step_x)), len(range(y0, height, step_y))
        if across == 0:
            continue
        lines, at = rows(raw, at, across, down, count * depth)
        for y, line in enumerate(lines):
            of_row = numbers(line, across, count, depth)
            for x in range(across):
                picture[(y0 + y * step_y) * width + x0 + x * step_x] = tuple(of_row[x * count : (x + 1) * count])
    clear = first.get(b"tRNS")
    if color == 3:
        table = [tuple(first[b"PLTE"][nth : nth + 3]) for nth in range(0, len(first[b"PLTE"]), 3)]
        if clear is not None:
            table = [it + ((clear[nth] if nth < len(clear) else 255),) for nth, it in enumerate(table)]
        picture = [table[it[0]] for it in picture]
    else:
        scale = 255 // ((1 << depth) - 1) if depth < 8 else 1
        most = 65535 if depth == 16 else 255
        key = struct.unpack(f">{count}H", clear) if clear is not None else None
        picture = [tuple(n * scale for n in it) + ((0 if it == key else most,) if key else ()) for it in picture]
    # PngSuite has one with Exif, which stands upright.
    said = "Unsaid"
    if b"gAMA" in first:
        said = f"Gamma {100000 / int.from_bytes(first[b'gAMA'], 'big'):.4f}"
    if b"sRGB" in first:
        said = "Srgb"
    if b"iCCP" in first:
        said = "Profile"
    return width, height, len(picture[0]), max(depth, 8), [n for it in picture for n in it], said


# What each of those that are wrong is.
WRONG = {
    "xs1n0g01": "NotThisFormat", "xs2n0g01": "NotThisFormat", "xs4n0g01": "NotThisFormat", "xs7n0g01": "NotThisFormat",
    "xcrn0g04": "NotThisFormat", "xlfn0g04": "NotThisFormat", "xhdn0g08": "Malformed(8)", "xcsn0g01": "Malformed(49)",
    "xc1n0g08": "Malformed(8)", "xc9n2c08": "Malformed(8)", "xd0n2c08": "Malformed(8)", "xd3n2c08": "Malformed(8)",
    "xd9n2c08": "Malformed(8)", "xdtn0g01": "Malformed(49)",
}


def main():
    print('''//! PngSuite, by [Willem van Schaik](http://www.schaik.com/pngsuite/): "Permission to use, copy, modify and distribute these images for any purpose and without fee is hereby
//! granted." By `test_data.py`, with what its decoder makes of each.
@when(test) module

use core.marker.Copy

@derive(Copy)
pub struct Case {
    pub name: &Str,
    /// Its width, height, numbers a pixel and bits a number, the Adler-32 of them all, the higher byte first, and what the colors are. Or the error.
    pub wanted: &Str,
    /// In base 64.
    pub file: &Str,
}

pub comptime SUITE: &[Case] = &[''')
    for path in sorted(pathlib.Path(sys.argv[1]).glob("*.png")):
        file = path.read_bytes()
        if path.stem in WRONG:
            wanted = WRONG[path.stem]
        else:
            width, height, count, bits, samples, said = decode(file)
            text = b"".join(n.to_bytes(bits // 8, "big") for n in samples)
            wanted = f"{width}x{height}x{count} {bits} {zlib.adler32(text)} {said}"
        print(f'    Case(name: "{path.stem}", wanted: "{wanted}", file: "{base64.b64encode(file).decode()}"),')
    print("]")


if __name__ == "__main__":
    main()
