#!/usr/bin/env python3
"""Holds `hype.gpu` to what the GPU gives back: `numbers` computes, copies and draws, and says what it compared, which has to be `expected.txt`. What is a bug it has to refuse. Each test of `checked` has a shader that does what it may not, and is told of it as its own `expected.txt` says.

    library/gpu/tests/numbers.py <hype> <folder> [--without gpu,layers,rays]

The GPU has to have what only some have. The validation of Vulkan and of Metal is on, and prints what it finds among what the program says.
"""

import difflib
import os
import pathlib
import re
import shutil
import subprocess
import sys

# What the program is asked to do that is a bug, and what it then says.
WRONG = {
    "samples of numbers": "no texture in `R32Uint` has several samples, as `wrong` has",
    "a volume of depths": "no volume is in `Depth32`, as `wrong` is",
    "a blend of numbers": "nothing is blended in `R32Uint`, as by the pipeline `wrong`",
    "samples drawn as numbers": "nothing in `R32Uint` has several samples, as for the pipeline `wrong`",
    "too few colors": "the pipeline `wrong` has formats for a number of 2 colors, and its shader gives 1",
    "a color of other numbers": "the pipeline `wrong` draws to a picture in `R32Uint`, and its shader gives a color of other numbers",
    "colors in depths": "no pass has colors in `Depth32`, as the pipeline `wrong`",
    "a copy of samples": "`wrong` has several samples, which are not copied: a pass gives their means",
    "means of wide floats": "there are no means of samples in `R32Float`",
    "a cube as a flat one": "the texture `wrong` is `Cube`, which `as_2d` does not give",
    "numbers as floats": "the texture `wrong` is in `R32Uint`, which a shader has no `f32` of",
    "depths as colors": "the texture `wrong` is of depths: `as_depth_2d` gives it, not `as_2d`",
    "colors as depths": "the texture `wrong` is in `Rgba8`, and no depths as `as_depth_2d` has",
    "an image that nobody writes": "the texture `wrong` is not written to, as its options do not say so",
    "elsewhere: a buffer": "what is given is of another device: checked",
    "elsewhere: a texture": "what is given is of another device: wrong",
    "elsewhere: a pipeline": "what is given is of another device: wrong",
    "elsewhere: a compute pipeline": "what is given is of another device: a compute pipeline",
    "elsewhere: a picture": "what is given is of another device: a picture that a pass draws to",
    "half a number": "a picture in `R32Uint` is cleared to 0.5",
}

HERE = pathlib.Path(__file__).resolve().parent
sys.path.insert(0, str(HERE.parents[2] / "tests/peers"))

import peers


def run(*command, **environment):
    return subprocess.run(command, env=os.environ | environment, capture_output=True, encoding="utf-8", errors="replace")


def finds_no_device(program):
    """The loader of Linux takes the drivers that a variable names, and the one of Windows not always."""
    if not sys.platform.startswith("linux"):
        return True
    ran = run(program, VK_DRIVER_FILES="/none")
    if ran.returncode != 0 and "no GPU of this machine has all that is needed" in ran.stderr:
        return True
    print(f"with no driver it ended with {ran.returncode}, and says:\n{ran.stderr}")
    return False


def has_room_again(program):
    """With no validation, which takes a minute for so many textures."""
    ran = run(program, "--fills-table")
    if ran.returncode != 0:
        print(f"with a full table it ended with {ran.returncode}, and says:\n{ran.stderr}")
    return ran.returncode == 0


def is_told(program, wrong, says):
    ran = run(program, "--wrong", wrong)
    if ran.returncode != 0 and says in ran.stderr:
        return True
    print(f"{wrong}: it ended with {ran.returncode}, and says:\n{ran.stderr}")
    return False


def holds(name, command, expected, environment, status):
    """Whether the command ends with `status` and says what is expected."""
    ran = subprocess.run(command, env=environment, stdout=subprocess.PIPE, stderr=subprocess.STDOUT, encoding="utf-8", errors="replace")
    # Metal says by itself that its layer is on.
    said = [line for line in ran.stdout.splitlines() if not line.endswith(" Metal API Validation Enabled")]
    # The line of the library that panics for a shader is of no account.
    said = [re.sub(r"hype\.gpu/src/checks\.hype:\d+:\d+", "hype.gpu", line) for line in said]
    print("\n".join(difflib.unified_diff(expected, said, "expected.txt", "what it says", lineterm="") if said != expected else said))
    if ran.returncode != status:
        print(f"{name}: it ended with {ran.returncode}")
    return ran.returncode == status and said == expected


def copied(folder):
    """The package `checked` in `folder`: it is no member of the workspace, as its tests fail, so it would be built beside its sources."""
    shutil.rmtree(folder, ignore_errors=True)
    shutil.copytree(HERE / "checked", folder)
    manifest = folder / "package.hon"
    whole = lambda path: f'"{(HERE / "checked" / path[1]).resolve().as_posix()}"'
    manifest.write_text(re.sub(r'"(\.\./[^"]*)"', whole, manifest.read_text()))
    return folder


def main():
    given = peers.Arguments(__doc__).given()
    if "gpu" in given.without:
        print("nothing is asked of a GPU, as there is none")
        return 0
    program = peers.build(given.hype, HERE / "numbers", given.folder / "numbers")
    expected = (HERE / "numbers/expected.txt").read_text().splitlines()
    command = [program, "--whole"]
    if "rays" in given.without:
        command.append("--no-rays")
        expected.remove("rays: ok")
    environment = dict(os.environ)
    if "layers" not in given.without:
        environment |= {
            "VK_INSTANCE_LAYERS": "VK_LAYER_KHRONOS_validation",
            "VK_VALIDATION_VALIDATE_SYNC": "1",
            "MTL_DEBUG_LAYER": "1",
        }
    is_right = holds("numbers", command, expected, environment, 0)
    checked = (HERE / "checked/expected.txt").read_text().splitlines()
    is_checked = holds("checked", [given.hype, "test", copied(given.folder / "checked")], checked, environment, 1)
    are_told = [is_told(program, wrong, says) for wrong, says in WRONG.items()]
    return 0 if is_right and is_checked and all(are_told) and has_room_again(program) and finds_no_device(program) else 1


if __name__ == "__main__":
    sys.exit(main())
