use core::fmt;

/// What an executable runs on.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Target {
    pub arch: Arch,
    pub os: Os,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Arch {
    Aarch64,
    X86_64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Os {
    Linux,
    Macos,
    Windows,
}

impl Arch {
    /// Every architecture, in the order declared.
    pub const ALL: [Self; 2] = [Self::Aarch64, Self::X86_64];

    const fn name(self) -> &'static str {
        match self {
            Self::Aarch64 => "aarch64",
            Self::X86_64 => "x86_64",
        }
    }
}

impl Os {
    /// Every system, in the order declared.
    pub const ALL: [Self; 3] = [Self::Linux, Self::Macos, Self::Windows];

    const fn name(self) -> &'static str {
        match self {
            Self::Linux => "linux",
            Self::Macos => "macos",
            Self::Windows => "windows",
        }
    }
}

impl Target {
    /// The target of a name, `<arch>-<os>` as [`Display`](fmt::Display) writes one:
    /// `aarch64-linux`. A pair is a target whether or not an executable is written for it
    /// yet.
    pub fn from_name(name: &str) -> Option<Self> {
        let (arch, os) = name.split_once('-')?;
        let mut archs = Arch::ALL.into_iter();
        let mut oses = Os::ALL.into_iter();
        Some(Self {
            arch: archs.find(|it| it.name() == arch)?,
            os: oses.find(|it| it.name() == os)?,
        })
    }
}

impl fmt::Display for Target {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}-{}", self.arch.name(), self.os.name())
    }
}

#[cfg(test)]
mod tests {
    use alloc::string::ToString;

    use super::*;

    #[test]
    fn a_target_is_named_by_its_architecture_and_system() {
        let linux = Target {
            arch: Arch::Aarch64,
            os: Os::Linux,
        };
        assert_eq!(linux.to_string(), "aarch64-linux");
        assert_eq!(Target::from_name("aarch64-linux"), Some(linux));
        // Every pair is a target, and every target reads as it prints.
        for arch in Arch::ALL {
            for os in Os::ALL {
                let target = Target { arch, os };
                assert_eq!(Target::from_name(&target.to_string()), Some(target));
            }
        }
        let windows = Target {
            arch: Arch::X86_64,
            os: Os::Windows,
        };
        assert_eq!(windows.to_string(), "x86_64-windows");
        for wrong in [
            "",
            "aarch64",
            "linux-aarch64",
            "aarch64-linux-gnu",
            "AArch64-linux",
            "aarch64_linux",
            "arm64-linux",
        ] {
            assert_eq!(Target::from_name(wrong), None, "{wrong}");
        }
    }
}
