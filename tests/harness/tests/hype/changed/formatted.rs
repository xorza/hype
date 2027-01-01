//! A changed file is formatted to one that says the same.

use harness::{Fixture, Mutator, side_by_side};

use crate::changed::{at_least, is_tested};
use crate::formatter::{every_file, formatted, sources_of};

#[test]
#[ignore = "`cargo gate-changed` runs it"]
fn a_changed_file_that_parses_keeps_what_it_says() {
    const CHANGES: usize = 24;
    let changed = side_by_side(&every_file(), |_, (path, text)| {
        let mut mutator = Mutator::of(path);
        let mut changed = Vec::new();
        let sources = sources_of(path, text);
        let case = Fixture::parse(path, text);
        let changeable = case.changeable();
        for (at, (nth, _)) in case.sources().enumerate() {
            if !changeable.contains(&nth) {
                continue;
            }
            // Each from the file itself, as a second change rarely leaves a text that parses.
            for change in 0..CHANGES {
                let mut source = sources[at].clone();
                mutator.mutate(&mut source.text);
                if is_tested(&format!("{path}/{nth}/{change}")) {
                    changed.push(source);
                }
            }
        }
        changed
    });
    let count = formatted(changed.concat()).len();
    assert!(count > at_least(300), "{count}");
}
