use std::fs::{self, OpenOptions};
use std::io;
use std::path::Path;

pub(super) const fn make_program(_: &mut OpenOptions) {}

pub(super) fn write_executable(path: &Path, bytes: &[u8]) -> io::Result<()> {
    fs::write(path, bytes)
}
