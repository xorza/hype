//! What a run of tests prints: a line a test, in the order they are declared, and under one that
//! fails what it wrote.

use std::fmt::Write;
use std::io;
use std::process::ExitStatus;
use std::time::{Duration, Instant};

/// How a test ended.
#[derive(Debug)]
pub(crate) enum Ended {
    Status {
        status: ExitStatus,
        /// The ends of its standard output and of its standard error.
        outputs: [Tail; 2],
    },
    /// The system did not start it, or lost it.
    NotRun(io::Error),
}

/// The last bytes a test wrote to a stream: what says why it failed is at the end, and a test
/// that never stops writing fills no memory.
#[derive(Debug, Default)]
pub(crate) struct Tail {
    bytes: Vec<u8>,
    /// How many came before them.
    dropped: u64,
}

impl Tail {
    pub(crate) const KEPT_MAX: usize = 64 * 1024;

    pub(crate) fn push(&mut self, bytes: &[u8]) {
        self.bytes.extend_from_slice(bytes);
        // Twice as many are held, so each byte is moved once.
        if self.bytes.len() > 2 * Self::KEPT_MAX {
            self.trim();
        }
    }

    fn trim(&mut self) {
        let excess = self.bytes.len().saturating_sub(Self::KEPT_MAX);
        self.bytes.drain(..excess);
        self.dropped += u64::try_from(excess).expect("a `usize` is 64 bits at most");
    }

    /// Writes it under the name of its test.
    fn show(mut self, text: &mut String) {
        self.trim();
        let written = "a `String` takes every write";
        if self.dropped > 0 {
            writeln!(text, "    ... {} bytes before", self.dropped).expect(written);
        }
        for line in String::from_utf8_lossy(&self.bytes).lines() {
            writeln!(text, "    {line}").expect(written);
        }
    }
}

/// Where a test stands.
#[derive(Debug, Clone, Copy)]
enum State {
    Waits,
    /// `is_told` where it was said that it takes long.
    Runs {
        since: Instant,
        is_told: bool,
    },
    Ended,
}

#[derive(Debug)]
pub(crate) struct TestReport<'a> {
    names: &'a [String],
    /// How many tests the package has beside these.
    left_out: usize,
    states: Vec<State>,
    /// What is to print of each that ended before one declared above it.
    held: Vec<String>,
    /// How many are printed: those before it.
    printed: usize,
    failed: usize,
}

impl<'a> TestReport<'a> {
    /// How long a test runs before it is named, as Cargo names one.
    const SLOW: Duration = Duration::from_secs(60);

    /// The statuses a program ends with by itself where something is wrong, as it says: a panic
    /// and an error.
    const TOLD: [i32; 2] = [101, 1];

    pub(crate) fn new(names: &'a [String], left_out: usize) -> Self {
        let count = names.len();
        Self {
            names,
            left_out,
            states: vec![State::Waits; count],
            held: vec![String::new(); count],
            printed: 0,
            failed: 0,
        }
    }

    pub(crate) fn started(&mut self, at: usize, now: Instant) {
        self.states[at] = State::Runs {
            since: now,
            is_told: false,
        };
    }

    /// Takes the end of the test at a position, and gives what there is to print now.
    pub(crate) fn ended(&mut self, at: usize, ended: Ended) -> String {
        self.states[at] = State::Ended;
        let name = &self.names[at];
        let written = "a `String` takes every write";
        let mut text = String::new();
        match ended {
            Ended::Status { status, .. } if status.success() => {
                writeln!(text, "test {name} ... ok").expect(written);
            }
            Ended::Status { status, outputs } => {
                self.failed += 1;
                writeln!(text, "test {name} ... failed").expect(written);
                for output in outputs {
                    output.show(&mut text);
                }
                if !status.code().is_some_and(|code| Self::TOLD.contains(&code)) {
                    writeln!(text, "    ended by {status}").expect(written);
                }
            }
            Ended::NotRun(error) => {
                self.failed += 1;
                writeln!(text, "test {name} ... failed\n    not run: {error}").expect(written);
            }
        }
        self.held[at] = text;
        let mut ready = String::new();
        while matches!(self.states.get(self.printed), Some(State::Ended)) {
            ready.push_str(&self.held[self.printed]);
            self.held[self.printed].clear();
            self.printed += 1;
        }
        ready
    }

    /// When the next test that runs has taken long.
    pub(crate) fn next_slow(&self) -> Option<Instant> {
        let running = self.states.iter().filter_map(|state| match state {
            State::Runs {
                since,
                is_told: false,
            } => Some(*since + Self::SLOW),
            _ => None,
        });
        running.min()
    }

    /// Names each test that has taken long by `now`, once.
    pub(crate) fn slow(&mut self, now: Instant) -> String {
        let mut text = String::new();
        for (state, name) in self.states.iter_mut().zip(self.names) {
            if let State::Runs { since, is_told } = state
                && !*is_told
                && now.saturating_duration_since(*since) >= Self::SLOW
            {
                *is_told = true;
                let seconds = Self::SLOW.as_secs();
                writeln!(text, "test {name} has run for {seconds} s")
                    .expect("a `String` takes every write");
            }
        }
        text
    }

