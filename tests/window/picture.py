"""What `examples/triangle` draws, as its programs beside this one read it."""

import math
import os
import struct
import tempfile
import zlib

# What it clears with, and how much of the smaller side of the window it fills.
CLEAR = 0.02
SIDE = 0.9
# Of the clear color, whose encoding is exact, a driver may round either way.
CLEAR_SLACK = 1


def encoded(linear):
    return round(255 * (1.055 * linear ** (1 / 2.4) - 0.055 if linear > 0.0031308 else 12.92 * linear))


def wrong_with(rows, width, height, inset=0):
    """What is wrong with a picture of it, or none. A pixel is 4 bytes, of which blue is the first and red the third, and the
    corners are looked at `inset` pixels from the edges."""
    clear = encoded(CLEAR)
    right, bottom = width - 1 - inset, height - 1 - inset
    for x, y in ((inset, inset), (right, inset), (inset, bottom), (right, bottom)):
        pixel = rows[y][x * 4 : x * 4 + 3]
        if any(abs(channel - clear) > CLEAR_SLACK for channel in pixel):
            return f"the corner {x}, {y} is {tuple(pixel)}, not {clear}"
    covered = 0
    # The sums of where red, green and blue are the most of a pixel.
    sums = {channel: [0, 0, 0] for channel in range(3)}
    for y, row in enumerate(rows[inset : height - inset], inset):
        for x in range(inset, width - inset):
            pixel = row[x * 4 : x * 4 + 3]
            if max(pixel) > clear + CLEAR_SLACK:
                covered += 1
                of = sums[2 - pixel.index(max(pixel))]
                of[0] += x
                of[1] += y
                of[2] += 1
    # Three corners on a circle.
    radius = SIDE * min(width, height) / 2
    area = 3 * math.sqrt(3) / 4 * radius * radius
    # Each edge may be off by half a pixel, all along it.
    slack = 3 * math.sqrt(3) * radius / 2
    if abs(covered - area) > slack:
        return f"the triangle covers {covered} pixels, not {area:.0f}"
    red, green, blue = ((of[0] / of[2], of[1] / of[2]) for of in sums.values())
    # Red, green, blue go around to the left, where y goes down: a picture upside down has them to the right.
    turn = (green[0] - red[0]) * (blue[1] - red[1]) - (green[1] - red[1]) * (blue[0] - red[0])
    return None if turn < 0 else "the triangle is mirrored"


def kept(rows, width, height):
    """Where a picture that is wrong was saved, to be looked at."""

    def chunk(kind, data):
        return struct.pack(">I", len(data)) + kind + data + struct.pack(">I", zlib.crc32(kind + data))

    raw = bytearray()
    for row in rows:
        # Red goes before blue, and what is behind a window is not seen.
        line = bytearray(row[: width * 4])
        line[0::4], line[2::4], line[3::4] = line[2::4], line[0::4], b"\xff" * width
        raw += b"\0" + line
    file, path = tempfile.mkstemp(".png", "wrong-")
    with os.fdopen(file, "wb") as png:
        png.write(b"\x89PNG\r\n\x1a\n" + chunk(b"IHDR", struct.pack(">IIBBBBB", width, height, 8, 6, 0, 0, 0)))
        png.write(chunk(b"IDAT", zlib.compress(raw)) + chunk(b"IEND", b""))
    return path
