//! What a test copies of the repository into a folder of its own, beside the packages it writes.

use std::collections::BTreeSet;
use std::fs;
use std::path::{Path, PathBuf};

use harness::{cases_folder, hype_files, remove_folder, repository, with_root};

use crate::SCRATCH;
use crate::compiler::files_below;

pub(crate) fn packages() -> PathBuf {
    cases_folder().join("packages")
}

/// Copies to `to` what a build reads of each package of the repository's `library`: its manifest and its modules.
pub(crate) fn copy_library(to: &Path) {
    for entry in fs::read_dir(repository().join("library")).unwrap() {
        let entry = entry.unwrap();
        if entry.path().join("package.hon").exists() {
            copy_package(&entry.path(), &to.join(entry.file_name()));
        }
    }
}

pub(crate) fn copy_package(from: &Path, to: &Path) {
    copy_tree(&from.join("src"), &to.join("src"), 0);
    fs::copy(from.join("package.hon"), to.join("package.hon")).unwrap();
}

/// Copies the package `name` of `tests/cases/packages` to `group`. Returns its folder.
pub(crate) fn package_beside(group: &str, name: &str) -> PathBuf {
    let package = SCRATCH.folder(&format!("{group}/{name}"), &[]);
    copy_tree(&packages().join(name), &package, 0);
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
    bring_up_to_date(&root, &repository(), &workspace_files());
    root
}

/// The file of the repository's workspace and those of its packages, by their paths from the root.
pub(crate) fn workspace_files() -> BTreeSet<String> {
    let workspace = fs::read_to_string(repository().join("workspace.hon")).unwrap();
    // The suites are no packages of it.
    let is_package = |path: &str| {
        let mut folders = workspace.lines().filter_map(package_folder);
        folders.any(|folder| {
            path.strip_prefix(folder)
                .is_some_and(|rest| rest.starts_with('/'))
        })
    };
    let files = hype_files().into_iter();
    files
        .filter(|path| !path.starts_with("tests/") || is_package(path))
        .collect()
}

/// Makes `root`, a workspace or an empty folder, have the `files` of `from` and no other, but for what was built: the `build/` of
/// the workspace and of each package that is among them. A file that is the same is not written.
pub(crate) fn bring_up_to_date(root: &Path, from: &Path, files: &BTreeSet<String>) {
    let parent = |path: &str| String::from(path.rsplit_once('/').map_or("", |(folder, _)| folder));
    let mut folders = BTreeSet::from([String::new()]);
    for file in files {
        let mut folder = parent(file);
        while folders.insert(folder.clone()) {
            folder = parent(&folder);
        }
    }
    for folder in &folders {
        let Ok(entries) = fs::read_dir(root.join(folder)) else {
            continue;
        };
        let is_package = folder.is_empty() || files.contains(&format!("{folder}/package.hon"));
        for entry in entries {
            let entry = entry.unwrap();
            let name = entry.file_name().into_string().unwrap();
            let path = [folder, &name].into_iter().filter(|it| !it.is_empty());
            let path = path.map(String::as_str).collect::<Vec<_>>().join("/");
            let is_folder = entry.file_type().unwrap().is_dir();
            if is_folder {
                let is_output = is_package && name == "build";
                if !folders.contains(&path) && !is_output {
                    remove_folder(&entry.path());
                }
            } else if !files.contains(&path) {
                fs::remove_file(entry.path()).unwrap();
            }
        }
    }
    for folder in &folders {
        fs::create_dir_all(root.join(folder)).unwrap();
    }
    for file in files {
        let bytes = fs::read(from.join(file)).unwrap();
        let to = root.join(file);
        if fs::read(&to).ok().as_ref() != Some(&bytes) {
            fs::write(to, bytes).unwrap();
        }
    }
}

/// The folder that a line of the repository's `workspace.hon` names, as a member or a dependency.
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

