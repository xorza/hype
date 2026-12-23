//! Names of files that lie beside each other on every system.

use alloc::string::String;
use alloc::vec::Vec;

/// The names that Windows takes for devices, whatever ending follows, but `com0` to `com9` and `lpt0` to
/// `lpt9`.
const DEVICES: [&str; 4] = ["con", "prn", "aux", "nul"];

/// The paths of one tree, as
/// [Go holds a module's to](https://pkg.go.dev/golang.org/x/mod/zip#hdr-File_paths).
#[derive(Debug, Default)]
pub(crate) struct PortableNames {
    /// Each path and each folder above it.
    known: Vec<String>,
}

impl PortableNames {
    /// Adds a path, a `/` between its names. False where one of them is no name on some system, or
    /// differs from another's by its capitals alone.
    pub(crate) fn add(&mut self, path: &str) -> bool {
        if !path.split('/').all(is_portable) {
            return false;
        }
        let ends = path.match_indices('/').map(|(at, _)| at);
        for end in ends.chain([path.len()]) {
            let whole = &path[..end];
            match self.known.iter().find(|it| it.eq_ignore_ascii_case(whole)) {
                Some(known) if known != whole => return false,
                Some(_) => {}
                None => self.known.push(String::from(whole)),
            }
        }
        true
    }
}

/// Whether every system takes a file or a folder of this name.
pub(crate) fn is_portable(name: &str) -> bool {
    let is_wrong = |byte: u8| !(b' '..0x7f).contains(&byte) || b"\\:*?\"<>|".contains(&byte);
    let stem = name.split_once('.').map_or(name, |(stem, _)| stem);
    !name.is_empty()
        && !name.ends_with(['.', ' '])
        && !name.bytes().any(is_wrong)
        && !is_device(stem.trim_end())
}

/// Whether Windows takes `stem`, a name before its first `.`, for a device in every folder.
pub(crate) fn is_device(stem: &str) -> bool {
    let is_numbered = stem.len() == 4
        && stem.as_bytes()[3].is_ascii_digit()
        && ["com", "lpt"]
            .iter()
            .any(|kind| stem.as_bytes()[..3].eq_ignore_ascii_case(kind.as_bytes()));
    is_numbered || DEVICES.iter().any(|it| it.eq_ignore_ascii_case(stem))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_path_is_one_file_on_every_system() {
        let mut names = PortableNames::default();
        for (path, is_well) in [
            ("src/main.hype", true),
            ("src/parse/words.hype", true),
            ("src/Parse/more.hype", false),
            ("src/PARSE", false),
            ("SRC/other.hype", false),
            ("src/main.hype", true),
            ("console.hype", true),
            ("a/con.hype", false),
            ("a/Com1/b.hype", false),
            ("a/com10", true),
            ("a/nul .x.hype", false),
            ("a b/c-d_e+(1).hype", true),
            ("../a.hype", false),
            (".notes/a.hype", true),
            ("a./b.hype", false),
            ("a /b.hype", false),
            ("a//b.hype", false),
            ("a\\b.hype", false),
            ("c:a.hype", false),
            ("a\n.hype", false),
            ("\u{e9}.hype", false),
        ] {
            assert_eq!(names.add(path), is_well, "{path:?}");
        }
    }
}
