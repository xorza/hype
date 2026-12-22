use std::fs::{self, OpenOptions};
use std::io::{self, Write};
use std::os::unix::fs::OpenOptionsExt;
use std::path::{Path, PathBuf};

pub(super) fn path_from_posix(path: &str) -> PathBuf {
    PathBuf::from(path)
}

pub(super) fn path_to_posix(path: &str) -> String {
    path.to_owned()
}

/// Everyone may run it, less what the user's mask takes away.
pub(super) fn make_program(options: &mut OpenOptions) {
    options.mode(0o777);
}

pub(super) fn write_executable(path: &Path, bytes: &[u8]) -> io::Result<()> {
    // A new file, as a linker writes one: an old one keeps its mode, and cannot be written
    // while it runs.
    match fs::remove_file(path) {
        Err(error) if error.kind() != io::ErrorKind::NotFound => return Err(error),
        Ok(()) | Err(_) => {}
    }
    let mut options = OpenOptions::new();
    options.write(true).create_new(true);
    make_program(&mut options);
    options.open(path)?.write_all(bytes)
}
