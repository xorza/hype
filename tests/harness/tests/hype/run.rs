//! What a run of a program gives, and how a test writes what it is to give.

use std::ffi::OsStr;
use std::fmt::{self, Write as _};
use std::io::{self, Read, Write as _};
use std::path::{MAIN_SEPARATOR_STR, Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::mpsc::{self, Sender};
use std::sync::{Arc, LazyLock, Mutex, RwLock};
use std::time::{Duration, Instant};
use std::{env, mem, thread};

use harness::{ENDED_BY_A_SIGNAL, NOT_ENDED, with_root, without_root};

use crate::SCRATCH;
use crate::running::Running;
use crate::slots;

/// End a stalled command in time to report which program held up the lane.
pub(crate) const LIMIT: Duration = Duration::from_mins(10);

/// That of a compiler that is not optimized as it builds the compiler, most of it on one thread: over 9 minutes on the
/// slowest machine of CI, beside all other tests.
const FIRST_LIMIT: Duration = Duration::from_mins(20);

/// How long a stream may stay open behind the program that had it, as one that it started has it too.
const STREAM_LIMIT: Duration = Duration::from_secs(5);

/// What the compilers under test keep, for all of the tests that name no other: it starts empty with each run of these, so none
/// reads what a person's own compiler kept.
pub(crate) static CACHE: LazyLock<PathBuf> = LazyLock::new(|| SCRATCH.folder("cache", &[]));

/// Had by many who start a program, and by one alone who writes one. A child holds each file that is open here until it is another
/// program, and Linux starts none that anybody has open to write, `ETXTBSY`. As Go's `syscall.ForkLock`.
static PROGRAMS: RwLock<()> = RwLock::new(());

/// Has `write` write a program that this process is to start.
pub(crate) fn write_program(write: impl FnOnce() -> io::Result<()>) {
    let alone = PROGRAMS.write().unwrap();
    let written = write();
    drop(alone);
    written.unwrap();
}

/// Starts a command, whose compilers keep what they make in [`CACHE`], where it says nothing of that.
pub(crate) fn spawn(command: &mut Command) -> io::Result<Running> {
    let is_said = command
        .get_envs()
        .any(|(name, _)| name == OsStr::new("HYPE_CACHE"));
    if !is_said {
        command.env("HYPE_CACHE", &*CACHE);
    }
    // Once this gives a child, that is the other program.
    let _shared = PROGRAMS.read().unwrap();
    Running::start(command)
}

/// What one run of a program gave. Paths in `stderr` are written with `/` on every system.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Run {
    pub(crate) end: End,
    pub(crate) stdout: String,
    pub(crate) stderr: String,
}

/// How a program ended.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum End {
    Status(i32),
    Signal,
    /// It was killed, as it ran for longer than this.
    Late(Duration),
}

impl End {
    /// Of a program that reaches for memory it has not. Windows has a number for it, `STATUS_ACCESS_VIOLATION`.
    pub(crate) const FAULT: Self = if cfg!(windows) {
        Self::Status(0xc000_0005_u32.cast_signed())
    } else {
        Self::Signal
    };
}

impl fmt::Display for End {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Status(status) => write!(f, "--- status {status}"),
            Self::Signal => write!(f, "{ENDED_BY_A_SIGNAL}"),
            Self::Late(limit) => write!(f, "{NOT_ENDED} {limit:?}"),
        }
    }
}

/// What one run of a program gave, as it wrote it.
#[derive(Debug)]
pub(crate) struct Raw {
    pub(crate) end: End,
    pub(crate) stdout: Vec<u8>,
    pub(crate) stderr: Vec<u8>,
}

impl Run {
    /// Whether a path was missing, or a file where a folder was needed.
    pub(crate) fn is_unread(&self) -> bool {
        let words = [
            ": error: no such file or folder\n",
            ": error: not a folder\n",
        ];
        words.iter().any(|words| self.stderr.contains(words))
    }
}

/// The transcript of a run that says nothing and ends well.
pub(crate) const WELL: &str = "--- status 0\n";

/// What a command run from `folder` gave, with an empty input.
pub(crate) fn ended(command: &mut Command, folder: &Path) -> Run {
    fed(command, folder, b"")
}

/// As [`ended`], with no wait for a slot: of the few that the end of the run waits for.
pub(crate) fn ended_first(command: &mut Command, folder: &Path) -> Run {
    let child = start(command.current_dir(folder), b"");
    run_of(raw_of(started(child, command), b"", FIRST_LIMIT))
}

