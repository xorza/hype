//! What a test copies of the repository into a folder of its own, beside the packages it writes.

use std::fs;
use std::path::{Path, PathBuf};

use harness::{hype_files, repository, tests_folder};

use crate::SCRATCH;
use crate::texts::{Text, facts, without_halves};

pub(crate) fn packages() -> PathBuf {
    tests_folder().join("packages")
}

/// Copies the repository's `library` beside the cases of `group`, which name a package of it
/// by the path `../library/<package>`.
pub(crate) fn library_beside(group: &str) {
    let library = SCRATCH.folder(&format!("{group}/library"), &[]);
    copy_tree(&repository().join("library"), &library, 0);
}

/// Removes from the folder `package`, and what is in it, the files that the bootstrap leaves out of a
/// package, each with the modules in its folder, and what it reads as blank: what is left is the same to
/// both compilers.
pub(crate) fn leave_out(package: &Path) {
    let mut paths = Vec::new();
    let mut folders = vec![package.to_path_buf()];
    while let Some(folder) = folders.pop() {
        for entry in fs::read_dir(folder).unwrap() {
            let path = entry.unwrap().path();
            if path.is_dir() {
                folders.push(path);
            } else if path.extension().is_some_and(|it| it == "hype") {
                paths.push(path);
            }
        }
    }
    let read = |path: &PathBuf| fs::read_to_string(path).unwrap();
    let written: Vec<String> = paths.iter().map(read).collect();
    let texts: Vec<Text<'_>> = written.iter().map(|text| Text::module(text)).collect();
    let known = without_halves(&texts);
    for ((path, written), known) in paths.iter().zip(&written).zip(&known) {
        if known != written {
            fs::write(path, known).unwrap();
        }
    }
    let texts: Vec<Text<'_>> = known.iter().map(|text| Text::module(text)).collect();
    for (path, facts) in paths.iter().zip(facts(&texts)) {
        // The folder of a file that is left out goes with it, and what was in it is gone.
        if facts.is_left_out && path.exists() {
            let below = path.with_extension("");
            if below.exists() {
                fs::remove_dir_all(below).unwrap();
            }
            fs::remove_file(path).unwrap();
        }
    }
}

/// Copies the package `name` of `tests/packages`, and the library, to where each lies in the repository, of
/// which `group` stands for the root. Returns the package's folder.
pub(crate) fn package_beside(group: &str, name: &str) -> PathBuf {
    let package = SCRATCH.folder(&format!("{group}/tests/packages/{name}"), &[]);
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
    for path in hype_files() {
        // The suites are no packages of it.
        let is_package = [
            "tests/crypto/",
            "tests/gpu/",
            "tests/http/",
            "tests/platform/",
            "tests/window/",
            "tests/terminal/",
            "tests/tls/",
        ]
        .iter()
        .any(|folder| path.starts_with(folder));
        if !path.starts_with("tests/") || is_package {
            let to = root.join(&path);
            fs::create_dir_all(to.parent().unwrap()).unwrap();
            fs::copy(repository().join(&path), to).unwrap();
        }
    }
    root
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

/// Takes out of the workspace the packages that the bootstrap is not held to, as the compiler does not use them.
pub(crate) fn leave_out_members(root: &Path) {
    let path = root.join("workspace.hype");
    let text = fs::read_to_string(&path).unwrap();
    let apart = [
        "library/crypto",
        "tests/crypto",
        "library/tls",
        "tests/tls",
        "library/http",
        "tests/http",
        "library/platform",
        "tests/platform",
        "library/window",
        "tests/window",
        "tests/terminal",
        "library/gpu",
        "tests/gpu",
        "library/linear",
        "examples/triangle",
        "examples/cube",
        "examples/server",
        "examples/pick",
        "examples/rerun",
    ];
    let of_both = |line: &&str| !apart.iter().any(|folder| line.contains(folder));
    let kept: Vec<&str> = text.lines().filter(of_both).collect();
    // Each package and its entry among the dependencies, two members of `tests/crypto`, three of `tests/tls`, two of `tests/http`, one
    // of `tests/platform`, one of `tests/window`, one of `tests/terminal`, one of `tests/gpu` and five
    // of `examples`.
    assert_eq!(text.lines().count() - kept.len(), 30);
    fs::write(path, kept.join("\n")).unwrap();
}
