//! What the README of a package shows, which the compiler reads: each block stands in `tests/readme` of the package too, as it is
//! written, among what it needs around it.

use std::fs;
use std::path::{Path, PathBuf};

use harness::{hype_files, repository, side_by_side};

use crate::compiler::hype;
use crate::run::End;

/// The blocks between two fences, with no indentation but their own.
fn blocks(text: &str) -> Vec<Vec<&str>> {
    let mut blocks = Vec::new();
    let mut open: Option<(usize, Vec<&str>)> = None;
    for line in text.lines() {
        let indent = line.len() - line.trim_start().len();
        let is_fence = line.trim_start().starts_with("```");
        open = match (open, is_fence) {
            (None, false) => None,
            (None, true) => Some((indent, Vec::new())),
            (Some((_, block)), true) => {
                blocks.push(block);
                None
            }
            (Some((within, mut block)), false) => {
                block.push(line.get(within..).unwrap_or(""));
                Some((within, block))
            }
        };
    }
    assert!(open.is_none(), "a block has no end");
    blocks
}

/// Whether `lines` stand in `text` one after another, all as much further in.
fn holds(text: &str, lines: &[&str]) -> bool {
    let all: Vec<&str> = text.lines().collect();
    all.windows(lines.len()).any(|window| {
        let Some(indent) = window[0].strip_suffix(lines[0]) else {
            return false;
        };
        let mut both = window.iter().zip(lines);
        indent.trim().is_empty() && both.all(|(own, line)| own.strip_prefix(indent) == Some(line))
    })
}

#[test]
#[ignore = "`cargo gate-self` runs it"]
fn what_a_readme_shows_compiles() {
    let packages = fs::read_dir(repository().join("library")).unwrap();
    let mut packages: Vec<PathBuf> = packages.map(|entry| entry.unwrap().path()).collect();
    packages.retain(|package| package.join("README.md").exists());
    let read = |path: &Path| fs::read_to_string(path).unwrap();
    let files = hype_files();
    let shown = side_by_side(&packages, |_, package| {
        let readme = package.join("README.md");
        let folder = package.join("tests/readme");
        let run = hype(&folder, &["check"]);
        let said = format!("{}{}", run.stdout, run.stderr);
        assert_eq!((run.end, said.as_str()), (End::Status(0), ""), "{folder:?}");
        let paths = files.iter().map(|path| repository().join(path));
        let texts: Vec<String> = paths
            .filter(|path| path.starts_with(&folder))
            .map(|path| read(&path))
            .collect();
        let shown = read(&readme);
        let blocks = blocks(&shown);
        for block in &blocks {
            // What a file names stands at its top, among what else it names.
            let parts = block.split(|line| line.is_empty());
            let parts = parts.flat_map(|part| part.chunk_by(|line, _| !line.starts_with("use ")));
            for part in parts {
                assert!(
                    texts.iter().any(|text| holds(text, part)),
                    "{readme:?} shows what {folder:?} does not have:\n{}",
                    part.join("\n")
                );
            }
        }
        blocks.len()
    });
    assert_eq!(shown.iter().sum::<usize>(), 8, "the blocks of all READMEs");
}

#[test]
fn a_block_is_found_as_it_is_written() {
    let text = "a\n\n- b\n  ```\n  let c = d(\n      e,\n  )\n\n  f\n  ```\n```\ng\n```\n";
    let found = blocks(text);
    assert_eq!(
        found,
        [vec!["let c = d(", "    e,", ")", "", "f"], vec!["g"]]
    );
    let part = &found[0][..3];
    assert!(holds("fn() {\n    let c = d(\n        e,\n    )\n}", part));
    assert!(!holds("fn() {\n    let c = d(\n    e,\n    )\n}", part));
    assert!(!holds(
        "fn() {\n    let c = d(\n        e,\n    ).await()\n}",
        part
    ));
    assert!(!holds(
        "fn() {\n    let cc = d(\n        e,\n    )\n}",
        &["c = d("]
    ));
}
