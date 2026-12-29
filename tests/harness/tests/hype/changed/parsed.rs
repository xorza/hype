//! A changed file is parsed alike by both compilers.

use std::fs;
use std::path::Path;
use std::process::Command;
use std::slice;

use harness::{Mutator, hype_files, repository, side_by_side};

use crate::SCRATCH;
use crate::asked::Compiler;
use crate::changed::is_tested;
use crate::compared::first_difference;
use crate::compiler::COMPILER;
use crate::run::{ended, printed};
use crate::texts::{Text, trees};

/// The parser in C is held to `tests/cases/syntax` and `tests/cases/manifest` alone, and the one in Hype to what it
/// prints: of those, of every other Hype file of the repository, and of
/// changes of the cases of both suites, most of which do not parse.
#[test]
#[ignore = "`cargo gate-changed` runs it"]
fn a_file_is_parsed_as_the_bootstrap_parses_it() {
    /// How many files one run is given: a process each would cost more than the parsing, and a
    /// command line has a length.
    const FILES_PER_RUN: usize = 32;
    const MUTANTS_PER_CASE: usize = 16;

    let root = repository();
    let files = hype_files();

    // Changes of the cases of a suite, one piled on the other, and the folder they lie in.
    let mutants_of = |suite: &str| {
        let mut mutants = Vec::new();
        for path in files.iter().filter(|path| path.starts_with(suite)) {
            let mut text = fs::read_to_string(root.join(path)).unwrap();
            let (_, extension) = path.rsplit_once('.').unwrap();
            let mut mutator = Mutator::of(path);
            for nth in 0..MUTANTS_PER_CASE {
                mutator.mutate(&mut text);
                if is_tested(&format!("{path}/{nth}")) {
                    mutants.push((format!("{}.{extension}", mutants.len()), text.clone()));
                }
            }
        }
        let written: Vec<(&str, &[u8])> = mutants
            .iter()
            .map(|(path, text)| (path.as_str(), text.as_bytes()))
            .collect();
        let folder = SCRATCH.folder(&format!("self/{suite}"), &written);
        let paths: Vec<String> = mutants.into_iter().map(|(path, _)| path).collect();
        (folder, paths)
    };
    let (source_folder, source_mutants) = mutants_of("tests/cases/syntax/");
    let (value_folder, value_mutants) = mutants_of("tests/cases/hon/");

    let runs: Vec<(&Path, &[String])> = [
        (root.as_path(), &files),
        (source_folder.as_path(), &source_mutants),
        (value_folder.as_path(), &value_mutants),
    ]
    .into_iter()
    .flat_map(|(folder, paths)| {
        assert!(!paths.is_empty());
        let runs = paths.chunks(FILES_PER_RUN);
        runs.map(move |paths| (folder, paths))
    })
    .collect();
    let given = |folder: &Path, paths: &[String]| {
        let mut command = Command::new(&*COMPILER);
        ended(command.arg("syntax").args(paths), folder)
    };
    let wrong = side_by_side(&runs, |_, &(folder, paths)| {
        let read = |path: &String| fs::read_to_string(folder.join(path)).unwrap();
        let texts: Vec<String> = paths.iter().map(read).collect();
        let texts = paths.iter().zip(&texts);
        let texts = texts.map(|(path, text)| Text::of_file(path, text));
        let expected = trees(Compiler::Peer, &texts.collect::<Vec<_>>());
        if given(folder, paths) == printed(&expected.concat()) {
            return String::new();
        }
        let alone: String = paths
            .iter()
            .zip(expected)
            .filter_map(|(path, expected)| {
                let run = given(folder, slice::from_ref(path));
                let expected = printed(&expected);
                (run != expected).then(|| {
                    let place = folder.join(path);
                    format!(
                        "{}:\n{}\n",
                        place.display(),
                        first_difference(run, expected)
                    )
                })
            })
            .collect();
        assert!(!alone.is_empty(), "wrong together alone: {paths:?}");
        alone
    });
    let wrong = wrong.concat();
    assert!(wrong.is_empty(), "{wrong}");
}
