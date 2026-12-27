"""Holds each struct that `hype.platform` declares to the headers of its library: its size, and where each field is.

`declared.py` runs it, on Linux and Windows.
"""

import os
import pathlib
import subprocess

import peers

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


def hold(hype, folder, vulkan):
    """`vulkan` is the folder of its headers."""
    program = peers.build(hype, HERE / "layouts", folder / "layouts")
    declared = subprocess.run([program], check=True, capture_output=True, text=True).stdout.splitlines()
    declared = [it for it in declared if it.rsplit(" ", 1)[0].partition(".")[2] not in OWN_FIELDS]
    # A list that lost its end, or was never there, would agree with anything.
    assert len(declared) > 500, len(declared)

    source = folder / "layouts.c"
    source.write_text(f"{COMMON}{WINDOWS if IS_WINDOWS else LINUX}\nint main(void) {{\n{''.join(map(asked, declared))}    return 0;\n}}\n")
    program = folder / "layouts-c.exe"
    subprocess.run(["clang" if IS_WINDOWS else "cc", f"-I{vulkan}", source, "-o", program], check=True)
    of_c = subprocess.run([program], check=True, capture_output=True, text=True).stdout.splitlines()

    wrong = [f"{ours}, and {theirs} by C" for ours, theirs in zip(declared, of_c, strict=True) if ours != theirs]
    assert not wrong, "\n".join(wrong)
    print(f"{len(declared)} sizes and places are C's")
