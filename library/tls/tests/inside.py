"""Builds a program out of the package itself and a `main` beside its modules, for a test of what no program sees."""

import pathlib
import shutil

HERE = pathlib.Path(__file__).resolve().parent
LIBRARY = HERE.parents[1]


def package_with(modules, folder):
    """A package in `folder` that has the source of `hype.tls` and the files `modules`, one of which is `main.hype`."""
    shutil.rmtree(folder, ignore_errors=True)
    shutil.copytree(LIBRARY / "tls/src", folder / "src")
    for module in modules:
        shutil.copy(module, folder / "src")
    manifest = (HERE / "inside/package.hype").read_text()
    (folder / "package.hype").write_text(manifest.replace("{repo}", LIBRARY.parent.as_posix()))
    return folder
