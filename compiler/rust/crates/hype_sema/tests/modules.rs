//! The order of the crate's modules, which `lib.rs` states, held to the code.

use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::{Path, PathBuf};

/// Each module of the crate's root with the ones its files name, in the order of `lib.rs`.
const USES: [(&str, &[&str]); 8] = [
    ("value", &[]),
    ("program", &["check", "machine", "mir", "resolve", "value"]),
    ("hir", &["program", "value"]),
    ("mir", &["hir", "program", "value"]),
    ("borrowck", &["hir", "mir", "program", "value"]),
    ("machine", &["mir", "program", "value"]),
    ("resolve", &["hir", "program", "value"]),
    (
        "check",
        &[
            "borrowck", "hir", "machine", "mir", "program", "resolve", "value",
        ],
    ),
];

/// The one module that names a later one: every pass works on `Program`, and it starts them.
const HUB: &str = "program";

/// The module of the root that each `crate::` path of a line starts at. A comment names
/// what it likes: only code is a use.
fn named(line: &str) -> impl Iterator<Item = &str> {
    let code = if line.trim_start().starts_with("//") {
        ""
    } else {
        line
    };
    code.split("crate::").skip(1).map(|rest| {
        let end = rest.find(|c: char| c != '_' && !c.is_ascii_lowercase());
        &rest[..end.unwrap_or(rest.len())]
    })
}

#[test]
fn a_module_uses_only_the_modules_before_it() {
    for (nth, (module, uses)) in USES.iter().enumerate() {
        for used in *uses {
            let at = USES.iter().position(|(name, _)| name == used);
            let at = at.unwrap_or_else(|| panic!("`{module}` uses `{used}`, which is no module"));
            assert!(at < nth || *module == HUB, "`{module}` uses `{used}`");
        }
    }

    let src = Path::new(env!("CARGO_MANIFEST_DIR")).join("src");
    let mut found: BTreeMap<String, BTreeSet<String>> = BTreeMap::new();
    let mut folders: Vec<PathBuf> = vec![src.clone()];
    while let Some(folder) = folders.pop() {
        for entry in fs::read_dir(folder).unwrap().map(Result::unwrap) {
            let path = entry.path();
            if entry.file_type().unwrap().is_dir() {
                folders.push(path);
                continue;
            }
            let first = path.strip_prefix(&src).unwrap().iter().next().unwrap();
            let module = first.to_str().unwrap().trim_end_matches(".rs");
            if module == "lib" {
                continue;
            }
            let uses = found.entry(String::from(module)).or_default();
            let text = fs::read_to_string(&path).unwrap();
            uses.extend(
                text.lines()
                    .flat_map(named)
                    .filter(|used| *used != module)
                    .map(String::from),
            );
        }
    }
    let stated: BTreeMap<String, BTreeSet<String>> = USES
        .iter()
        .map(|(module, uses)| {
            let uses = uses.iter().copied().map(String::from).collect();
            (String::from(*module), uses)
        })
        .collect();
    assert_eq!(found, stated);
}

#[test]
fn a_line_names_the_modules_its_code_starts_paths_at() {
    let names = |line| named(line).collect::<Vec<_>>();
    assert_eq!(names("use crate::value::bin_op::BinOp;"), ["value"]);
    assert_eq!(
        names("    let x = crate::mir::f(crate::hir::A);"),
        ["mir", "hir"]
    );
    assert_eq!(names("use crate::program;"), ["program"]);
    assert_eq!(names("    /// As [`crate::check::Checker`] does."), [""; 0]);
    assert_eq!(names("use hype_source::Location;"), [""; 0]);
}
