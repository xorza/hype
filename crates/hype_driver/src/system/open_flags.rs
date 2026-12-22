use std::fs::OpenOptions;

use crate::host;
use crate::system::Errno;

/// The bits of an `open`'s flags the library sets, whose numbers each system has its own.
#[derive(Debug, Clone, Copy)]
pub(super) struct OpenFlags {
    create: u64,
    truncate: u64,
    append: u64,
    pub(super) close_on_exec: u64,
}

impl OpenFlags {
    /// The one number the two share.
    const WRITE_ONLY: u64 = 1;
    /// The rights to run a file.
    const RUN: u64 = 0o111;
    pub(super) const LINUX: Self = Self {
        create: 0x40,
        truncate: 0x200,
        append: 0x400,
        close_on_exec: 0x8_0000,
    };
    pub(super) const MACOS: Self = Self {
        create: 0x200,
        truncate: 0x400,
        append: 0x8,
        close_on_exec: 0x100_0000,
    };

    /// What `flags` opens a file to do, where each bit is one the library sets. One that is made has
    /// the rights `mode`.
    pub(super) fn read(self, flags: u64, mode: u64) -> Result<OpenOptions, Errno> {
        let has = |bit| flags & bit != 0;
        let known =
            Self::WRITE_ONLY | self.create | self.truncate | self.append | self.close_on_exec;
        if flags & !known != 0 {
            return Err(Errno::Invalid);
        }
        let is_written = has(Self::WRITE_ONLY);
        let mut options = OpenOptions::new();
        options
            .read(!is_written)
            .write(is_written && !has(self.append))
            .append(is_written && has(self.append))
            .create(has(self.create))
            .truncate(has(self.truncate));
        if mode & Self::RUN != 0 {
            host::make_program(&mut options);
        }
        Ok(options)
    }
}
