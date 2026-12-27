//! The targets a program is built for, and the one of them this machine is.

use std::env::consts::{ARCH, OS};
use std::path::{Path, PathBuf};
use std::sync::LazyLock;
use std::{env, fs};

pub(crate) const WINDOWS: &str = "x86_64-windows";

/// The file signature of each target, through the machine type.
pub(crate) const TARGETS: [(&str, &[u8]); 4] = [
    (
        "aarch64-linux",
        b"\x7fELF\x02\x01\x01\0\0\0\0\0\0\0\0\0\x03\0\xb7\0",
    ),
    ("aarch64-macos", &[0xcf, 0xfa, 0xed, 0xfe, 0x0c, 0, 0, 0x01]),
    (
        "x86_64-linux",
        b"\x7fELF\x02\x01\x01\0\0\0\0\0\0\0\0\0\x03\0\x3e\0",
    ),
    // Its header is where the 32 bits at 60 say, at 64.
    (
        WINDOWS,
        b"MZ\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\
          \x40\0\0\0PE\0\0\x64\x86",
    ),
];

/// The one of [`TARGETS`] this machine is, for which it runs the cases of `tests/cases/run`: in CI each
/// target has a machine.
pub(crate) static HOST: LazyLock<&'static str> = LazyLock::new(|| {
    let host = format!("{ARCH}-{OS}");
    let found = TARGETS.into_iter().find(|&(target, _)| target == host);
    let (target, _) = found.expect("the compiler is developed on a machine it builds for");
    target
});

/// What a program for Linux that loads a library is built for to run here: this machine, and the same with musl where
/// its loader is there, as in CI. None where the system is another.
pub(crate) static LINUX_HOSTS: LazyLock<Vec<&'static str>> = LazyLock::new(|| {
    if OS != "linux" {
        return Vec::new();
    }
    let has_musl = Path::new(&format!("/lib/ld-musl-{ARCH}.so.1")).exists();
    assert!(has_musl || env::var_os("CI").is_none(), "CI has musl");
    let musl = match *HOST {
        "aarch64-linux" => "aarch64-linux-musl",
        _ => "x86_64-linux-musl",
    };
    let mut hosts = vec![*HOST];
    hosts.extend(has_musl.then_some(musl));
    hosts
});

/// The file of an executable for `target` in its folder, where no other name is given.
pub(crate) fn executable_name(name: &str, target: &str) -> String {
    if target.ends_with("windows") {
        format!("{name}.exe")
    } else {
        String::from(name)
    }
}

pub(crate) fn debug_path(path: &Path, target: &str) -> PathBuf {
    let name = path.file_name().unwrap().to_str().unwrap();
    let beside = match target.split_once('-').unwrap().1 {
        "macos" => format!("{name}.dSYM/Contents/Resources/DWARF/{name}"),
        "windows" => format!("{}.pdb", name.strip_suffix(".exe").unwrap()),
        _ => format!("{name}.debug"),
    };
    path.with_file_name(beside)
}

/// The bytes of the debug file which the compiler in Hype writes beside an executable.
pub(crate) fn debug_file(path: &Path, target: &str) -> Vec<u8> {
    let path = debug_path(path, target);
    fs::read(&path).unwrap_or_else(|error| panic!("{}: {error}", path.display()))
}

/// What the file of an executable for `target` starts with.
pub(crate) fn mark(target: &str) -> &'static [u8] {
    TARGETS.into_iter().find(|&(of, _)| of == target).unwrap().1
}

/// The bytes of an executable at a path: a file that starts with its format's mark.
pub(crate) fn executable(path: &Path, mark: &[u8]) -> Vec<u8> {
    let file = fs::read(path).unwrap_or_else(|error| panic!("{}: {error}", path.display()));
    assert!(file.starts_with(mark), "{}", path.display());
    file
}
