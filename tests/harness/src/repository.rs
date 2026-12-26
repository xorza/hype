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
    matches!(name, Some("package.hype" | "workspace.hype")) || path.starts_with("tests/manifest/")
}

fn hype_files_below(root: &Path, folder: &str, depth: u32, files: &mut Vec<String>) {
    /// Deeper than a package nests.
    const DEPTH_MAX: u32 = 8;
    assert!(depth <= DEPTH_MAX, "{folder} nests too deep");
    for entry in fs::read_dir(root.join(folder)).unwrap() {
        let entry = entry.unwrap();
        let path = format!("{folder}/{}", entry.file_name().to_str().unwrap());
        if path == "tests/harness" {
            continue;
        }
        if entry.file_type().unwrap().is_dir() {
            hype_files_below(root, &path, depth + 1, files);
        } else if Path::new(&path).extension().is_some_and(|it| it == "hype") {
            files.push(path);
        }
    }
}