/// What a command run from `folder` gave that has `input` to read.
pub(crate) fn fed(command: &mut Command, folder: &Path, input: &[u8]) -> Run {
    run_of(output_of(command.current_dir(folder), input))
}

/// What a command run from `folder` gave that prints into `stdout`, so nothing of that is known.
pub(crate) fn ended_into(command: &mut Command, folder: &Path, stdout: Stdio) -> Run {
    let child = command.current_dir(folder).stdin(Stdio::null());
    let _slot = slots::take();
    let child = spawn(child.stdout(stdout).stderr(Stdio::piped()));
    run_of(raw_of(started(child, command), b"", LIMIT))
}

/// What a command gave that has `input` to read. A program that cannot be started is a panic.
pub(crate) fn output_of(command: &mut Command, input: &[u8]) -> Raw {
    let child = try_output_of(command, input, LIMIT);
    started(child, command)
}

fn started<T>(child: io::Result<T>, command: &Command) -> T {
    child.unwrap_or_else(|error| panic!("{command:?}: {error}"))
}

/// What a command gave that has `input` to read and ends after `limit` at the latest: no program that is started here outlives
/// this. The error is that it could not be started.
pub(crate) fn try_output_of(
    command: &mut Command,
    input: &[u8],
    limit: Duration,
) -> io::Result<Raw> {
    let _slot = slots::take();
    Ok(raw_of(start(command, input)?, input, limit))
}

/// Starts a command whose streams are read here.
fn start(command: &mut Command, input: &[u8]) -> io::Result<Running> {
    let stdin = if input.is_empty() {
        Stdio::null()
    } else {
        Stdio::piped()
    };
    let command = command.stdin(stdin);
    spawn(command.stdout(Stdio::piped()).stderr(Stdio::piped()))
}

/// A stream of a program, which a thread of its own reads, so the program never waits for the reader of the other one.
struct Stream {
    read: Arc<Mutex<Vec<u8>>>,
}

impl Stream {
    /// Says into `ended` that nothing more comes.
    fn read(from: Option<impl Read + Send + 'static>, ended: &Sender<()>) -> Self {
        let read = Arc::new(Mutex::new(Vec::new()));
        let ended = ended.clone();
        let Some(mut from) = from else {
            ended.send(()).unwrap();
            return Self { read };
        };
        let into = Arc::clone(&read);
        thread::spawn(move || {
            let mut room = vec![0; 0x1_0000];
            while let Ok(count @ 1..) = from.read(&mut room) {
                into.lock().unwrap().extend_from_slice(&room[..count]);
            }
            // Nobody waits any more for one that was left behind.
            ended.send(()).ok();
        });
        Self { read }
    }

    fn take(self) -> Vec<u8> {
        mem::take(&mut *self.read.lock().unwrap())
    }
}

fn raw_of(mut child: Running, input: &[u8], limit: Duration) -> Raw {
    let deadline = Instant::now() + limit;
    if let Some(mut stdin) = child.take_stdin() {
        let input = input.to_vec();
        // One that does not read it all has closed it: what it says is of itself.
        thread::spawn(move || stdin.write_all(&input).ok());
    }
    let (ended, streams) = mpsc::channel();
    let stdout = Stream::read(child.take_stdout(), &ended);
    let stderr = Stream::read(child.take_stderr(), &ended);
    let mut open = 2;
    let mut pause = Duration::from_micros(50);
    // The status, and until when its streams are waited for.
    let mut status = None;
    loop {
        if status.is_none() {
            let ended = child.try_wait();
            status = ended.map(|status| (status, Instant::now() + STREAM_LIMIT));
        }
        let now = Instant::now();
        if status.is_some_and(|(_, until)| open == 0 || now >= until) {
            break;
        }
        if now >= deadline {
            child.kill();
            break;
        }
        if open == 0 {
            // It closed both, and is about to end.
            thread::sleep(pause);
            pause = (pause * 2).min(Duration::from_millis(5));
        } else if streams.recv_timeout(Duration::from_millis(100)).is_ok() {
            open -= 1;
        }
    }
    let end = match status {
        Some((status, _)) => status.code().map_or(End::Signal, End::Status),
        None => End::Late(limit),
    };
    let mut stderr = stderr.take();
    child.take_metrics(&mut stderr);
    Raw {
        end,
        stdout: stdout.take(),
        stderr,
    }
}

pub(crate) fn run_of(raw: Raw) -> Run {
    let text = |bytes: Vec<u8>| match raw.end {
        // Its last character may be cut.
        End::Late(_) => String::from_utf8_lossy(&bytes).into_owned(),
        _ => String::from_utf8(bytes).unwrap(),
    };
    Run {
        end: raw.end,
        stdout: text(raw.stdout),
        stderr: diagnostic_paths(text(raw.stderr), MAIN_SEPARATOR_STR),
    }
}

