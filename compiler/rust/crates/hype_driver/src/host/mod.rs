//! The machine `bootstrap` runs on: the one place that asks what it is, and that does what
//! systems do apart. A system's own way is a file here, with the same functions.

use std::env::consts::{ARCH, OS};
use std::io;
use std::path::{Path, PathBuf};

use hype_target::Target;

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

/// This machine's path for one that a Linux or a macOS program names: [`path_to_posix`] undone.
pub(crate) fn path_from_posix(path: &str) -> PathBuf {
    system::path_from_posix(path)
}

/// A path from this machine's root as a Linux or a macOS program can take it. Where that root is
/// a drive's, it is `/C:/folder`, as a [file URL](https://www.rfc-editor.org/rfc/rfc8089#appendix-E.2)
/// has it: from `/`, as each absolute path of theirs, and no other path's.
pub(crate) fn path_to_posix(path: &str) -> String {
    system::path_to_posix(path)
}

/// Has the file that `options` makes be one a program is run from, where a system marks such files.
///
/// Named and not called, as a function that calls it could be `const` on one system alone.
pub(crate) use system::make_program;

/// Writes a file a system of this kind would run, in place of one already there. Where a
/// system marks such files, it is marked: Windows has no mark.
pub(crate) fn write_executable(path: &Path, bytes: &[u8]) -> io::Result<()> {
    system::write_executable(path, bytes)
}
