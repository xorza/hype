#!/usr/bin/env python3
"""Holds `hype.gpu` to what the GPU gives back: `numbers` computes, copies and draws, and says what it compared, which has to be `expected.txt`.

    library/gpu/tests/numbers.py <hype> <folder> [--without gpu,layers,rays]

The GPU has to have what only some have. The validation of Vulkan and of Metal is on, and prints what it finds among what the program says.
"""

import difflib
import os
import pathlib
import subprocess
import sys

HERE = pathlib.Path(__file__).resolve().parent
sys.path.insert(0, str(HERE.parents[2] / "tests/peers"))

import peers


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
    ran = subprocess.run(command, env=environment, stdout=subprocess.PIPE, stderr=subprocess.STDOUT, encoding="utf-8", errors="replace")
    # Metal says by itself that its layer is on.
    said = [line for line in ran.stdout.splitlines() if not line.endswith(" Metal API Validation Enabled")]
    print("\n".join(difflib.unified_diff(expected, said, "expected.txt", "what it says", lineterm="") if said != expected else said))
    if ran.returncode != 0:
        print(f"it ended with {ran.returncode}")
    return 1 if ran.returncode != 0 or said != expected else 0


if __name__ == "__main__":
    sys.exit(main())
