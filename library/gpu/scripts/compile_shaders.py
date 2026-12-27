#!/usr/bin/env python3
"""Writes the shaders of a package, those of its folder `shaders`, as `src/shaders.hype`, a `ShaderForms` each.

    library/gpu/scripts/compile_shaders.py <package>
    hype fmt <package>

Each is GLSL, `rect.vert`, which is compiled to SPIR-V, and the same in Metal's language beside it, `rect.vert.metal`, which is kept as
text. It needs `glslc`, of https://github.com/google/shaderc. The program needs neither: what is written here is committed.
"""

import struct
import subprocess
import sys
from pathlib import Path

# Whether one runs in groups.
STAGES = {".vert": False, ".frag": False, ".comp": True, ".mesh": True, ".task": True}

HEADER_LEN = 5
OP_EXECUTION_MODE = 16
OP_EXECUTION_MODE_ID = 331
OP_CONSTANT = 43
MODE_LOCAL_SIZE = 17
MODE_LOCAL_SIZE_ID = 38


def words(path):
    code = subprocess.run(
        ["glslc", "--target-env=vulkan1.4", "-O", "-o", "-", path], check=True, capture_output=True
    ).stdout
    return struct.unpack(f"<{len(code) // 4}I", code)


def group(code):
    """How large a group of a shader is, which it says itself, by numbers or by the names of constants."""
    constants, names = {}, None
    at = HEADER_LEN
    while at < len(code):
        length, instruction = code[at] >> 16, code[at] & 0xFFFF
        if instruction == OP_EXECUTION_MODE and code[at + 2] == MODE_LOCAL_SIZE:
            return code[at + 3 : at + 6]
        if instruction == OP_EXECUTION_MODE_ID and code[at + 2] == MODE_LOCAL_SIZE_ID:
            names = code[at + 3 : at + 6]
        if instruction == OP_CONSTANT:
            constants[code[at + 2]] = code[at + 3]
        at += length
    if names is None:
        raise SystemExit("a shader that runs in groups does not say how large they are")
    return [constants[name] for name in names]


def text(path):
    """A literal of several lines."""
    lines = path.read_text().replace("\\", "\\\\").replace('"', '\\"').replace("$", "\\$").rstrip("\n").split("\n")
    return ['    metal: "'] + [("        " + line).rstrip() for line in lines] + ['    ",']


def main():
    package = Path(sys.argv[1])
    lines = [
        "//! The shaders in what each system takes, written by `library/gpu/scripts/compile_shaders.py`: not to be changed by hand.",
        "",
        "use gpu.shader.ShaderForms",
        "",
    ]
    for path in sorted(it for it in (package / "shaders").iterdir() if it.suffix in STAGES):
        code = words(path)
        constant = path.name.replace(".", "_").upper()
        lines += [f"/// `shaders/{path.name}`", f"pub comptime {constant}: ShaderForms = ShaderForms(", "    spirv: &["]
        for at in range(0, len(code), 8):
            lines.append("        " + " ".join(f"0x{word:08x}," for word in code[at : at + 8]))
        lines += ["    ],"] + text(path.with_name(path.name + ".metal"))
        if STAGES[path.suffix]:
            lines.append(f"    group: [{', '.join(map(str, group(code)))}],")
        lines += [")", ""]
    (package / "src/shaders.hype").write_text("\n".join(lines))


if __name__ == "__main__":
    main()
