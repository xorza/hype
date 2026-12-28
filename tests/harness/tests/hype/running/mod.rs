//! A program that a test started, and what it took, where `HYPE_METRICS` names a file for that.

use std::ffi::OsStr;
use std::fmt::Write as _;
use std::fs::File;
use std::io::{self, Write as _};
use std::path::Path;
use std::process::{Child, ChildStderr, ChildStdin, ChildStdout, Command, ExitStatus};
use std::sync::{LazyLock, Mutex};
use std::time::{Duration, Instant, SystemTime};
use std::{env, fs, thread};

use harness::metrics::{Cost, Row, Stage};

use crate::SCRATCH;
use crate::run::{End, output_of, this_test};

#[cfg_attr(target_os = "linux", path = "linux.rs")]
#[cfg_attr(not(target_os = "linux"), path = "elsewhere.rs")]
mod cost;

/// Whether a program has ended, before it is waited for.
enum Ended {
    No,
    /// Or may have, where the system does not tell that nor what it took.
    Yes(Option<Cost>),
}

/// Where a line for each program goes.
static LOG: LazyLock<Option<Mutex<File>>> = LazyLock::new(|| {
    let path = env::var_os("HYPE_METRICS")?;
    let file = File::options().append(true).create(true).open(path);
    Some(Mutex::new(file.unwrap()))
});

#[derive(Debug)]
pub(crate) struct Running {
    child: Child,
    /// `None` where nothing is measured, and once it has ended.
    measured: Option<Measured>,
    /// Its line, once it has ended, which is written as this is dropped.
    row: Option<Row>,
    tells_stages: bool,
}

#[derive(Debug)]
struct Measured {
    command: String,
    begun: SystemTime,
    since: Instant,
}

impl Running {
    pub(crate) fn start(command: &mut Command) -> io::Result<Self> {
        let tells_stages = LOG.is_some() && may_tell_stages(command);
        if tells_stages {
            command.arg("--stages");
        }
        let measured = LOG.is_some().then(|| Measured {
            command: shown(command),
            begun: SystemTime::now(),
            since: Instant::now(),
        });
        let child = command.spawn()?;
        Ok(Self {
            child,
            measured,
            row: None,
            tells_stages,
        })
    }

    pub(crate) fn take_stdin(&mut self) -> Option<ChildStdin> {
        self.child.stdin.take()
    }

    pub(crate) fn take_stdout(&mut self) -> Option<ChildStdout> {
        self.child.stdout.take()
    }

    pub(crate) fn take_stderr(&mut self) -> Option<ChildStderr> {
        self.child.stderr.take()
    }

    pub(crate) fn try_wait(&mut self) -> Option<ExitStatus> {
        // The system forgets what one took as soon as it is waited for.
        let cost = if self.measured.is_some() {
            let Ended::Yes(cost) = cost::of(&self.child) else {
                return None;
            };
            cost
        } else {
            None
        };
        let status = self.child.try_wait().unwrap()?;
        if let Some(measured) = self.measured.take() {
            self.row = Some(measured.ended(cost));
        }
        Some(status)
    }

    pub(crate) fn wait(&mut self) -> ExitStatus {
        while self.measured.is_some() {
            if let Some(status) = self.try_wait() {
                return status;
            }
            thread::sleep(Duration::from_millis(1));
        }
        self.child.wait().unwrap()
    }

    /// Takes from what it said on its standard error what a test did not ask for.
    pub(crate) fn take_stages(&mut self, said: &mut Vec<u8>) {
        if self.tells_stages
            && let Some(row) = &mut self.row
        {
            row.stages = Stage::take_from(said);
        }
    }

    /// Ends it, where it has not ended.
    pub(crate) fn kill(&mut self) {
        self.child.kill().unwrap();
        self.wait();
    }
}

impl Drop for Running {
    fn drop(&mut self) {
        if let Some(row) = &self.row {
            let mut log = LOG.as_ref().unwrap().lock().unwrap();
            log.write_all(format!("{row}\n").as_bytes()).unwrap();
        }
    }
}

