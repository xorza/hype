//! The workspace builds from its own code alone (`AGENTS.md`, "No dependencies"), and each
//! crate from the crates before it ("Crates").

use std::collections::BTreeSet;
use std::fs;
use std::path::Path;

/// A crate of the workspace and the crates its manifest takes.
#[derive(Debug, PartialEq, Eq, PartialOrd, Ord)]
struct Uses {
    name: &'static str,
    crates: &'static [&'static str],
    /// The ones its tests alone take.
    tests: &'static [&'static str],
}

/// Every crate, each after the ones it uses.
const USES: [Uses; 11] = [
    Uses {
        name: "hype_collections",
        crates: &[],
        tests: &[],
    },
    Uses {
        name: "hype_corpus",
        crates: &[],
        tests: &[],
    },
    Uses {
        name: "hype_target",
        crates: &[],
        tests: &[],
    },
    Uses {
        name: "hype_source",
        crates: &["hype_collections"],
        tests: &[],
    },
    Uses {
        name: "hype_syntax",
        crates: &["hype_collections", "hype_source"],
        tests: &["hype_corpus"],
    },
    Uses {
        name: "hype_fmt",
        crates: &["hype_collections", "hype_source", "hype_syntax"],
        tests: &["hype_corpus"],
    },
    Uses {
        name: "hype_manifest",
        crates: &["hype_collections", "hype_source", "hype_syntax"],
        tests: &[],
    },
    Uses {
        name: "hype_sema",
        crates: &[
            "hype_collections",
            "hype_manifest",
            "hype_source",
            "hype_syntax",
            "hype_target",
        ],
        tests: &["hype_corpus"],
    },
    Uses {
        name: "hype_link",
        crates: &["hype_collections", "hype_target"],
        tests: &["hype_corpus"],
    },
    Uses {
        name: "hype_codegen",
        crates: &[
            "hype_collections",
            "hype_link",
            "hype_sema",
            "hype_source",
            "hype_syntax",
            "hype_target",
        ],
        tests: &[],
    },
    Uses {
        name: "hype_driver",
        crates: &[
            "hype_codegen",
            "hype_collections",
            "hype_fmt",
            "hype_link",
            "hype_manifest",
            "hype_sema",
            "hype_source",
            "hype_syntax",
            "hype_target",
        ],
        tests: &["hype_corpus"],
    },
];

fn root() -> &'static Path {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .ancestors()
        .nth(2)
        .unwrap()
}

/// The crates a manifest takes in the section under `header`, in the order written: each a
/// line `<name>.workspace = true`, the one way a crate here is taken.
fn section<'a>(manifest: &'a str, header: &str) -> Vec<&'a str> {
    manifest
        .lines()
        .skip_while(|line| *line != header)
        .skip(1)
        .take_while(|line| !line.starts_with('['))
        .filter(|line| !line.is_empty())
        .map(|line| {
            line.strip_suffix(".workspace = true")
                .unwrap_or_else(|| panic!("`{line}` takes no crate through the workspace"))
        })
        .collect()
}

/// Every package `Cargo.lock` resolves is a folder of `crates/`, so a dependency from crates.io, a
/// git repository or a path outside the workspace fails here, dev and build dependencies included.
#[test]
fn lockfile_holds_only_workspace_crates() {
    let root = root();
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

/// A manifest takes exactly the crates stated above, so a new edge between two crates is
/// written here before it builds, as rustc's `tidy` lists what each of its crates may take.
#[test]
fn each_crate_takes_the_crates_stated() {
    for (nth, uses) in USES.iter().enumerate() {
        for used in uses.crates.iter().chain(uses.tests) {
            let at = USES.iter().position(|it| it.name == *used).unwrap();
            assert!(at < nth, "`{}` uses `{used}`", uses.name);
        }
    }
    for uses in &USES {
        let path = root().join("crates").join(uses.name).join("Cargo.toml");
        let manifest = fs::read_to_string(path).unwrap();
        assert_eq!(
            section(&manifest, "[dependencies]"),
            uses.crates,
            "{}",
            uses.name
        );
        assert_eq!(
            section(&manifest, "[dev-dependencies]"),
            uses.tests,
            "{}",
            uses.name
        );
        assert_eq!(
            section(&manifest, "[build-dependencies]"),
            [""; 0],
            "{}",
            uses.name
        );
    }
}

#[test]
fn a_section_is_the_crates_under_its_header() {
    let manifest = "[package]\nname = \"a\"\n\n[dependencies]\nb.workspace = true\nc.workspace = true\n\n[lints]\nworkspace = true\n";
    assert_eq!(section(manifest, "[dependencies]"), ["b", "c"]);
    assert_eq!(section(manifest, "[dev-dependencies]"), [""; 0]);
}
