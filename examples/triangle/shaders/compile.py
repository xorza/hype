#!/usr/bin/env python3
"""Compiles the shaders of this folder to SPIR-V, and writes them as `src/shaders.hype`.

    examples/triangle/shaders/compile.py
    hype fmt examples/triangle

It needs `glslc`, of https://github.com/google/shaderc. The program needs neither: what is written here is committed.
"""

import struct
import subprocess
from pathlib import Path

HERE = Path(__file__).resolve().parent
SHADERS = [("VERTEX", "triangle.vert"), ("FRAGMENT", "triangle.frag")]


def words(name):
    code = subprocess.run(
        ["glslc", "--target-env=vulkan1.4", "-O", "-o", "-", HERE / name], check=True, capture_output=True
    ).stdout
    return struct.unpack(f"<{len(code) // 4}I", code)


def main():
    lines = ["//! The shaders in SPIR-V, written by `shaders/compile.py`: not to be changed by hand.", ""]
    for constant, name in SHADERS:
        code = words(name)
        lines += [f"/// `shaders/{name}`", f"pub comptime {constant}: Array[u32, {len(code)}] = ["]
        for at in range(0, len(code), 8):
            lines.append("    " + " ".join(f"0x{word:08x}," for word in code[at : at + 8]))
        lines += ["]", ""]
    (HERE.parent / "src/shaders.hype").write_text("\n".join(lines))


if __name__ == "__main__":
    main()
