use std::fs;
use std::io;
use std::path::Path;

pub(super) fn write_executable(path: &Path, bytes: &[u8]) -> io::Result<()> {
    fs::write(path, bytes)
}
