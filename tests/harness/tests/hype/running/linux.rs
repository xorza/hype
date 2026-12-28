use std::process::Child;
use std::time::Duration;
use std::{fs, io};

use harness::metrics::{Bytes, Cost};

/// The clock of `/proc/<pid>/stat` ticks so many times a second on every architecture: `USER_HZ`.
const TICKS_PER_S: u64 = 100;

/// Whether it has ended, before it is waited for.
pub(super) fn may_have_ended(child: &Child) -> bool {
    stat(child)[0] == "Z"
}

/// What [`/proc/<pid>`](https://www.man7.org/linux/man-pages/man5/proc_pid_io.5.html) says of a program that has ended and is not
/// waited for: of itself, and of those it waited for. The time is told down to a tick, so many short runs took more than their sum.
#[expect(clippy::unnecessary_wraps, reason = "another system tells nothing")]
pub(super) fn of(child: &Child) -> Option<Cost> {
    // From the 14th field of the file on: in its own code and the system's, and the same of those it waited for.
    let ticks: u64 = stat(child)[11..15]
        .iter()
        .map(|it| it.parse::<u64>().unwrap())
        .sum();
    Some(Cost {
        cpu: Duration::from_millis(ticks * 1000 / TICKS_PER_S),
        bytes: bytes(child),
    })
}

/// The fields of its `stat` from the third on, which is its state.
fn stat(child: &Child) -> Vec<String> {
    let path = format!("/proc/{}/stat", child.id());
    let stat = fs::read_to_string(&path).unwrap_or_else(|error| panic!("{path}: {error}"));
    // Its name stands in parentheses, and may have any character.
    let (_, stat) = stat.rsplit_once(") ").unwrap();
    stat.split(' ').map(String::from).collect()
}

/// `None` where the kernel tells it of a program that has ended to root alone, as Ubuntu's 7.0 does.
fn bytes(child: &Child) -> Option<Bytes> {
    let path = format!("/proc/{}/io", child.id());
    let io = match fs::read_to_string(&path) {
        Ok(io) => io,
        Err(error) if error.kind() == io::ErrorKind::PermissionDenied => return None,
        Err(error) => panic!("{path}: {error}"),
    };
    let bytes = |name: &str| {
        let mut lines = io.lines().filter_map(|line| line.split_once(": "));
        let (_, count) = lines.find(|(of, _)| *of == name).unwrap();
        count.parse::<u64>().unwrap()
    };
    Some(Bytes {
        read_bytes: bytes("rchar"),
        written_bytes: bytes("wchar"),
        // It may have removed what another wrote.
        disk_bytes: bytes("write_bytes").saturating_sub(bytes("cancelled_write_bytes")),
    })
}
