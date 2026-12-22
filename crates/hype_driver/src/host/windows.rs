use std::fs::{self, OpenOptions};
use std::io;
use std::path::{Path, PathBuf};

pub(super) fn path_from_posix(path: &str) -> PathBuf {
    let of_drive = path
        .strip_prefix('/')
        .filter(|rest| starts_with_drive(rest));
    PathBuf::from(of_drive.unwrap_or(path))
}

pub(super) fn path_to_posix(path: &str) -> String {
    if starts_with_drive(path) {
        format!("/{}", path.replace('\\', "/"))
    } else {
        path.to_owned()
    }
}

/// Whether a path is from the root of a drive: `C:\` or `C:/`.
const fn starts_with_drive(path: &str) -> bool {
    matches!(path.as_bytes(), [drive, b':', b'\\' | b'/', ..] if drive.is_ascii_alphabetic())
}

pub(crate) const fn make_program(_: &mut OpenOptions) {}

pub(super) fn write_executable(path: &Path, bytes: &[u8]) -> io::Result<()> {
    fs::write(path, bytes)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_path_of_a_drive_is_absolute_to_the_other_systems() {
        assert_eq!(path_to_posix(r"D:\a\b.txt"), "/D:/a/b.txt");
        assert_eq!(path_from_posix("/D:/a/b.txt"), PathBuf::from("D:/a/b.txt"));
        // Neither is of a drive.
        assert_eq!(path_to_posix(r"\\server\a"), r"\\server\a");
        assert_eq!(path_from_posix("/a/b.txt"), PathBuf::from("/a/b.txt"));
        assert_eq!(path_from_posix("a/D:/b.txt"), PathBuf::from("a/D:/b.txt"));
    }
}
