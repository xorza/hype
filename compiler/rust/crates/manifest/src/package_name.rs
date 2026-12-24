use alloc::string::String;

use crate::portable_name::is_device;

/// The name a package declares in its manifest, `mona.game`: an owner, then the package. It
/// is what the package is, wherever it is fetched from.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PackageName {
    text: String,
    /// Where the package's part starts in `text`, after the dot.
    package_start: usize,
}

impl PackageName {
    /// The most bytes a part has.
    const PART_BYTES_MAX: usize = 32;

    /// The name written as `text`, which is one where it is two parts with a dot between.
    pub fn new(text: &str) -> Option<Self> {
        let (owner, package) = text.split_once('.')?;
        (Self::is_part(owner) && Self::is_part(package)).then(|| Self {
            text: String::from(text),
            package_start: owner.len() + 1,
        })
    }

    /// Whether `text` is an owner or a package: a lowercase letter, then lowercase letters,
    /// digits and `_`, and no name of a device: files are named by it on every system. No two names
    /// differ by their letters' case alone, so no two are one name to a file system that does not
    /// tell the cases apart.
    pub(crate) fn is_part(text: &str) -> bool {
        let bytes = text.as_bytes();
        bytes.len() <= Self::PART_BYTES_MAX
            && bytes.first().is_some_and(u8::is_ascii_lowercase)
            && !is_device(text)
            && bytes
                .iter()
                .all(|&byte| byte.is_ascii_lowercase() || byte.is_ascii_digit() || byte == b'_')
    }

    /// The whole name, as the manifest writes it.
    pub fn text(&self) -> &str {
        &self.text
    }

    /// The package's part, which names its executable.
    pub fn package(&self) -> &str {
        &self.text[self.package_start..]
    }
}

#[cfg(test)]
mod tests {
    use alloc::format;

    use super::*;

    #[test]
    fn a_name_is_an_owner_and_a_package() {
        let package = |text: &str| PackageName::new(text).map(|name| String::from(name.package()));
        assert_eq!(package("mona.game").as_deref(), Some("game"));
        assert_eq!(package("hype.std").as_deref(), Some("std"));
        assert_eq!(package("a.b").as_deref(), Some("b"));
        assert_eq!(package("console.com10").as_deref(), Some("com10"));
        assert_eq!(package("m0_na.game_2d").as_deref(), Some("game_2d"));
        // 32 bytes a part, and no more.
        let longest = "a".repeat(32);
        assert_eq!(
            package(&format!("{longest}.{longest}")),
            Some(longest.clone())
        );
        assert_eq!(package(&format!("{longest}a.game")), None);
        assert_eq!(package(&format!("mona.{longest}a")), None);
        // Nothing, one part, three, and a part that is empty.
        for text in ["", "game", "mona.game.extra", ".game", "mona.", "."] {
            assert_eq!(package(text), None, "{text:?}");
        }
        // A part starts with a letter, and holds no capital, no `-`, no space, no `/`, no
        // escape and no letter outside ASCII.
        let wrong = [
            "2d.game",
            "mona._game",
            "_.game",
            "Mona.game",
            "mona.Game",
            "mona.my-game",
            "mona.my game",
            " mona.game",
            "mona.game ",
            "mona/x.game",
            "mona.ga/me",
            "mona.g\\x61me",
            "mona.jeu_d\u{e9}",
            // Windows takes each for a device.
            "mona.nul",
            "con.game",
        ];
        for text in wrong {
            assert_eq!(package(text), None, "{text:?}");
        }
    }
}
