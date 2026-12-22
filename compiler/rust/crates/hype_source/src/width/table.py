"""Writes the widths of characters from the Unicode Character Database: `table.rs`, which
`Width::of` reads, and the same for the compiler in Hype, `compiler/hype/source/src/width/table.hype`.

    python3 table.py <folder>

`<folder>` holds three files of one Unicode version, as published under
https://www.unicode.org/Public/<version>/ucd/: `EastAsianWidth.txt`, `HangulSyllableType.txt`
and `extracted/DerivedGeneralCategory.txt`.

The rules are those of Markus Kuhn's `wcwidth` (https://www.cl.cam.ac.uk/~mgk25/ucs/wcwidth.c),
which `Width::of` states; the first that holds gives the width.
"""

import re
import sys
from pathlib import Path

CODE_POINTS = 0x110000
SOFT_HYPHEN = 0xAD
# What `EastAsianWidth.txt` gives a code point it does not list, in its header's words.
WIDE_UNLESS_LISTED = [
    ("U+3400..U+4DBF", 0x3400, 0x4DBF),
    ("U+4E00..U+9FFF", 0x4E00, 0x9FFF),
    ("U+F900..U+FAFF", 0xF900, 0xFAFF),
    ("U+20000..U+2FFFD", 0x20000, 0x2FFFD),
    ("U+30000..U+3FFFD", 0x30000, 0x3FFFD),
]
LINE = re.compile(r"([0-9A-F]{4,6})(?:\.\.([0-9A-F]{4,6}))?\s*;\s*(\w+)")


def read(folder, name):
    """The file's Unicode version, its header and its `(first, last, value)` lines."""
    text = (folder / f"{name}.txt").read_text(encoding="utf-8")
    lines = text.splitlines()
    version = re.fullmatch(rf"# {name}-(\d+\.\d+\.\d+)\.txt", lines[0])
    assert version, f"{name}.txt: no version in its first line"
    header = "\n".join(line for line in lines if line.startswith("#"))
    rows = []
    for line in lines:
        if not line or line.startswith("#"):
            continue
        match = LINE.match(line)
        assert match, f"{name}.txt: {line!r}"
        first = int(match[1], 16)
        last = int(match[2], 16) if match[2] else first
        assert first <= last < CODE_POINTS, f"{name}.txt: {line!r}"
        rows.append((first, last, match[3]))
    return version[1], header, rows


def widths(folder):
    version, header, east_asian = read(folder, "EastAsianWidth")
    category_version, _, categories = read(folder, "DerivedGeneralCategory")
    hangul_version, _, hangul = read(folder, "HangulSyllableType")
    assert category_version == version, f"{category_version} beside {version}"
    assert hangul_version == version, f"{hangul_version} beside {version}"

    width = bytearray([1]) * CODE_POINTS
    for words, first, last in WIDE_UNLESS_LISTED:
        assert words in header, f"EastAsianWidth.txt no longer names {words}"
        width[first : last + 1] = bytes([2]) * (last + 1 - first)
    for first, last, value in east_asian:
        cells = 2 if value in ("W", "F") else 1
        width[first : last + 1] = bytes([cells]) * (last + 1 - first)
    for first, last, value in categories:
        if value in ("Mn", "Me", "Cf"):
            width[first : last + 1] = bytes(last + 1 - first)
    for first, last, value in hangul:
        if value in ("V", "T"):
            width[first : last + 1] = bytes(last + 1 - first)
    width[SOFT_HYPHEN] = 1
    return version, width


def ranges(width):
    """Each run of one width other than 1: `(first, last, width)`."""
    runs = []
    first = 0
    for point in range(1, CODE_POINTS + 1):
        if point == CODE_POINTS or width[point] != width[first]:
            if width[first] != 1:
                runs.append((first, point - 1, width[first]))
            first = point
    return runs


def rust(version, runs):
    names = {0: "Zero", 2: "Two"}
    return [
        f"//! Written by `table.py` from the Unicode Character Database {version}, never by hand. The",
        "//! data is Unicode's, under `LICENSE-UNICODE` at the repository's root.",
        "",
        "use crate::width::Width;",
        "",
        "/// Each run of characters that are not one cell wide, from its first to its last, in order.",
        "pub(super) const RANGES: &[(char, char, Width)] = &[",
        *(
            f"    ('\\u{{{first:X}}}', '\\u{{{last:X}}}', Width::{names[cells]}),"
            for first, last, cells in runs
        ),
        "];",
    ]


def hype(version, runs):
    return [
        f"//! Written by the Rust compiler's `table.py` from the Unicode Character Database {version},",
        "//! never by hand. The data is Unicode's, under `LICENSE-UNICODE` at the repository's root.",
        "",
        "use width.Run",
        "",
        "/// Each run of characters that are not one cell wide, in order.",
        "pub comptime RUNS = [",
        *(
            f"    Run(first: '\\u{{{first:X}}}', last: '\\u{{{last:X}}}', cells: {cells}),"
            for first, last, cells in runs
        ),
        "]",
    ]


def main():
    (folder,) = sys.argv[1:]
    version, width = widths(Path(folder))
    runs = ranges(width)
    # No run reaches into the surrogates, which are no `char`.
    for first, last, _ in runs:
        assert last < 0xD800 or first > 0xDFFF, f"{first:X}..{last:X}"
    here = Path(__file__).resolve()
    root = here.parents[6]
    for path, lines in [
        (here.with_name("table.rs"), rust(version, runs)),
        (root / "compiler/hype/source/src/width/table.hype", hype(version, runs)),
    ]:
        path.write_text("\n".join(lines) + "\n", encoding="utf-8")


main()
