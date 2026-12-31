//! Changed copies of the cases, and what is asked of them: they are most of the work of these tests, so
//! `cargo gate-changed` runs them, a lane of its own.

mod formatted;
mod mutants;
mod parsed;
mod refactorings;
mod served;
mod soundness;

use std::fs;
use std::path::Path;

use harness::Mutator;

use crate::compiler::is_whole_run;

/// Of so many changed copies a machine tests one, and CI all.
const SHARE: usize = 4;

/// Whether this run tests the changed copy, or the copies of the case, of that name. Two runs on a machine test the same.
pub(crate) fn is_tested(name: &str) -> bool {
    is_whole_run() || is_of_the_share(name)
}

/// By a number that each character of the name changes whole, unlike the last bits of its hash, which are of the last one's.
fn is_of_the_share(name: &str) -> bool {
    Mutator::of(name).below(SHARE) == 0
}

/// The least of what a run has to count, where a whole one has `of_all`: half as many as its share would be, as the copies of a
/// case are not alike.
fn at_least(of_all: usize) -> usize {
    if is_whole_run() {
        of_all
    } else {
        of_all / (2 * SHARE)
    }
}

/// Whether a case is past a limit of a whole program. Both compilers take seconds to reach it, and the copies asked nothing
/// else of them, for most of the time of all copies. The members of a workspace share the limit besides.
fn is_past_shared_limit(case: &Path) -> bool {
    fs::read_to_string(case.with_extension("err"))
        .is_ok_and(|told| told.contains(" a program may have\n"))
}

/// Of the copies of one case too, whose names differ in the number at the end.
#[test]
fn a_share_of_the_copies_is_a_quarter_of_each_kind() {
    const CASES: usize = 1000;
    let mut counts = [0; 4];
    for case in 0..CASES {
        for nth in 0..24 {
            counts[nth % 4] += usize::from(is_of_the_share(&format!("case_{case}_{nth}")));
        }
    }
    // Of 6,000 each, 1,500 with a deviation of 34.
    assert!(
        counts.iter().all(|count| (1330..=1670).contains(count)),
        "{counts:?}"
    );
}
