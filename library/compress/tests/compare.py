#!/usr/bin/env python3
"""Holds `hype.compress` to zlib and libzstd, on made inputs: each reads what the other packed.

    library/compress/tests/compare.py <hype> <folder> [--seed <n>] [--rounds <n>]

`<hype>` is the compiler and `<folder>` where what is built is kept. It needs a Python with `compression.zstd`, which 3.14 has.
"""

import pathlib
import random
import sys
import zlib
from compression import zstd

HERE = pathlib.Path(__file__).resolve().parent
sys.path.insert(0, str(HERE.parents[2] / "tests/peers"))

import peers

# By the bits of the window that zlib takes, where more than 15 says which head there is.
WINDOW_BITS = {"raw": -15, "zlib": 15, "gzip": 31}
FORMATS = [*WINDOW_BITS, "zstd"]
EFFORTS = ["fast", "default", "best"]
# About the sizes at which a packer goes over to something else, and those of its tables.
SIZES = [0, 1, 2, 3, 4, 5, 15, 16, 17, 63, 64, 65, 255, 256, 257, 258, 259, 1023, 1024, 32767, 32768, 32769, 65535, 65536, 65791, 65792]
# Longer than a block of zstd, and than the window of `fast` and of `best`.
LONG_SIZES = [131071, 131072, 131073, 262144, 262145, 700_000, 5_000_000]


def text_of(made, size):
    """Bytes with as many copies, and from as far, as chance has it."""
    letters = made.choice([1, 2, 5, 30, 256])
    copies = made.choice([0, 0.02, 0.2, 0.7])
    text = bytearray()
    while len(text) < size:
        if text and made.random() < copies:
            far = made.randrange(1, min(len(text), made.choice([4, 300, 40_000, 5_000_000])) + 1)
            count = made.choice([3, 4, 9, 258, 259, 3000])
            start = len(text) - far
            text += (text[start : start + count] * (count // far + 1))[:count]
        else:
            text += bytes(made.randrange(letters) for _ in range(made.choice([1, 3, 50, 900])))
    return bytes(text[:size])


def pack(form, text, made):
    if form == "zstd":
        level = made.choice([-5, 1, 3, 9, 19])
        return zstd.compress(text, options={zstd.CompressionParameter.compression_level: level, zstd.CompressionParameter.checksum_flag: made.randrange(2)})
    packer = zlib.compressobj(made.randrange(10), zlib.DEFLATED, WINDOW_BITS[form], made.randrange(1, 10), made.randrange(5))
    return packer.compress(text) + packer.flush()


def unpack(form, packed):
    """What is behind the end is wrong as well."""
    unpacker = zstd.ZstdDecompressor() if form == "zstd" else zlib.decompressobj(WINDOW_BITS[form])
    text = unpacker.decompress(packed) + (b"" if form == "zstd" else unpacker.flush())
    if not unpacker.eof or unpacker.unused_data:
        raise ValueError("it does not end where it is to")
    return text


def is_kept(operation, form, text, answer):
    if answer == "error":
        return False
    given = b"" if answer == "-" else bytes.fromhex(answer)
    try:
        return (unpack(form, given) if operation == "pack" else given) == text
    except (ValueError, zlib.error, zstd.ZstdError):
        return False


def main():
    arguments = peers.Arguments(__doc__)
    arguments.add_argument("--seed", type=int, default=1)
    arguments.add_argument("--rounds", type=int, default=500)
    given = arguments.given()
    made = random.Random(given.seed)

    program = peers.build(given.hype, HERE / "compare/ours", given.folder / "ours")

    asked = []
    sizes = SIZES + LONG_SIZES + [made.randrange(made.choice([300, 5_000, 80_000])) for _ in range(given.rounds)]
    for size in sizes:
        text = text_of(made, size)
        for form in FORMATS:
            asked.append(("unpack", form, "default", pack(form, text, made), text))
            for effort in EFFORTS:
                asked.append(("pack", form, effort, text, text))
    requests = given.folder / "asked.txt"
    with requests.open("w") as file:
        for operation, form, effort, bytes_given, _ in asked:
            file.write(f"{operation} {form} {effort} {bytes_given.hex() or '-'}\n")

    answers = peers.answers_of(program, requests)
    with peers.Wrong(given.folder) as wrong:
        for (operation, form, effort, bytes_given, text), answer in zip(asked, answers):
            if not is_kept(operation, form, text, answer):
                wrong.add(f"{operation} {form} {effort} of {len(text)} bytes\n    {bytes_given.hex()}\n    gives {answer}")
        print(f"{len(asked)} asked, {wrong.count} wrong")
    sys.exit(wrong.count != 0)


if __name__ == "__main__":
    main()