/// Whether a command is one of a compiler that takes `--stages`, and takes it at its end, where it means nothing else.
fn may_tell_stages(command: &Command) -> bool {
    let name = Path::new(command.get_program()).file_stem();
    let args: Vec<&OsStr> = command.get_args().collect();
    let (Some(name), [asked, rest @ ..]) = (name, &*args) else {
        return false;
    };
    let is_value = |arg: &OsStr| !arg.as_encoded_bytes().starts_with(b"-");
    ["hype", "bootstrap-c"].iter().any(|it| *it == name)
        && ["build", "check"].iter().any(|it| it == asked)
        && !rest
            .iter()
            .any(|arg| ["--", "--stages"].iter().any(|it| it == arg))
        && rest.last().is_none_or(|last| {
            is_value(last) || ["--stdin", "--verify"].iter().any(|it| it == last)
        })
}

impl Measured {
    fn ended(self, cost: Option<Cost>) -> Row {
        // libtest names the thread of a test by it, and `side_by_side` the ones it starts by their own.
        let current = thread::current();
        Row {
            test: String::from(current.name().unwrap_or("a thread with no name")),
            command: self.command,
            begun: self.begun.duration_since(SystemTime::UNIX_EPOCH).unwrap(),
            took: self.since.elapsed(),
            cost,
            stages: Vec::new(),
        }
    }
}

/// The program and its arguments, on one line.
fn shown(command: &Command) -> String {
    let mut shown = command.get_program().to_string_lossy().into_owned();
    for arg in command.get_args() {
        write!(shown, " {}", arg.to_string_lossy().escape_debug()).unwrap();
    }
    shown
}

#[test]
fn a_compiler_is_asked_for_its_stages_where_that_changes_nothing_else() {
    for (line, may) in [
        ("/b/hype check", true),
        ("/b/hype check a --stdin", true),
        ("/b/hype.exe build --verify", true),
        ("/b/bootstrap-c build a --output b", true),
        // It would be taken for the option's value, or be asked for twice.
        ("/b/hype check --dump", false),
        ("/b/hype check --stages a", false),
        ("/b/hype check -- a", false),
        ("/b/hype run a", false),
        ("/b/hype", false),
        ("/b/interpret build", false),
    ] {
        let mut words = line.split(' ');
        let mut command = Command::new(words.next().unwrap());
        assert_eq!(may_tell_stages(command.args(words)), may, "{line}");
    }
}

#[test]
#[ignore = "`a_line_is_written_for_a_program` starts it"]
fn it_starts_one() {
    let mut child = Running::start(&mut this_test("run::it_sleeps")).unwrap();
    assert!(child.wait().success());
}

#[test]
fn a_line_is_written_for_a_program() {
    let log = SCRATCH.folder("metrics", &[]).join("log");
    let mut command = this_test("running::it_starts_one");
    let command = command
        .env("HYPE_METRICS", &log)
        .env("HYPE_SLEEPS_MS", "300");
    let raw = output_of(command, b"");
    assert_eq!(raw.end, End::Status(0));
    let text = fs::read_to_string(log).unwrap();
    let rows: Vec<Row> = text.lines().map(|line| line.parse().unwrap()).collect();
    let [row] = &*rows else { panic!("{text}") };
    assert_eq!(row.test, "running::it_starts_one");
    assert!(
        row.command.ends_with(" --nocapture run::it_sleeps"),
        "{text}"
    );
    // To its end, and not to where it is first asked for it.
    assert!(row.took >= Duration::from_millis(300), "{text}");
    assert_eq!(row.cost.is_some(), cfg!(target_os = "linux"));
    // It prints `it is there`, a line, and what libtest says of it.
    assert!(
        row.cost.is_none_or(|cost| cost.written_bytes > 12),
        "{text}"
    );
}
