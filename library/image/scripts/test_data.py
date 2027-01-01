#!/usr/bin/env python3
"""Writes `src/png/suite.hype`: the files of PngSuite, and of each what the decoder below makes of it, which is written from the
specification to be plain and not quick. Or `src/jpeg/suite.hype`: files that `cjpeg` writes, and what `djpeg` makes of each, both
of libjpeg-turbo, whose pixels are to be had; and of the pictures of PngSuite what `cjpeg` makes, whose bytes are.

    scripts/test_data.py png <PngSuite, unpacked> > src/png/suite.hype
    scripts/test_data.py jpeg <PngSuite, unpacked> > src/jpeg/suite.hype

PngSuite is from http://www.schaik.com/pngsuite/, by Willem van Schaik, who lets it be copied for any purpose.
"""

import base64
import pathlib
import struct
import subprocess
import sys
import tempfile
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
    "xs1n0g01": "not a file of this format", "xs2n0g01": "not a file of this format", "xs4n0g01": "not a file of this format", "xs7n0g01": "not a file of this format",
    "xcrn0g04": "not a file of this format", "xlfn0g04": "not a file of this format", "xhdn0g08": "the picture is malformed at byte 8", "xcsn0g01": "the picture is malformed at byte 49",
    "xc1n0g08": "the picture is malformed at byte 8", "xc9n2c08": "the picture is malformed at byte 8", "xd0n2c08": "the picture is malformed at byte 8", "xd3n2c08": "the picture is malformed at byte 8",
    "xd9n2c08": "the picture is malformed at byte 8", "xdtn0g01": "the picture is malformed at byte 49",
}


def tell(name, file, wanted):
    print(f'    Case(name: "{name}", wanted: "{wanted}", file: "{base64.b64encode(file).decode()}"),')


def png_suite(folder):
    print('''//! PngSuite, by [Willem van Schaik](http://www.schaik.com/pngsuite/): "Permission to use, copy, modify and distribute these images for any purpose and without fee is hereby
//! granted." By `scripts/test_data.py`, with what its decoder makes of each.
@when(test) module

use core.build.test
use suite.Case

pub comptime SUITE: &[Case] = &[''')
    for path in sorted(pathlib.Path(folder).glob("*.png")):
        file = path.read_bytes()
        if path.stem in WRONG:
            wanted = WRONG[path.stem]
        else:
            width, height, count, bits, samples, said = decode(file)
            text = b"".join(n.to_bytes(bits // 8, "big") for n in samples)
            wanted = f"{width}x{height}x{count} {bits} {zlib.adler32(text)} {said}"
        tell(path.stem, file, wanted)
    print("]")


def drawn(width, height, count):
    """A slope, with edges and with noise, so that there are frequencies of each kind."""
    numbers, seed = bytearray(), 1
    for y in range(height):
        for x in range(width):
            for nth in range(count):
                seed = seed * 1103515245 + 12345 & 0x7FFFFFFF
                noise = seed >> 16 & 63 if x > y else 0
                edge = 90 if (x // 5 + y // 7 + nth) % 3 == 0 else 0
                numbers.append((x * 5 + y * 3 + nth * 40 + noise + edge) % 256)
    return b"P%d\n%d %d\n255\n" % (5 if count == 1 else 6, width, height) + bytes(numbers)


# How each is written: its size, how many numbers a pixel has, and what `cjpeg` is told.
WRITTEN = {
    "gray": (17, 11, 1, ""),
    "gray progressive": (33, 20, 1, "-progressive"),
    "full": (17, 9, 3, "-sample 1x1"),
    "halves across": (35, 18, 3, "-sample 2x1"),
    "halves down": (18, 35, 3, "-sample 1x2"),
    "halves both ways": (35, 35, 3, "-sample 2x2"),
    "halves of an even size": (32, 32, 3, "-sample 2x2"),
    "quarters": (37, 21, 3, "-sample 4x1"),
    "quarters and halves": (37, 21, 3, "-sample 4x2"),
    "colors with more than the brightness": (21, 19, 3, "-sample 1x1,2x2,1x2"),
    "one pixel": (1, 1, 3, "-sample 2x2"),
    "three samples of two halves": (3, 5, 3, "-sample 2x2"),
    "five pixels wide": (5, 3, 3, "-sample 2x1"),
    "best": (24, 24, 3, "-quality 100 -sample 1x1"),
    "worst": (40, 24, 3, "-quality 3"),
    "two bytes a divisor": (24, 24, 3, "-quality 1"),
    "restarts": (50, 34, 3, "-restart 2B"),
    "restarts progressive": (50, 34, 3, "-progressive -restart 1B"),
    "progressive": (50, 34, 3, "-progressive"),
    "progressive full": (40, 40, 3, "-progressive -sample 1x1 -quality 95"),
    "a scan each": (35, 20, 3, "-scans"),
    "red green blue": (20, 20, 3, "-rgb"),
    "red green blue progressive": (20, 20, 3, "-rgb -progressive"),
}
# The components one after the other.
SCANS = b"0;\n1;\n2;\n"


# The qualities that pictures are written at, each at one of these.
QUALITIES = (75, 90, 1, 50, 100, 89, 20)


def jpeg_suite(folder):
    print("""//! JPEG files, by `scripts/test_data.py`: `cjpeg` of libjpeg-turbo wrote them, and each is to be what its `djpeg` makes of it.
@when(test) module

use core.build.test
use suite.Case

/// A picture of PngSuite, and the Adler-32 of the file that `cjpeg -baseline -optimize` makes of it.
@derive(Copy)
pub struct Written { pub name: &Str, pub quality: u8, pub sum: u32 }

pub comptime SUITE: &[Case] = &[""")
    for name, (width, height, count, told) in WRITTEN.items():
        words = told.split()
        with tempfile.NamedTemporaryFile() as scans:
            scans.write(SCANS)
            scans.flush()
            if words == ["-scans"]:
                words.append(scans.name)
            file = subprocess.run(["cjpeg", *words], input=drawn(width, height, count), capture_output=True, check=True).stdout
        read = subprocess.run(["djpeg", "-pnm"], input=file, capture_output=True, check=True).stdout
        size, numbers = read.split(b"\n255\n", 1)
        assert size == b"P%d\n%d %d" % (5 if count == 1 else 6, width, height)
        tell(name, file, f"{width}x{height}x{count} 8 {zlib.adler32(numbers)} Unsaid")
    print("]\n\npub comptime WRITTEN: &[Written] = &[")
    nth = 0
    for path in sorted(pathlib.Path(folder).glob("*.png")):
        if path.stem in WRONG:
            continue
        width, height, count, bits, samples, _ = decode(path.read_bytes())
        if count not in (1, 3) or bits != 8:
            continue
        quality = QUALITIES[nth % len(QUALITIES)]
        nth += 1
        picture = b"P%d\n%d %d\n255\n" % (5 if count == 1 else 6, width, height) + bytes(samples)
        told = ["-baseline", "-optimize", "-quality", str(quality)]
        if count == 3:
            told += ["-sample", "1x1" if quality >= 90 else "2x2"]
        file = subprocess.run(["cjpeg", *told], input=picture, capture_output=True, check=True).stdout
        print(f'    Written(name: "{path.stem}", quality: {quality}, sum: {zlib.adler32(file)}),')
    print("]")


if __name__ == "__main__":
    png_suite(sys.argv[2]) if sys.argv[1] == "png" else jpeg_suite(sys.argv[2])
