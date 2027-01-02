use std::fs;
use std::path::{MAIN_SEPARATOR_STR, Path, PathBuf};
use std::sync::LazyLock;

/// What a manifest of a case has for the repository's root.
pub(crate) const ROOT_MARK: &str = "{repo}";

/// With `/` in it also on Windows, as a `\` in a string of Hype starts an escape.
static ROOT: LazyLock<String> = LazyLock::new(|| {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).ancestors().nth(2);
    let root = root.unwrap().to_str().unwrap();
    root.replace(MAIN_SEPARATOR_STR, "/")
});

/// The repository's root.
pub fn repository() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
}

/// The text of a manifest as a compiler reads it, with the root's path for each `{repo}`.
pub fn with_root(manifest: &str) -> String {
    manifest.replace(ROOT_MARK, &ROOT)
}

/// What a compiler said, with `{repo}` for the root's path, as an expectation has it on every machine.
pub fn without_root(said: &str) -> String {
    said.replace(&*ROOT, ROOT_MARK)
}

/// Every file of the repository in Hype, or in the format of its values, but the ones of the editors' extensions, which are other
/// projects' examples, and this package's own, which its tests write: each a path from the root with `/` in it, in the order of the names.
pub fn hype_files() -> Vec<String> {
    let mut files = vec![String::from("workspace.hon")];
    for folder in ["compiler/hype", "examples", "library", "tests"] {
        hype_files_below(&repository(), folder, 0, &mut files);
    }
    files.sort_unstable();
    files
}

/// Whether the file at `path` holds a value, as a manifest does, and not a module.
pub fn is_hon_path(path: &str) -> bool {
    Path::new(path).extension().is_some_and(|it| it == "hon")
}

/// Whether the file at `path`, of a case or of a package, is one that the package may embed, whatever it is made of.
pub(crate) fn is_asset_path(path: &str) -> bool {
    path.starts_with("assets/") || path.contains("/assets/")
}

fn hype_files_below(root: &Path, folder: &str, depth: u32, files: &mut Vec<String>) {
    /// Deeper than a package nests.
    const DEPTH_MAX: u32 = 8;
    assert!(depth <= DEPTH_MAX, "{folder} nests too deep");
    let is_package = root.join(folder).join("package.hon").exists();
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
        } else if Path::new(&path)
            .extension()
            .is_some_and(|it| it == "hype" || it == "hon")
        {
            files.push(path);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::remove_folder;

    #[test]
    fn a_case_names_the_repository_by_a_mark() {
        let case = "Package(dependencies: (tls: Path(\"{repo}/library/tls\"), b: Path(\"../b\")))";
        let written = with_root(case);
        let root = written
            .strip_prefix("Package(dependencies: (tls: Path(\"")
            .unwrap();
        let (root, rest) = root.split_once("/library/tls\"").unwrap();
        assert_eq!(rest, "), b: Path(\"../b\")))");
        assert!(!root.contains('\\'), "{root}");
        assert_eq!(
            Path::new(root).canonicalize().unwrap(),
            repository().canonicalize().unwrap()
        );
        assert_eq!(without_root(&written), case);
    }

    #[test]
    fn what_a_package_builds_and_its_tests_write_is_no_code_of_the_repository() {
        let root = std::env::temp_dir().join(format!("hype-repository-{}", std::process::id()));
        let deep = "library/a/build/nested/1/2/3/4/5/6/7";
        for folder in ["library/a/src/build", deep, "tests/cases/build"] {
            fs::create_dir_all(root.join(folder)).unwrap();
        }
        for path in [
            "library/a/package.hon",
            "library/a/src/build/b.hype",
            "library/a/build/nested/package.hon",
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
        remove_folder(&root);
        // The folders `build` that stand beside no manifest are a module's and a suite's.
        let expected = [
            "library/a/package.hon",
            "library/a/src/build/b.hype",
            "tests/cases/build/case.hype",
        ];
        assert_eq!(files, expected);
    }
}
