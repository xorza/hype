"""Writes what is taken from the Unicode Character Database: the widths of characters, `table.rs`, which
`Width::of` reads, and the same for the compiler in Hype, `compiler/hype/source/src/width/table.hype`;
and upper and lower case for `core`, `library/core/src/unicode.hype`.

    python3 table.py <folder>

`<folder>` holds eight files of one Unicode version, as published under
https://www.unicode.org/Public/<version>/ucd/: `CaseFolding.txt`, `DerivedCoreProperties.txt`,
`EastAsianWidth.txt`, `HangulSyllableType.txt`, `PropList.txt`, `SpecialCasing.txt`, `UnicodeData.txt` and
`extracted/DerivedGeneralCategory.txt`.

The rules of the widths are those of Markus Kuhn's `wcwidth` (https://www.cl.cam.ac.uk/~mgk25/ucs/wcwidth.c),
which `Width::of` states; the first that holds gives the width.
"""

import re
import sys
import textwrap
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
# How many characters of white space `char.is_whitespace` of `core` writes out.
WHITE_SPACE = 25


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
    category_version, _, categories = read(folder / "extracted", "DerivedGeneralCategory")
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


def fields(folder, name):
    """The file's Unicode version and the fields of its lines."""
    text = (folder / f"{name}.txt").read_text(encoding="utf-8")
    version = re.match(rf"# {name}-(\d+\.\d+\.\d+)\.txt", text)
    lines = (line.split("#")[0].strip() for line in text.splitlines())
    return version and version[1], [[field.strip() for field in line.split(";")] for line in lines if line]


def characters(field):
    return tuple(int(word, 16) for word in field.split())


class Cases:
    """What each character is in upper case, in lower case and folded, where that is not itself, and which
    say whether a sigma ends a word."""

    def __init__(self, folder, version):
        self.upper, self.lower, self.folded = {}, {}, {}
        # The one file that does not say its version.
        _, data = fields(folder, "UnicodeData")
        for point, *_, upper, lower, _ in data:
            for cased, field in [(self.upper, upper), (self.lower, lower)]:
                if field:
                    cased[int(point, 16)] = characters(field)
        special_version, special = fields(folder, "SpecialCasing")
        for point, lower, _, upper, condition, *_ in special:
            # One with a condition is the final sigma's or a language's.
            if condition:
                continue
            for cased, field in [(self.upper, upper), (self.lower, lower)]:
                if len(characters(field)) > 1:
                    cased[int(point, 16)] = characters(field)
        folding_version, folding = fields(folder, "CaseFolding")
        for point, status, folded, _ in folding:
            if status in ("C", "F"):
                self.folded[int(point, 16)] = characters(folded)
        core_version, _, core = read(folder, "DerivedCoreProperties")
        list_version, _, listed = read(folder, "PropList")
        assert {special_version, folding_version, core_version, list_version} == {version}
        self.ignorable = members(core, "Case_Ignorable")
        self.cased = members(core, "Cased")
        assert len(members(listed, "White_Space")) == WHITE_SPACE


def members(rows, wanted):
    return {point for first, last, value in rows if value == wanted for point in range(first, last + 1)}


def case_runs(cased):
    """Each run of characters, every one or every other, that are one distance from their other case:
    `[first, count, step, distance]`, the distance as the lowest 16 bits have it."""
    runs = []
    for point, to in sorted(cased.items()):
        if len(to) > 1:
            continue
        assert point >> 16 == to[0] >> 16, f"{point:X} is in another plane"
        distance = to[0] - point & 0xFFFF
        if runs and runs[-1][3] == distance:
            first, count, step, _ = runs[-1]
            gap = point - (first + (count - 1) * step)
            if gap in (1, 2) and (count == 1 or gap == step) and count < 0xFF:
                runs[-1][1:3] = [count + 1, gap]
                continue
        runs.append([point, 1, 1, distance])
    return runs