    pub(crate) fn summary(&self) -> String {
        let count = self.names.len();
        assert_eq!(self.printed, count, "each test ended before the summary");
        let tests = |count: usize| if count == 1 { "test" } else { "tests" };
        let mut text = String::from(if count == 0 { "" } else { "\n" });
        let written = "a `String` takes every write";
        if self.failed == 0 {
            write!(text, "{count} {} passed", tests(count)).expect(written);
        } else {
            write!(text, "{} of {count} {} failed", self.failed, tests(count)).expect(written);
        }
        if self.left_out > 0 {
            write!(text, ", {} not run", self.left_out).expect(written);
        }
        text.push('\n');
        text
    }

    pub(crate) const fn is_passed(&self) -> bool {
        self.failed == 0
    }
}

#[cfg(test)]
mod tests {
    use std::io::ErrorKind;

    use super::*;

    fn not_run(text: &str) -> Ended {
        Ended::NotRun(io::Error::new(ErrorKind::NotFound, String::from(text)))
    }

    fn passed() -> Ended {
        Ended::Status {
            status: ExitStatus::default(),
            outputs: [Tail::default(), Tail::default()],
        }
    }

    fn named(names: &[&str]) -> Vec<String> {
        names.iter().map(|&name| String::from(name)).collect()
    }

    #[test]
    fn a_test_is_printed_once_those_before_it_are() {
        let names = named(&["a", "b", "c", "d"]);
        let mut report = TestReport::new(&names, 0);
        assert_eq!(report.ended(1, passed()), "");
        assert_eq!(report.ended(2, not_run("gone")), "");
        assert_eq!(
            report.ended(0, passed()),
            "test a ... ok\ntest b ... ok\ntest c ... failed\n    not run: gone\n"
        );
        assert_eq!(report.ended(3, passed()), "test d ... ok\n");
        assert_eq!(report.summary(), "\n1 of 4 tests failed\n");
        assert!(!report.is_passed());
    }

    #[test]
    fn a_summary_counts_the_tests() {
        for (names, left_out, summary) in [
            (&[][..], 0, "0 tests passed\n"),
            (&["a"], 0, "\n1 test passed\n"),
            (&["a", "b"], 3, "\n2 tests passed, 3 not run\n"),
        ] {
            let names = named(names);
            let mut report = TestReport::new(&names, left_out);
            for at in 0..names.len() {
                report.ended(at, passed());
            }
            assert_eq!(report.summary(), summary);
            assert!(report.is_passed());
        }
    }

    #[test]
    fn a_test_that_takes_long_is_named_once() {
        let start = Instant::now();
        let at = |seconds| start + Duration::from_secs(seconds);
        let names = named(&["a", "b", "c"]);
        let mut report = TestReport::new(&names, 0);
        assert_eq!(report.next_slow(), None);
        report.started(0, at(0));
        report.started(1, at(5));
        report.started(2, at(6));
        assert_eq!(report.next_slow(), Some(at(60)));
        report.ended(2, passed());
        assert_eq!(report.slow(at(59)), "");
        assert_eq!(report.slow(at(60)), "test a has run for 60 s\n");
        assert_eq!(report.next_slow(), Some(at(65)));
        assert_eq!(report.slow(at(100)), "test b has run for 60 s\n");
        assert_eq!(report.slow(at(200)), "");
        assert_eq!(report.next_slow(), None);
    }

    #[test]
    fn the_end_of_what_a_test_wrote_is_kept() {
        let shown = |tail: Tail| {
            let mut text = String::new();
            tail.show(&mut text);
            text
        };
        let mut tail = Tail::default();
        tail.push(b"one\ntw");
        tail.push(b"o\n\xff");
        assert_eq!(shown(tail), "    one\n    two\n    \u{fffd}\n");
        assert_eq!(shown(Tail::default()), "");

        // As many as are kept, then one more.
        let mut tail = Tail::default();
        tail.push(&vec![b'a'; Tail::KEPT_MAX]);
        assert_eq!(shown(tail), format!("    {}\n", "a".repeat(Tail::KEPT_MAX)));
        let mut tail = Tail::default();
        tail.push(&vec![b'a'; Tail::KEPT_MAX]);
        tail.push(b"b");
        assert_eq!(
            shown(tail),
            format!(
                "    ... 1 bytes before\n    {}b\n",
                "a".repeat(Tail::KEPT_MAX - 1)
            )
        );
        // It holds no more than twice as many on the way.
        let mut tail = Tail::default();
        for _ in 0..5 {
            tail.push(&vec![b'a'; Tail::KEPT_MAX]);
            assert!(tail.bytes.len() <= 2 * Tail::KEPT_MAX);
        }
        tail.trim();
        assert_eq!(tail.bytes.len(), Tail::KEPT_MAX);
        assert_eq!(tail.dropped, 4 * 65536);
    }
}
