//! A run of a package's tests, each in a process of its own.

use std::io::{self, Read, Write};
use std::num::NonZero;
use std::path::PathBuf;
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::mpsc::{self, RecvTimeoutError};
use std::thread;
use std::time::Instant;

use crate::test_report::{Ended, Tail, TestReport};

/// The tests of a package that are to run.
#[derive(Debug)]
pub(crate) struct PackageTests {
    pub(crate) names: Vec<String>,
    /// Runs the test its one argument names.
    pub(crate) executable: PathBuf,
    /// Where each test runs: the package's folder.
    pub(crate) folder: PathBuf,
}

/// What a worker tells of the test at a position.
enum Event {
    Started(usize),
    Ended(usize, Ended),
}

/// Runs the tests of `packages`, `jobs` at once, and reports each to `out`, and one that takes long
/// to `err`. `left_out` is how many the packages have beside them. Returns whether every one
/// passed.
pub(crate) fn run(
    packages: &[PackageTests],
    left_out: usize,
    jobs: NonZero<usize>,
    out: &mut impl Write,
    err: &mut impl Write,
) -> bool {
    let tests: Vec<(&PackageTests, &String)> = packages
        .iter()
        .flat_map(|package| package.names.iter().map(move |name| (package, name)))
        .collect();
    let names: Vec<&str> = tests.iter().map(|(_, name)| name.as_str()).collect();
    let next = AtomicUsize::new(0);
    let (sender, events) = mpsc::channel();
    let workers = jobs.get().min(tests.len());
    let mut report = TestReport::new(&names, left_out);
    thread::scope(|scope| {
        for _ in 0..workers {
            let (sender, next, tests) = (sender.clone(), &next, &tests);
            scope.spawn(move || {
                loop {
                    let at = next.fetch_add(1, Ordering::Relaxed);
                    let Some((package, name)) = tests.get(at) else {
                        return;
                    };
                    let told = "the report outlives the workers";
                    sender.send(Event::Started(at)).expect(told);
                    sender
                        .send(Event::Ended(at, package.run(name)))
                        .expect(told);
                }
            });
        }
        drop(sender);
        loop {
            let event = match report.next_slow() {
                Some(at) => events.recv_timeout(at.saturating_duration_since(Instant::now())),
                None => events.recv().map_err(RecvTimeoutError::from),
            };
            match event {
                Ok(Event::Started(at)) => report.started(at, Instant::now()),
                Ok(Event::Ended(at, ended)) => tell(out, &report.ended(at, ended)),
                Err(RecvTimeoutError::Timeout) => tell(err, &report.slow(Instant::now())),
                Err(RecvTimeoutError::Disconnected) => break,
            }
        }
    });
    tell(out, &report.summary());
    report.is_passed()
}

impl PackageTests {
    /// Runs one test to its end.
    fn run(&self, name: &str) -> Ended {
        let run = || -> io::Result<Ended> {
            let mut child = Command::new(std::path::absolute(&self.executable)?)
                .arg(name)
                .current_dir(&self.folder)
                .stdin(Stdio::null())
                .stdout(Stdio::piped())
                .stderr(Stdio::piped())
                .spawn()?;
            let piped = "both outputs are piped";
            let stdout = child.stdout.take().expect(piped);
            let stderr = child.stderr.take().expect(piped);
            // Both at once: a test that fills one pipe waits for its reader.
            let (stdout, stderr) = thread::scope(|scope| {
                let stderr = scope.spawn(|| tail(stderr));
                (tail(stdout), stderr.join().expect("a read does not panic"))
            });
            Ok(Ended::Status {
                status: child.wait()?,
                outputs: [stdout?, stderr?],
            })
        };
        run().unwrap_or_else(Ended::NotRun)
    }
}

/// The end of all a pipe gives.
fn tail(mut from: impl Read) -> io::Result<Tail> {
    let mut tail = Tail::default();
    let mut room = [0; 8192];
    loop {
        match from.read(&mut room) {
            Ok(0) => return Ok(tail),
            Ok(count) => tail.push(&room[..count]),
            Err(error) if error.kind() == io::ErrorKind::Interrupted => {}
            Err(error) => return Err(error),
        }
    }
}

/// Writes at once. A stream that is closed has no one to tell.
fn tell(to: &mut impl Write, text: &str) {
    let _closed = to.write_all(text.as_bytes()).and_then(|()| to.flush());
}
