//! Puts the text of `library/core` into the compiler, as a list of its files.

use std::env;
use std::fmt::Write as _;
use std::fs;
use std::path::{Path, PathBuf};

/// Deeper than the package nests.
const DEPTH_MAX: u32 = 4;

fn main() {
    let core = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../../library/core");
    println!("cargo::rerun-if-changed={}", core.display());
    let mut modules = Vec::new();
    modules_below(&core, "src", 0, &mut modules);
    modules.sort_unstable();
    let mut list = String::from("const CORE_FILES: &[(&str, &str)] = &[\n");
    for path in [String::from("package.hype")].iter().chain(&modules) {
        let file = core.join(path);
        let file = file.to_str().unwrap();
        writeln!(list, "    ({path:?}, include_str!({file:?})),").unwrap();
    }
    list.push_str("];\n");
    let out = PathBuf::from(env::var_os("OUT_DIR").unwrap());
    fs::write(out.join("core_files.rs"), list).unwrap();
}

/// Appends the path of each module below `folder`, from the package's own, with `/` in it.
fn modules_below(core: &Path, folder: &str, depth: u32, modules: &mut Vec<String>) {
    assert!(depth <= DEPTH_MAX, "{folder} nests too deep");
    for entry in fs::read_dir(core.join(folder)).unwrap() {
        let entry = entry.unwrap();
        let path = format!("{folder}/{}", entry.file_name().to_str().unwrap());
        if entry.file_type().unwrap().is_dir() {
            modules_below(core, &path, depth + 1, modules);
        } else if Path::new(&path).extension().is_some_and(|it| it == "hype") {
            modules.push(path);
        }
    }
}
