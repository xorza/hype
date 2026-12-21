//! The workspace builds from its own code alone (`AGENTS.md`, "No dependencies").

use std::collections::BTreeSet;
use std::fs;
use std::path::Path;

/// Every package `Cargo.lock` resolves is a folder of `crates/`, so a dependency from crates.io, a
/// git repository or a path outside the workspace fails here, dev and build dependencies included.
#[test]
fn lockfile_holds_only_workspace_crates() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR"))
        .ancestors()
        .nth(2)
        .unwrap();
    let lock = fs::read_to_string(root.join("Cargo.lock")).unwrap();
    let locked: BTreeSet<&str> = lock
        .lines()
        .filter_map(|line| line.strip_prefix("name = \""))
        .map(|rest| rest.strip_suffix('"').unwrap())
        .collect();
    let folders: BTreeSet<String> = fs::read_dir(root.join("crates"))
        .unwrap()
        .map(Result::unwrap)
        .filter(|entry| entry.file_type().unwrap().is_dir())
        .map(|entry| entry.file_name().into_string().unwrap())
        .collect();
    assert_eq!(locked, folders.iter().map(String::as_str).collect());
}
