#!/usr/bin/env python3
"""Holds each struct that `hype.platform` declares to the headers of its library: its size, and where each field is.

    tests/platform/layouts.py <hype> <folder> [--include <folder>]...

`<hype>` is the compiler and `<folder>` where what is built is kept. It needs a C compiler, and the headers of Vulkan 1.4 and of libwayland, in the
system's own folders or in those of `--include`.
"""

import argparse
import pathlib
import subprocess

HERE = pathlib.Path(__file__).resolve().parent

HEADERS = """
#include <stddef.h>
#include <stdio.h>
#define VK_USE_PLATFORM_WAYLAND_KHR
#include <vulkan/vulkan.h>
// What Vulkan's own header for Windows names of `windows.h`, which is on no other system.
typedef void *HINSTANCE, *HWND, *HMONITOR, *HANDLE;
typedef const unsigned short *LPCWSTR;
typedef unsigned long DWORD;
typedef struct SECURITY_ATTRIBUTES SECURITY_ATTRIBUTES;
#include <vulkan/vulkan_win32.h>
#include <wayland-util.h>
"""

# The fields that are of the declarations alone: C has a handle as a pointer, and a union has no name for its words.
OWN_FIELDS = {"handle", "word", "words"}
# C names these by their kind alone.
KINDS = {"wl_argument": "union wl_argument", "wl_array": "struct wl_array", "wl_interface": "struct wl_interface", "wl_message": "struct wl_message"}


def asked(line):
    """What C is asked for a line of the program, `VkOffset2D 8` or `VkOffset2D.y 4`."""
    place = line.rsplit(" ", 1)[0]
    name, _, field = place.partition(".")
    kind = KINDS.get(name, name)
    value = f"offsetof({kind}, {field})" if field else f"sizeof({kind})"
    return f'    printf("{place} %zu\\n", {value});\n'


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument("hype", type=pathlib.Path)
    parser.add_argument("folder", type=pathlib.Path)
    parser.add_argument("--include", action="append", default=[])
    options = parser.parse_args()
    options.folder.mkdir(parents=True, exist_ok=True)

    program = options.folder / "layouts"
    subprocess.run([options.hype.resolve(), "build", HERE / "layouts", "--output", program], check=True)
    declared = subprocess.run([program.resolve()], check=True, capture_output=True, text=True).stdout.splitlines()
    declared = [it for it in declared if it.rsplit(" ", 1)[0].partition(".")[2] not in OWN_FIELDS]
    # A list that lost its end, or was never there, would agree with anything.
    assert len(declared) > 500, len(declared)

    source = options.folder / "layouts.c"
    source.write_text(f"{HEADERS}\nint main(void) {{\n{''.join(map(asked, declared))}    return 0;\n}}\n")
    includes = [f"-I{it}" for it in options.include]
    subprocess.run(["cc", *includes, source, "-o", options.folder / "layouts-c"], check=True)
    of_c = subprocess.run([(options.folder / "layouts-c").resolve()], check=True, capture_output=True, text=True).stdout.splitlines()

    wrong = [f"{ours}, and {theirs} by C" for ours, theirs in zip(declared, of_c, strict=True) if ours != theirs]
    assert not wrong, "\n".join(wrong)
    print(f"{len(declared)} sizes and places are C's")


main()