/// The path with the common separator. A character of a name that is shown by its number keeps its backslash.
fn with_slashes(path: &str, separator: &str) -> String {
    let shown = format!("{separator}u{{");
    let names: Vec<String> = path
        .split(&shown)
        .map(|part| part.replace(separator, "/"))
        .collect();
    names.join(&shown)
}

// Source excerpts and messages can contain backslashes, including escape sequences.
fn diagnostic_paths(text: String, separator: &str) -> String {
    if separator == "/" || !text.contains(separator) {
        return text;
    }
    let mut out = String::with_capacity(text.len());
    for line in text.split_inclusive('\n') {
        if let Some((location, message)) = line.split_once(": ")
            && ["error: ", "warning: ", "note: ", "panic: "]
                .iter()
                .any(|kind| message.starts_with(kind))
        {
            out.push_str(&with_slashes(location, separator));
            out.push_str(": ");
            // A location can point at another file in the message. The compiler
            // quotes filenames and prints dependency cycles as a chain of paths.
            for (i, part) in message.split_inclusive('`').enumerate() {
                let quoted_path = i % 2 == 1
                    && part
                        .split_once(separator)
                        .is_some_and(|(first, _)| !first.is_empty() && !first.contains('/'));
                if quoted_path || part.contains(" -> ") {
                    out.push_str(&with_slashes(part, separator));
                } else {
                    out.push_str(part);
                }
            }
        } else {
            out.push_str(line);
        }
    }
    out
}

#[test]
fn only_paths_in_diagnostics_take_the_common_separator() {
    let text = "src\\main.hype:2:5: error: invalid escape `\\z`\n    panic(\"\\n\")\n";
    assert_eq!(
        diagnostic_paths(text.to_owned(), "\\"),
        "src/main.hype:2:5: error: invalid escape `\\z`\n    panic(\"\\n\")\n"
    );
    assert_eq!(diagnostic_paths(text.to_owned(), "/"), text);
    let messages = concat!(
        "src\\world.hype:1:4: error: `map` is also the module in `src\\world\\map.hype`\n",
        "package.hon: error: the package depends on itself: . -> ..\\b -> .\n",
        "C:\\a\\f: error: see `C:\\a\\some folder/files` and `src/\\u{0007}.hype`\n",
        "a\\u{202E}b\\c.hype:1:1: error: see `d\\u{202E}\\e`\n",
    );
    assert_eq!(
        diagnostic_paths(messages.to_owned(), "\\"),
        concat!(
            "src/world.hype:1:4: error: `map` is also the module in `src/world/map.hype`\n",
            "package.hon: error: the package depends on itself: . -> ../b -> .\n",
            "C:/a/f: error: see `C:/a/some folder/files` and `src/\\u{0007}.hype`\n",
            "a\\u{202E}b/c.hype:1:1: error: see `d\\u{202E}/e`\n",
        )
    );
}

/// What a run that ended by itself gives.
pub(crate) fn gave(status: i32, stdout: &str, stderr: &str) -> Run {
    Run {
        end: End::Status(status),
        stdout: String::from(stdout),
        stderr: String::from(stderr),
    }
}

/// What a run that prints `stdout` and ends well gives.
pub(crate) fn printed(stdout: &str) -> Run {
    gave(0, stdout, "")
}

/// What a run gave, as an expectation holds it: as [`whole_transcript`], less the lines of the library.
pub(crate) fn transcript(run: Run) -> String {
    whole_transcript(Run {
        stderr: without_library_lines(&run.stderr),
        ..run
    })
}

/// What a compiler or a program said, with `{repo}` for the repository's folder, and `LL:COL` for each place in a file of the
/// library: else a line that is added there changes every expectation that names one after it.
pub(crate) fn without_library_lines(said: &str) -> String {
    without_root(said)
        .split_inclusive('\n')
        .map(|line| without_library_line(line).unwrap_or_else(|| String::from(line)))
        .collect()
}

/// The line, where it starts with a place in the library: in `hype.core/src/`, or in a folder `library`.
fn without_library_line(line: &str) -> Option<String> {
    let (path, rest) = line.split_once(".hype:")?;
    let is_library = path.starts_with("hype.") || path.split('/').any(|name| name == "library");
    let (at, rest) = rest.split_once(':')?;
    let (column, rest) = rest.split_once(':')?;
    let is_place = [at, column].iter().all(|it| it.parse::<u32>().is_ok());
    (is_library && is_place).then(|| format!("{path}.hype:LL:COL:{rest}"))
}

