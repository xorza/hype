//! The machine `hype` runs on: the one place that asks what it is, and that does what
//! systems do apart. A system's own way is a file here, with the same functions.

use std::env::consts::{ARCH, OS};
use std::io;
use std::path::Path;

use hyperion_link::Target;

#[cfg(unix)]
mod unix;
#[cfg(unix)]
use unix as system;
#[cfg(windows)]
mod windows;
#[cfg(windows)]
use windows as system;

/// What this machine is, where it is a target the compiler names.
pub(crate) fn target() -> Option<Target> {
    Target::from_name(&format!("{ARCH}-{OS}"))
}

/// Writes a file a system of this kind would run, in place of one already there. Where a
/// system marks such files, it is marked: Windows has no mark.
pub(crate) fn write_executable(path: &Path, bytes: &[u8]) -> io::Result<()> {
    system::write_executable(path, bytes)
}
