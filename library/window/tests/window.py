#!/usr/bin/env python3
"""Holds `hype.window` to what a person does and sees, by `examples/triangle` and `events`: on Linux by `compositor.py`, on Windows by `desktop.py`,
on macOS by `mac_desktop.py`.

    library/window/tests/window.py <hype> <folder> [--without gpu,layers,pads,screen]

Without a GPU no triangle is drawn. Without a screen that is lit, macOS has a timer for the pace of one.
"""

import pathlib
import sys

HERE = pathlib.Path(__file__).resolve().parent
sys.path.insert(0, str(HERE.parents[2] / "tests/peers"))

import peers

if sys.platform == "win32":
    import desktop as system
elif sys.platform == "darwin":
    import mac_desktop as system
else:
    import compositor as system


def main():
    given = peers.Arguments(__doc__).given()
    events = peers.build(given.hype, HERE / "events", given.folder / "events")
    triangle = None
    more = {}
    if "gpu" not in given.without:
        triangle = peers.build(given.hype, HERE.parents[2] / "examples/triangle", given.folder / "triangle")
        if system.__name__ == "compositor":
            more["frames"] = peers.build(given.hype, HERE.parents[1] / "gpu/tests/frames", given.folder / "frames")
    system.play(events, triangle, given.folder, given.without, **more)


if __name__ == "__main__":
    main()
