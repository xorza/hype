//! A test of changed copies of the cases, which is known to be right as a whole.

use std::panic::Location;
use std::sync::LazyLock;

use harness::{Question, Settled, Suite, left_out, tell, test_name};

use crate::SCRATCH;
use crate::asked::Compiler;
use crate::settled::{SETTLED, of_tests_and};

/// A hash of all cases: a list of the suites that a test reads could leave one out, and nobody would see it.
static OF_CASES: LazyLock<Option<Question>> = LazyLock::new(Suite::question_of_all);

/// A test that has to run. It counts what it did and holds that to a least number, so no part of it is known alone.
#[must_use]
pub(crate) struct Sweep<'s> {
    settled: &'s Settled,
    /// `None` of one that is never known, as a case reads more than the cases.
    question: Option<Question>,
}

impl Sweep<'static> {
    /// `None`, which is told, where the test was right before by the compilers `asked`, all cases and these tests.
    #[track_caller]
    pub(crate) fn of(asked: &[Compiler]) -> Option<Self> {
        let place = Location::caller().to_string();
        let question = OF_CASES
            .as_ref()
            .map(|cases| Settled::question(&[&of_tests_and(asked), place.as_bytes(), cases]));
        let sweep = Self::by(&SETTLED, question);
        if sweep.is_none()
            && let Some(told) = left_out(&test_name(), 1, 1)
        {
            tell(&told);
        }
        sweep
    }
}

impl<'s> Sweep<'s> {
    fn by(settled: &'s Settled, question: Option<Question>) -> Option<Self> {
        let is_right = question.is_some_and(|question| settled.has(&question));
        (!is_right).then_some(Self { settled, question })
    }

    /// Keeps that it was right.
    pub(crate) fn keep(self) {
        if let Some(question) = self.question {
            self.settled.add(&question);
        }
    }
}

#[test]
fn a_sweep_is_known_once_it_was_right() {
    let path = SCRATCH.folder("sweep", &[]).join("settled");
    let [a, b] = [&b"a"[..], b"b"].map(|part| Some(Settled::question(&[part])));
    let is_asked = |question: Option<Question>, is_right: bool| {
        let settled = Settled::open(&path);
        let sweep = Sweep::by(&settled, question);
        let is_asked = sweep.is_some();
        if let Some(sweep) = sweep.filter(|_| is_right) {
            sweep.keep();
        }
        is_asked
    };
    // One that failed never says that it was right.
    assert!(is_asked(a, false));
    assert!(is_asked(a, true));
    assert!(!is_asked(a, true));
    assert!(is_asked(b, true));
    assert!(is_asked(None, true));
    assert!(is_asked(None, true));
}
