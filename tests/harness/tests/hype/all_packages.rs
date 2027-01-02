//! What is asked of all packages of the repository at once. A module of its own, as libtest takes tests by their names: these are
//! among the longest of the gate, and here they start among the first.

use std::fs;
use std::path::Path;

use harness::{hype_files, repository};

use crate::beside::{copy_tree, repository_beside};
use crate::compared::{Check, Expects, Files, hold};
use crate::compiler::hype;
use crate::host::TARGETS;
use crate::run::End;
use crate::slots;

/// Those of the library, of the compiler in Hype and of the examples.
#[test]
#[ignore = "`cargo gate-self` runs it"]
fn the_packages_of_the_repository_pass_their_tests() {
    let above = repository_beside("self-tests");
    let cases = Path::new("tests/hon");
    copy_tree(&repository().join(cases), &above.join(cases), 0);
    let large = slots::take_large();
    let run = hype(&above, &["test"]);
    drop(large);
    assert_eq!(run.end, End::Status(0), "{}{}", run.stdout, run.stderr);
    assert!(!run.stderr.contains(": warning: "), "{}", run.stderr);
    // A test that no longer runs is no failure of its own.
    let mut left_out = members_with_tests();
    assert!(left_out.len() > 20, "{left_out:?}");
    left_out.retain(|name| !run.stdout.contains(&format!("test {name}/")));
    assert_eq!(left_out, [""; 0], "{}", run.stdout);
}

#[test]
#[ignore = "`cargo gate-self` runs it"]
fn the_workspace_is_checked_as_the_bootstrap_checks_it() {
    hold(&[Check {
        files: Files::On(repository_beside("self/workspace")),
        package: String::from("."),
        dump: "mir",
        target: TARGETS[0].0,
        expects: Expects::Dump,
    }]);
}

/// The names of the packages of the workspace that have a test.
fn members_with_tests() -> Vec<String> {
    let read = |path: &str| fs::read_to_string(repository().join(path)).unwrap();
    let workspace = read("workspace.hon");
    let (_, members) = workspace.split_once("    members: (\n").unwrap();
    let (members, _) = members.split_once("\n    )").unwrap();
    let files = hype_files();
    let has_test = |member: &str| {
        let sources = format!("{member}/src/");
        let mut files = files.iter().filter(|path| path.starts_with(&sources));
        files.any(|path| read(path).lines().any(|line| line.starts_with("test \"")))
    };
    let members = members.split('"').skip(1).step_by(2);
    let members = members.filter(|member| has_test(member));
    let name_of = |member: &str| {
        let manifest = read(&format!("{member}/package.hon"));
        let name = manifest.lines().find_map(|line| {
            let line = line.trim_start().strip_prefix("name: \"")?;
            line.strip_suffix("\",")
        });
        String::from(name.unwrap())
    };
    members.map(name_of).collect()
}
