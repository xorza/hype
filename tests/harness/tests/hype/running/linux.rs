use std::fs;
use std::process::Child;
use std::time::Duration;

use harness::metrics::Cost;

use crate::running::Ended;

/// The clock of `/proc/<pid>/stat` ticks so many times a second on every architecture: `USER_HZ`.
const TICKS_PER_S: u64 = 100;

/// What [`/proc/<pid>`](https://www.man7.org/linux/man-pages/man5/proc_pid_io.5.html) says of a program that has ended and is not
/// waited for: of itself, and of those it waited for. The time is told down to a tick, so many short runs took more than their sum.
pub(super) fn of(child: &Child) -> Ended {
    let of = |file: &str| {
        let path = format!("/proc/{}/{file}", child.id());
        fs::read_to_string(&path).unwrap_or_else(|error| panic!("{path}: {error}"))
    };
    let stat = of("stat");
    // Its name stands in parentheses, and may have any character.
    let (_, stat) = stat.rsplit_once(") ").unwrap();
    let mut stat = stat.split(' ');
    if stat.next() != Some("Z") {
        return Ended::No;
    }
    // From the 14th field of the file on: in its own code and the system's, and the same of those it waited for.
    let ticks: u64 = stat
        .skip(10)
        .take(4)
        .map(|it| it.parse::<u64>().unwrap())
        .sum();
    let io = of("io");
    let bytes = |name: &str| {
        let mut lines = io.lines().filter_map(|line| line.split_once(": "));
        let (_, count) = lines.find(|(of, _)| *of == name).unwrap();
        count.parse::<u64>().unwrap()
    };
    Ended::Yes(Some(Cost {
        cpu: Duration::from_millis(ticks * 1000 / TICKS_PER_S),
        read_bytes: bytes("rchar"),
        written_bytes: bytes("wchar"),
        // It may have removed what another wrote.
        disk_bytes: bytes("write_bytes").saturating_sub(bytes("cancelled_write_bytes")),
    }))
}
