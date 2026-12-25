"""Builds a program out of the package itself and a `main` beside its modules, for a test of what no program sees."""

import pathlib
import shutil
import subprocess

LIBRARY = pathlib.Path(__file__).resolve().parent.parent.parent / "library"


def package_with(modules, folder):
    """A package in `folder` that has the source of `hype.tls` and the files `modules`, one of which is `main.hype`."""
    shutil.rmtree(folder, ignore_errors=True)
    shutil.copytree(LIBRARY / "tls/src", folder / "src")
    for module in modules:
        shutil.copy(module, folder / "src")
    # The part that calls the system has `unsafe` code, which the package that is built may have.
    (folder / "package.hype").write_text(
        f'name = "tests.{folder.name}"\n'
        "unsafe = true\n"
        'allow_unsafe = ["hype.std"]\n'
        'allow_effects = (Random: ["hype.crypto"])\n'
        f'dependencies = (std: (path: "{LIBRARY}/std"), crypto: (path: "{LIBRARY}/crypto"))\n'
    )
    return folder


def build(hype, package, output):
    subprocess.run([hype, "build", package, "--output", output], check=True)
