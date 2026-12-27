//! What a test copies of the repository into a folder of its own, beside the packages it writes.

use std::fs;
use std::path::{Path, PathBuf};

use harness::{cases_folder, hype_files, repository};

use crate::SCRATCH;

pub(crate) fn packages() -> PathBuf {
    cases_folder().join("packages")
}

/// Copies the repository's `library` beside the cases of `group`, which name a package of it
/// by the path `../library/<package>`.
pub(crate) fn library_beside(group: &str) {
    copy_library(&SCRATCH.folder(&format!("{group}/library"), &[]));
}

/// Copies to `to` what a build reads of each package of the repository's `library`: its manifest and its modules.
pub(crate) fn copy_library(to: &Path) {
    for entry in fs::read_dir(repository().join("library")).unwrap() {
        let entry = entry.unwrap();
        let (from, to) = (entry.path(), to.join(entry.file_name()));
        if from.join("package.hype").exists() {
            copy_tree(&from.join("src"), &to.join("src"), 0);
            fs::copy(from.join("package.hype"), to.join("package.hype")).unwrap();
        }
    }
}

/// Copies the package `name` of `tests/cases/packages`, and the library, to where each lies in the repository, of
/// which `group` stands for the root. Returns the package's folder.
pub(crate) fn package_beside(group: &str, name: &str) -> PathBuf {
    let package = SCRATCH.folder(&format!("{group}/tests/cases/packages/{name}"), &[]);
    copy_tree(&packages().join(name), &package, 0);
    library_beside(group);
    package
}

/// The package that starts itself, as [`package_beside`] has it.
pub(crate) fn children_beside(group: &str) -> PathBuf {
    let package = package_beside(group, "children");
    fs::create_dir_all(package.join("inside")).unwrap();
    package
}

/// Copies the repository's workspace to `group`: its file and its packages, each where the
/// repository has it. Returns the folder that holds them.
pub(crate) fn repository_beside(group: &str) -> PathBuf {
    let root = SCRATCH.folder(group, &[]);
    let workspace = fs::read_to_string(repository().join("workspace.hype")).unwrap();
    // The suites are no packages of it.
    let is_package = |path: &str| {
        let mut folders = workspace.lines().filter_map(package_folder);
        folders.any(|folder| {
            path.strip_prefix(folder)
                .is_some_and(|rest| rest.starts_with('/'))
        })
    };
    for path in hype_files() {
        if !path.starts_with("tests/") || is_package(&path) {
            let to = root.join(&path);
            fs::create_dir_all(to.parent().unwrap()).unwrap();
            fs::copy(repository().join(&path), to).unwrap();
        }
    }
    root
}

/// The folder that a line of the repository's `workspace.hype` names, as a member or a dependency.
fn package_folder(line: &str) -> Option<&str> {
    line.split('"').nth(1)
}

/// Copies the folder `from` to `to`, as deep as a package nests: `depth` folders down.
pub(crate) fn copy_tree(from: &Path, to: &Path, depth: u32) {
    const DEPTH_MAX: u32 = 8;
    assert!(depth <= DEPTH_MAX, "{} nests too deep", from.display());
    fs::create_dir_all(to).unwrap();
    for entry in fs::read_dir(from).unwrap() {
        let entry = entry.unwrap();
        let to = to.join(entry.file_name());
        if entry.file_type().unwrap().is_dir() {
            copy_tree(&entry.path(), &to, depth + 1);
        } else {
            fs::copy(entry.path(), to).unwrap();
        }
    }
}

/// Writes a workspace at `group/workspace`, with the library beside it: `app` and `tool` have a program, `lib` is what they share, and
/// `alone` is not listed.
pub(crate) fn workspace(group: &str) -> PathBuf {
    library_beside(group);
    SCRATCH.folder(
        &format!("{group}/workspace"),
        &[
            (
                "workspace.hype",
                b"members = [\"app\", \"libs/lib\", \"tool\"]\n\
                  allow_unsafe = [\"hype.std\"]\n\
                  dependencies = (std: (path: \"../library/std\"), lib: (path: \"libs/lib\"))\n",
            ),
            (
                "app/package.hype",
                b"name = \"mona.app\"\ndependencies = (std: workspace, lib: workspace)\n",
            ),
            (
                "app/src/main.hype",
                b"use lib.number.one\n\nfn main() -> u8 {\n    one()\n}\n\ntest \"runs\" { }\n",
            ),
            (
                "libs/lib/package.hype",
                b"name = \"mona.lib\"\ndependencies = (std: workspace)\n",
            ),
            (
                "libs/lib/src/number.hype",
                b"export fn one() -> u8 {\n    1\n}\n\ntest \"counts\" { }\n",
            ),
            (
                "tool/package.hype",
                b"name = \"mona.tool\"\ndependencies = (lib: workspace)\n",
            ),
            (
                "tool/src/main.hype",
                b"use lib.number.one\n\nfn main() -> u8 {\n    one() + 1\n}\n",
            ),
            ("alone/package.hype", b"name = \"mona.alone\"\n"),
            ("alone/src/main.hype", b"fn main() { }\n"),
        ],
    )
}

/// Writes a workspace at `group` of `std` and one program, `game`.
pub(crate) fn std_and_a_program(group: &str) -> PathBuf {
    let root = SCRATCH.folder(
        group,
        &[
            (
                "workspace.hype",
                b"members = [\"library/std\", \"game\"]\nallow_unsafe = [\"hype.std\"]\n",
            ),
            ("game/package.hype", b"name = \"mona.game\""),
            ("game/src/main.hype", b"fn main() { }"),
        ],
    );
    library_beside(group);
    root
}
