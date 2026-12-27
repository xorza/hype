#!/usr/bin/env python3
"""Takes the floats of 16 bits out of what a program for aarch64 Linux asks of its processor as it starts.

Valgrind does not know their instructions, so it tells a program that the processor lacks them. `timing` has none.
"""

import pathlib
import sys

# `mov x10, #floor` and `cmp x11, #floor`, by the bits of the kernel's word: AES, the product without carries and
# the atomics, and with them the two of the floats.
ALL = bytes.fromhex("0ae380d2"), bytes.fromhex("7f611cf1")
WITHOUT = bytes.fromhex("0a2380d2"), bytes.fromhex("7f6104f1")

program = pathlib.Path(sys.argv[1])
code = program.read_bytes()
for asked, instead in zip(ALL, WITHOUT):
    assert code.count(asked) == 1, asked.hex()
    code = code.replace(asked, instead)
program.write_bytes(code)
