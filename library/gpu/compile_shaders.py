#!/usr/bin/env python3
"""Compiles the shaders of a package to SPIR-V, those of its folder `shaders`, and writes them as `src/shaders.hype`.

    library/gpu/compile_shaders.py <package>
    hype fmt <package>

It needs `glslc`, of https://github.com/google/shaderc. The program needs neither: what is written here is committed.
"""

import struct
import subprocess
import sys
from pathlib import Path

STAGES = {".vert", ".frag", ".comp"}


def words(path):
    code = subprocess.run(
        ["glslc", "--target-env=vulkan1.4", "-O", "-o", "-", path], check=True, capture_output=True
    ).stdout
    return struct.unpack(f"<{len(code) // 4}I", code)


def main():
    package = Path(sys.argv[1])
    lines = ["//! The shaders in SPIR-V, written by `library/gpu/compile_shaders.py`: not to be changed by hand.", ""]
    for path in sorted(it for it in (package / "shaders").iterdir() if it.suffix in STAGES):
        code = words(path)
        constant = path.name.replace(".", "_").upper()
        lines += [f"/// `shaders/{path.name}`", f"pub comptime {constant}: Array[u32, {len(code)}] = ["]
        for at in range(0, len(code), 8):
            lines.append("    " + " ".join(f"0x{word:08x}," for word in code[at : at + 8]))
        lines += ["]", ""]
    (package / "src/shaders.hype").write_text("\n".join(lines))


if __name__ == "__main__":
    main()
