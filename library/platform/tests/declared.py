#!/usr/bin/env python3
"""Holds what `hype.platform` declares to the headers of each system: on Linux and Windows by `layouts.py`, on macOS by `methods.py`.

    library/platform/tests/declared.py <hype> <folder>

It needs a C compiler, `cc`, or `clang` on Windows and macOS, and the headers of libwayland, of Windows, or of the SDK. Those of Vulkan it fetches.
"""

import pathlib
import sys

HERE = pathlib.Path(__file__).resolve().parent
sys.path.insert(0, str(HERE.parents[2] / "tests/peers"))

import peers

VULKAN = "https://github.com/KhronosGroup/Vulkan-Headers"
# v1.4.370
VULKAN_COMMIT = "ca4ece43971296ea761ab4d80425b2bdc142db71"


def main():
    given = peers.Arguments(__doc__).given()
    if sys.platform == "darwin":
        import methods

        methods.hold(given.folder)
        return
    import layouts

    vulkan = given.folder / f"fetched/vulkan-{VULKAN_COMMIT}"
    peers.fetch_commit(VULKAN, VULKAN_COMMIT, ["/include/"], vulkan)
    layouts.hold(given.hype, given.folder, vulkan / "include")


if __name__ == "__main__":
    main()