def packed_runs(points, passed_over=frozenset()):
    """Each run of `points`, over those of `passed_over` too: the first above 11 bits of how many follow."""
    runs = []
    for point in sorted(points):
        if runs:
            first, last = runs[-1]
            if all(between in passed_over for between in range(last + 1, point)) and point - first < 1 << 11:
                runs[-1][1] = point
                continue
        runs.append([point, point])
    return [first << 11 | last - first for first, last in runs]


def summed(answer):
    """One number of what `answer` gives for each character."""
    total = 0
    for point in range(CODE_POINTS):
        if not 0xD800 <= point <= 0xDFFF:
            for part in (*answer(point), CODE_POINTS):
                total = total * 31 + part & (1 << 64) - 1
    return total


def unicode(version, cases):
    several = {point: to for point, to in cases.upper.items() if len(to) > 1}
    assert {point: to for point, to in cases.lower.items() if len(to) > 1} == {0x130: (0x69, 0x307)}
    beside = lambda point: [1 if point in cases.ignorable else 2 if point in cases.cased else 0]
    of = lambda cased: lambda point: cased.get(point, (point,))

    def runs(cased):
        for first, count, step, distance in case_runs(cased):
            yield f"    CaseRun(first: '\\u{{{first:X}}}', count: {count}, step: {step}, distance: {distance}),"

    def packed(values):
        # As many in a line as `hype fmt` puts there.
        words = " ".join(f"0x{value:X}," for value in values)
        yield from textwrap.wrap(words, 100, initial_indent="    ", subsequent_indent="    ")

    def three(to):
        assert max(to) < 0x10000
        return ", ".join(f"0x{part:X}" for part in (*to, 0, 0)[:3])

    return [
        f"//! Written by the Rust compiler's `table.py` from the Unicode Character Database {version},",
        "//! never by hand. The data is Unicode's, under `LICENSE-UNICODE` at the repository's root.",
        "",
        "use letter_case.{CaseRun, Several}",
        "",
        "/// The version of Unicode by which `core` tells white space and upper and lower case.",
        f'export comptime UNICODE_VERSION: &Str = "{version}"',
        "",
        "/// Each run of characters that are one other in upper case, in order.",
        "pub comptime UPPER = [",
        *runs(cases.upper),
        "]",
        "",
        "/// Each run of characters that are one other in lower case, in order.",
        "pub comptime LOWER = [",
        *runs(cases.lower),
        "]",
        "",
        "/// Each character that is several in upper case, in order, with a zero for one that is not there.",
        "pub comptime UPPER_SEVERAL = [",
        *(f"    Several(of: '\\u{{{point:X}}}', to: [{three(to)}])," for point, to in sorted(several.items())),
        "]",
        "",
        "/// Each run of the characters that are `Case_Ignorable`: the first, above 11 bits of how many follow it.",
        "pub comptime IGNORABLE: &[u32] = &[",
        *packed(packed_runs(cases.ignorable)),
        "]",
        "",
        "/// Each run of the characters that are `Cased`, some that are `Case_Ignorable` among them, in the same form.",
        "pub comptime CASED: &[u32] = &[",
        *packed(packed_runs(cases.cased - cases.ignorable, cases.ignorable)),
        "]",
        "",
        "/// What the upper case, the lower case and the folding of all characters sum to, and which of the two tables",
        "/// above each is in, by Unicode's files and not by the tables.",
        "@when(test)",
        "pub comptime SUMS: Array[u64, 4] = [",
        *packed([summed(answer) for answer in [of(cases.upper), of(cases.lower), of(cases.folded), beside]]),
        "]",
    ]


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
        "pub(parent) comptime RUNS = [",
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
        (root / "library/core/src/unicode.hype", unicode(version, Cases(Path(folder), version))),
    ]:
        path.write_text("\n".join(lines) + "\n", encoding="utf-8")


main()
