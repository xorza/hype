#!/usr/bin/env python3
"""Holds each struct that `hype.platform` declares to the headers of its library: its size, and where each field is.

    library/platform/tests/layouts.py <hype> <folder> [--cc <compiler>] [--include <folder>]...

`<hype>` is the compiler and `<folder>` where what is built is kept. It needs a C compiler, `cc` or on Windows `clang`, or the one of `--cc`, and the headers of
Vulkan 1.4 and of libwayland or Windows, in the system's own folders or in those of `--include`.
"""

import argparse
import os
import pathlib
import subprocess

IS_WINDOWS = os.name == "nt"
HERE = pathlib.Path(__file__).resolve().parent

COMMON = """
#include <stddef.h>
#include <stdio.h>
"""
LINUX = """
#define VK_USE_PLATFORM_WAYLAND_KHR
#include <vulkan/vulkan.h>
// What Vulkan's own header for Windows names of `windows.h`, which is on no other system.
typedef void *HINSTANCE, *HWND, *HMONITOR, *HANDLE;
typedef const unsigned short *LPCWSTR;
typedef unsigned long DWORD;
typedef struct SECURITY_ATTRIBUTES SECURITY_ATTRIBUTES;
#include <vulkan/vulkan_win32.h>
#include <dirent.h>
#include <linux/input.h>
#include <sys/inotify.h>
#include <sys/un.h>
#include <wayland-util.h>
"""
WINDOWS = """
#define UNICODE
#include <windows.h>
#include <dwmapi.h>
#include <imm.h>
#include <ole2.h>
#include <shobjidl.h>
#define VK_USE_PLATFORM_WIN32_KHR
#include <vulkan/vulkan.h>
// Which includes nothing of libwayland.
#include <vulkan/vulkan_wayland.h>
"""

# The fields that are of the declarations alone: C has a handle as a pointer, a union has no name for its words, and what is `unused` is of
# several fields.
OWN_FIELDS = {"handle", "word", "words", "unused"}
# A struct within one, whose fields the declarations have as their own.
WITHIN = {"source_": "sourceInfo.", "target_refreshRate_": "targetInfo.refreshRate.", "target_": "targetInfo.", "tv_": "time.tv_"}
# C names these by their kind alone.
KINDS = {"wl_argument": "union wl_argument", "wl_array": "struct wl_array", "wl_interface": "struct wl_interface", "wl_message": "struct wl_message", "input_event": "struct input_event", "input_id": "struct input_id",
         "input_absinfo": "struct input_absinfo", "inotify_event": "struct inotify_event", "dirent": "struct dirent",
         "sockaddr_un": "struct sockaddr_un"}


def asked(line):
    """What C is asked for a line of the program, `VkOffset2D 8` or `VkOffset2D.y 4`."""
    place = line.rsplit(" ", 1)[0]
    name, _, field = place.partition(".")
    kind = KINDS.get(name, name)
    for ours, theirs in WITHIN.items():
        if field.startswith(ours):
            field = theirs + field.removeprefix(ours)
    value = f"offsetof({kind}, {field})" if field else f"sizeof({kind})"
    return f'    printf("{place} %zu\\n", {value});\n'


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument("hype", type=pathlib.Path)
    parser.add_argument("folder", type=pathlib.Path)
    parser.add_argument("--cc", default="clang" if IS_WINDOWS else "cc")
    parser.add_argument("--include", action="append", default=[])
    options = parser.parse_args()
    options.folder.mkdir(parents=True, exist_ok=True)

    program = options.folder / "layouts.exe"
    subprocess.run([options.hype.resolve(), "build", HERE / "layouts", "--output", program], check=True)
    declared = subprocess.run([program.resolve()], check=True, capture_output=True, text=True).stdout.splitlines()
    declared = [it for it in declared if it.rsplit(" ", 1)[0].partition(".")[2] not in OWN_FIELDS]
    # A list that lost its end, or was never there, would agree with anything.
    assert len(declared) > 500, len(declared)

    source = options.folder / "layouts.c"
    source.write_text(f"{COMMON}{WINDOWS if IS_WINDOWS else LINUX}\nint main(void) {{\n{''.join(map(asked, declared))}    return 0;\n}}\n")
    includes = [f"-I{it}" for it in options.include]
    program = options.folder / "layouts-c.exe"
    subprocess.run([options.cc, *includes, source, "-o", program], check=True)
    of_c = subprocess.run([program.resolve()], check=True, capture_output=True, text=True).stdout.splitlines()

    wrong = [f"{ours}, and {theirs} by C" for ours, theirs in zip(declared, of_c, strict=True) if ours != theirs]
    assert not wrong, "\n".join(wrong)
    print(f"{len(declared)} sizes and places are C's")


main()