/// What a run printed, what the compiler or the program said of how it ended, and the status.
pub(crate) fn whole_transcript(run: Run) -> String {
    let mut text = run.stdout;
    if !run.stderr.is_empty() {
        text.push_str("--- stderr\n");
        text.push_str(&run.stderr);
    }
    if !matches!(run.end, End::Status(_)) && !text.is_empty() && !text.ends_with('\n') {
        text.push('\n');
    }
    writeln!(text, "{}", run.end).unwrap();
    text
}

#[test]
fn an_expectation_has_no_line_of_the_library() {
    let said = with_root(
        "\
src/main.hype:7:13: error: a
    let x = \"hype.core/src/a.hype:1:2: b\"
hype.core/src/sync.hype:13:5: note: declared here
hype.std/src/tasks.hype:126:41: note: required by this bound
library_internals/src/main.hype:8:49: error: c
hype.core/src/sync.hype:13: d
",
    );
    let kept = "\
src/main.hype:7:13: error: a
    let x = \"hype.core/src/a.hype:1:2: b\"
hype.core/src/sync.hype:LL:COL: note: declared here
hype.std/src/tasks.hype:LL:COL: note: required by this bound
library_internals/src/main.hype:8:49: error: c
hype.core/src/sync.hype:13: d
";
    assert_eq!(without_library_lines(&said), kept);
    assert_eq!(
        transcript(gave(1, "", &said)),
        format!("--- stderr\n{kept}--- status 1\n")
    );
    assert_eq!(
        whole_transcript(gave(1, "", &said)),
        format!("--- stderr\n{said}--- status 1\n")
    );
}

/// This executable, for one test of it.
pub(crate) fn this_test(name: &str) -> Command {
    let mut command = Command::new(env::current_exe().unwrap());
    command.args(["--exact", "--ignored", "--nocapture", name]);
    command
}

#[test]
#[ignore = "`a_program_that_does_not_end_is_killed` starts it"]
fn it_sleeps() {
    let mut out = io::stdout();
    out.write_all(b"it is there\n").unwrap();
    out.flush().unwrap();
    // Unless it is the lane of the ignored tests that has it.
    if let Ok(sleep_ms) = env::var("HYPE_SLEEPS_MS") {
        thread::sleep(Duration::from_millis(sleep_ms.parse().unwrap()));
    }
}

#[test]
fn a_program_that_does_not_end_is_killed() {
    let begun = Instant::now();
    let limit = Duration::from_millis(900);
    let mut command = this_test("run::it_sleeps");
    let raw = try_output_of(command.env("HYPE_SLEEPS_MS", "60000"), b"", limit).unwrap();
    assert!(begun.elapsed() < Duration::from_secs(30));
    assert_eq!(raw.end, End::Late(limit));
    let text = transcript(run_of(raw));
    assert!(text.contains("it is there\n"), "{text}");
    assert!(text.ends_with("\n--- not ended after 900ms\n"), "{text}");
}

#[test]
fn a_program_need_not_read_what_it_is_given() {
    let raw = output_of(&mut this_test("run::it_sleeps"), &vec![b'a'; 0x10_0000]);
    assert_eq!(raw.end, End::Status(0));
    let text = String::from_utf8(raw.stdout).unwrap();
    assert!(text.contains("it is there\n"), "{text}");
}

#[cfg(unix)]
#[test]
fn a_signal_is_told_as_the_end_of_a_program() {
    let mut command = Command::new("sh");
    let raw = output_of(command.args(["-c", "printf part; kill -SEGV $$"]), b"");
    assert_eq!(raw.end, End::Signal);
    assert_eq!(transcript(run_of(raw)), "part\n--- ended by a signal\n");
}

/// Whether or not this machine has a session of systemd to ask.
#[cfg(target_os = "linux")]
#[test]
fn the_runner_of_cargo_changes_nothing_of_a_program() {
    let runner = Path::new(env!("CARGO_MANIFEST_DIR")).join(".cargo/capped.sh");
    let said = "cat; printf '[%s]' \"$@\"; echo wrong >&2; exit 7";
    let mut command = Command::new(runner);
    command.args(["sh", "-c", said, "sh", "$HOME", "%H", "a b", "", "--"]);
    let raw = output_of(&mut command, b"given ");
    assert_eq!(raw.end, End::Status(7));
    assert_eq!(raw.stdout, b"given [$HOME][%H][a b][][--]");
    assert_eq!(raw.stderr, b"wrong\n");
}
