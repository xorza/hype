//! A changed file is formatted to one that says the same.

use harness::{Fixture, Mutator, side_by_side};

use crate::formatter::{every_file, formatted, sources_of};

#[test]
#[ignore = "`cargo gate-changed` runs it"]
fn a_changed_file_that_parses_keeps_what_it_says() {
    const CHANGES: usize = 24;
    let changed = side_by_side(&every_file(), |_, (path, text)| {
        let mut mutator = Mutator::of(path);
        let mut changed = Vec::new();
        let sources = sources_of(path, text);
        for nth in Fixture::parse(path, text).changeable() {
            // Each from the file itself, as a second change rarely leaves a text that parses.
            for _ in 0..CHANGES {
                let mut source = sources[nth].clone();
                mutator.mutate(&mut source.text);
                changed.push(source);
            }
        }
        changed
    });
    let count = formatted("changed", changed.concat()).len();
    assert!(count > 300, "{count}");
}