/// Writes a workspace at `group/workspace`: `app` and `tool` have a program, `lib` is what they share, and
/// `alone` is not listed.
pub(crate) fn workspace(group: &str) -> PathBuf {
    SCRATCH.folder(
        &format!("{group}/workspace"),
        &[
            (
                "workspace.hon",
                with_root(
                    "Workspace(members: (app: \"app\", lib: \"libs/lib\", tool: \"tool\"))\n",
                )
                .as_bytes(),
            ),
            (
                "app/package.hon",
                b"Package(name: \"mona.app\", dependencies: (lib: Workspace))\n",
            ),
            (
                "app/src/main.hype",
                b"use lib.number.one\n\nfn main() -> u8 {\n    one()\n}\n\ntest \"runs\" fn() { }\n",
            ),
            ("libs/lib/package.hon", b"Package(name: \"mona.lib\")\n"),
            (
                "libs/lib/src/number.hype",
                b"export fn one() -> u8 {\n    1\n}\n\ntest \"counts\" fn() { }\n",
            ),
            (
                "tool/package.hon",
                b"Package(name: \"mona.tool\", dependencies: (lib: Workspace))\n",
            ),
            (
                "tool/src/main.hype",
                b"use lib.number.one\n\nfn main() -> u8 {\n    one() + 1\n}\n",
            ),
            ("alone/package.hon", b"Package(name: \"mona.alone\")\n"),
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
                "workspace.hon",
                b"Workspace(members: (std: \"library/std\", game: \"game\"))\n",
            ),
            ("game/package.hon", b"Package(name: \"mona.game\")"),
            ("game/src/main.hype", b"fn main() { }"),
        ],
    );
    copy_package(&repository().join("library/std"), &root.join("library/std"));
    root
}

#[test]
fn a_copy_is_brought_up_to_date_and_keeps_what_was_built_of_its_packages() {
    let files: [(&str, &[u8]); 8] = [
        ("workspace.hon", b"w"),
        ("a/package.hon", b"a"),
        ("a/src/main.hype", b"1"),
        ("a/src/build/b.hype", b"1"),
        ("a/src/file", b"f"),
        ("a/src/folder/c.hype", b"c"),
        ("gone/package.hon", b"g"),
        ("gone/src/main.hype", b"1"),
    ];
    let from = SCRATCH.folder("up_to_date/from", &files);
    let root = SCRATCH.folder("up_to_date/to", &[]);
    let mut names: BTreeSet<String> = files.map(|(path, _)| String::from(path)).into();
    bring_up_to_date(&root, &from, &names);
    let below = |folder: &Path| -> Vec<(String, Vec<u8>)> {
        let files = files_below(folder).into_iter();
        let files = files.map(|(path, bytes)| (path.to_str().unwrap().replace('\\', "/"), bytes));
        files.collect()
    };
    assert_eq!(below(&root), below(&from));

    for path in [
        "build/w",
        "a/build/deep/a",
        "a/src/build/old",
        "gone/build/g",
    ] {
        let path = root.join(path);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, "built").unwrap();
    }
    let same = root.join("a/package.hon");
    let written = || fs::metadata(&same).unwrap().modified().unwrap();
    let first = written();
    fs::write(from.join("a/src/main.hype"), "2").unwrap();
    fs::write(from.join("a/src/more.hype"), "3").unwrap();
    // A folder where a file was, and a file where a folder was.
    fs::rename(from.join("a/src/file"), from.join("a/src/held")).unwrap();
    fs::rename(from.join("a/src/folder"), from.join("a/src/file")).unwrap();
    fs::rename(from.join("a/src/held"), from.join("a/src/folder")).unwrap();
    let left = ["a/src/build/b.hype", "a/src/file", "a/src/folder/c.hype"];
    names.retain(|path| !path.starts_with("gone/") && !left.contains(&path.as_str()));
    names.extend(["a/src/more.hype", "a/src/file/c.hype", "a/src/folder"].map(String::from));
    bring_up_to_date(&root, &from, &names);
    let expected: [(&str, &[u8]); 8] = [
        ("a/build/deep/a", b"built"),
        ("a/package.hon", b"a"),
        ("a/src/file/c.hype", b"c"),
        ("a/src/folder", b"f"),
        ("a/src/main.hype", b"2"),
        ("a/src/more.hype", b"3"),
        ("build/w", b"built"),
        ("workspace.hon", b"w"),
    ];
    assert_eq!(
        below(&root),
        expected.map(|(path, bytes)| (String::from(path), bytes.to_vec()))
    );
    assert!(!root.join("gone").exists());
    assert_eq!(written(), first);
}
