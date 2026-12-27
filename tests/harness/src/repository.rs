use std::fs;
use std::path::{Path, PathBuf};

/// The repository's root.
pub fn repository() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
}

/// Every Hype file of the repository but the ones of the editors' extensions, which are other
/// projects' examples, and this package's own, which its tests write: each a path from the root with `/` in it, in the order of the names.
pub fn hype_files() -> Vec<String> {
    let mut files = vec![String::from("workspace.hype")];
    for folder in ["compiler/hype", "examples", "library", "tests"] {
        hype_files_below(&repository(), folder, 0, &mut files);
    }
    files.sort_unstable();
    files
}

/// Whether the file at `path` of the repository is a package's or a workspace's manifest, by its name, or a
/// case of the suite of these.
pub fn is_manifest_path(path: &str) -> bool {
    let name = path.rsplit('/').next();
    matches!(name, Some("package.hype" | "workspace.hype"))
        || path.starts_with("tests/cases/manifest/")
}

fn hype_files_below(root: &Path, folder: &str, depth: u32, files: &mut Vec<String>) {
    /// Deeper than a package nests.
    const DEPTH_MAX: u32 = 8;
    assert!(depth <= DEPTH_MAX, "{folder} nests too deep");
    let is_package = root.join(folder).join("package.hype").exists();
    for entry in fs::read_dir(root.join(folder)).unwrap() {
        let entry = entry.unwrap();
        let path = format!("{folder}/{}", entry.file_name().to_str().unwrap());
        // What a package builds, and what its tests write as others read the files.
        let is_output = is_package && entry.file_name() == "build";
        if path == "tests/harness" || is_output {
            continue;
        }
        if entry.file_type().unwrap().is_dir() {
            hype_files_below(root, &path, depth + 1, files);
        } else if Path::new(&path).extension().is_some_and(|it| it == "hype") {
            files.push(path);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_a_package_builds_and_its_tests_write_is_no_code_of_the_repository() {
        let root = std::env::temp_dir().join(format!("hype-repository-{}", std::process::id()));
        let deep = "library/a/build/nested/1/2/3/4/5/6/7";
        for folder in ["library/a/src/build", deep, "tests/cases/build"] {
            fs::create_dir_all(root.join(folder)).unwrap();
        }
        for path in [
            "library/a/package.hype",
            "library/a/src/build/b.hype",
            "library/a/build/nested/package.hype",
            "tests/cases/build/case.hype",
            "tests/cases/build/case.out",
        ] {
            fs::write(root.join(path), "").unwrap();
        }
        let mut files = Vec::new();
        for folder in ["library", "tests"] {
            hype_files_below(&root, folder, 0, &mut files);
        }
        files.sort_unstable();
        fs::remove_dir_all(&root).unwrap();
        // The folders `build` that stand beside no manifest are a module's and a suite's.
        let expected = [
            "library/a/package.hype",
            "library/a/src/build/b.hype",
            "tests/cases/build/case.hype",
        ];
        assert_eq!(files, expected);
    }
}
