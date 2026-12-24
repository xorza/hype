//! The system calls of Linux.

use std::io::Write;
use std::path::{Path, PathBuf};
use std::time::SystemTime;

use sema::{ExternArg, ExternResult, Machine, Value};
use syntax::IntType;
use target::Arch;

use crate::host;
use crate::system::open_flags::OpenFlags;
use crate::system::{Errno, System, Unanswered, UnixTime};

/// A system call of Linux the interpreter answers.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum LinuxCall {
    Mkdirat,
    Unlinkat,
    Openat,
    Close,
    Getdents64,
    Read,
    Write,
    Readlinkat,
    Statx,
    ClockGettime,
}

impl LinuxCall {
    /// The call of a number: on aarch64 by `asm-generic/unistd.h`, and on x86-64 by
    /// `asm/unistd_64.h`.
    const fn find(arch: Arch, number: u64) -> Option<Self> {
        Some(match (arch, number) {
            (Arch::Aarch64, 34) | (Arch::X86_64, 258) => Self::Mkdirat,
            (Arch::Aarch64, 35) | (Arch::X86_64, 263) => Self::Unlinkat,
            (Arch::Aarch64, 56) | (Arch::X86_64, 257) => Self::Openat,
            (Arch::Aarch64, 57) | (Arch::X86_64, 3) => Self::Close,
            (Arch::Aarch64, 61) | (Arch::X86_64, 217) => Self::Getdents64,
            (Arch::Aarch64, 63) | (Arch::X86_64, 0) => Self::Read,
            (Arch::Aarch64, 64) | (Arch::X86_64, 1) => Self::Write,
            (Arch::Aarch64, 78) | (Arch::X86_64, 267) => Self::Readlinkat,
            (Arch::Aarch64, 291) | (Arch::X86_64, 332) => Self::Statx,
            (Arch::Aarch64, 113) | (Arch::X86_64, 228) => Self::ClockGettime,
            _ => return None,
        })
    }
}

impl<W: Write> System<'_, W> {
    /// What a path is relative to where Linux is told so: the program's own folder.
    const AT_FDCWD: i64 = -100;
    /// Of macOS too.
    pub(super) const CLOCK_REALTIME: u64 = 0;
    const CLOCK_MONOTONIC: u64 = 1;
    const O_PATH: u64 = 0x20_0000;

    /// Linux's system calls. One that fails gives its error's number below zero.
    pub(super) fn syscall(
        &mut self,
        machine: &mut Machine,
        arch: Arch,
        args: &[ExternArg],
    ) -> Result<ExternResult, Unanswered> {
        let &[number, a, b, c, d, e, ..] = args else {
            unreachable!("a system call takes its number and six words");
        };
        let call = LinuxCall::find(arch, Self::number(number)?).ok_or(Unanswered::Unknown)?;
        let given = match call {
            LinuxCall::Openat => {
                let (flags, mode) = (Self::number(c)?, Self::number(d)?);
                Self::path_at(machine, a, b).and_then(|path| self.openat(arch, path, flags, mode))
            }
            LinuxCall::Mkdirat => {
                Self::path_at(machine, a, b).and_then(|path| Ok(Self::make_folder(&path)?))
            }
            // With a flag it takes a folder away, which this does not.
            LinuxCall::Unlinkat if Self::number(c)? != 0 => return Err(Unanswered::Unknown),
            LinuxCall::Unlinkat => {
                Self::path_at(machine, a, b).and_then(|path| Ok(Self::remove(&path)?))
            }
            LinuxCall::Readlinkat => {
                let len = Self::number(d)?;
                Self::path_at(machine, a, b).and_then(|link| self.readlink(machine, &link, c, len))
            }
            LinuxCall::Statx => {
                Self::path_at(machine, a, b).and_then(|path| Self::statx(machine, &path, e))
            }
            LinuxCall::Getdents64 => self.getdents(machine, Self::number(a)?, b, Self::number(c)?),
            LinuxCall::Close => self.close(Self::number(a)?),
            LinuxCall::Read => self.read(machine, Self::number(a)?, b, Self::number(c)?),
            LinuxCall::Write => self.write(machine, Self::number(a)?, b, Self::number(c)?),
            LinuxCall::ClockGettime => self.clock(machine, Self::number(a)?, b),
        };
        let bits = match given {
            Ok(given) => given,
            Err(Unanswered::Failed(errno)) => (-i64::from(errno as u16)).cast_unsigned(),
            Err(why) => return Err(why),
        };
        Ok(ExternResult::Value(Value::Int {
            ty: IntType::Isize,
            bits,
        }))
    }

    /// The path of a call that says which folder it is relative to.
    fn path_at(machine: &Machine, from: ExternArg, at: ExternArg) -> Result<PathBuf, Unanswered> {
        if Self::number(from)?.cast_signed() != Self::AT_FDCWD {
            return Err(Errno::BadFile.into());
        }
        Self::path(machine, at)
    }

    fn openat(
        &mut self,
        arch: Arch,
        path: PathBuf,
        flags: u64,
        mode: u64,
    ) -> Result<u64, Unanswered> {
        let folder = match arch {
            Arch::Aarch64 => 0x4000,
            Arch::X86_64 => 0x1_0000,
        };
        let flags = flags & !OpenFlags::LINUX.close_on_exec;
        Ok(if flags == Self::O_PATH {
            self.open_path(path)?
        } else if flags == folder || flags == 0 && path.is_dir() {
            self.open_folder(&path)?
        } else {
            self.open(&path, &OpenFlags::LINUX.read(flags, mode)?)?
        })
    }

    /// Writes a `struct statx`: of it the kind, the size and the time of the last change.
    fn statx(machine: &mut Machine, path: &Path, into: ExternArg) -> Result<u64, Unanswered> {
        let info = Self::info(path)?;
        let mut bytes = [0; 256];
        bytes[28..30].copy_from_slice(&info.mode.to_le_bytes());
        bytes[40..48].copy_from_slice(&info.size.to_le_bytes());
        bytes[112..120].copy_from_slice(&info.modified.s.to_le_bytes());
        bytes[120..124].copy_from_slice(&info.modified.ns.to_le_bytes());
        machine.fill(Self::pointer(into)?, &bytes)?;
        Ok(0)
    }

    /// What the link of an open file in `/proc` says, which is the one the library reads.
    fn readlink(
        &mut self,
        machine: &mut Machine,
        link: &Path,
        into: ExternArg,
        len: u64,
    ) -> Result<u64, Unanswered> {
        let number = link
            .to_str()
            .and_then(|it| it.strip_prefix("/proc/self/fd/"));
        let number = number
            .and_then(|it| it.parse().ok())
            .ok_or(Errno::Invalid)?;
        let real = Self::real_path(self.asked_path(number)?)?;
        let mut real = host::path_to_posix(&real).into_bytes();
        real.truncate(usize::try_from(len).unwrap_or(usize::MAX));
        machine.fill(Self::pointer(into)?, &real)?;
        Ok(u64::try_from(real.len()).expect("a `usize` is 64 bits at most"))
    }

    /// Fills `into` with as many `linux_dirent64` as fit.
    fn getdents(
        &mut self,
        machine: &mut Machine,
        folder: u64,
        into: ExternArg,
        len: u64,
    ) -> Result<u64, Unanswered> {
        let names = self.folder(folder)?;
        let mut entries: Vec<u8> = Vec::new();
        while let Some(name) = names.peek() {
            // Two numbers, its length, its kind, and the name with a zero, to a multiple of 8.
            let size = (19 + name.len() + 1).next_multiple_of(8);
            let end = entries.len() + size;
            if u64::try_from(end).is_ok_and(|end| end > len) {
                break;
            }
            let start = entries.len();
            entries.extend([0; 16]);
            entries.extend(
                u16::try_from(size)
                    .map_err(|_| Errno::Invalid)?
                    .to_le_bytes(),
            );
            entries.push(0);
            entries.extend(name);
            entries.resize(start + size, 0);
            names.next += 1;
        }
        if entries.is_empty() {
            // One there is that does not fit is an error of the library's.
            return if names.peek().is_none() {
                Ok(0)
            } else {
                Err(Errno::Invalid.into())
            };
        }
        machine.fill(Self::pointer(into)?, &entries)?;
        Ok(u64::try_from(entries.len()).expect("a `usize` is 64 bits at most"))
    }

    /// Writes a `timespec` of the clock at `into`: its seconds, then the nanoseconds past them.
    fn clock(&self, machine: &mut Machine, clock: u64, into: ExternArg) -> Result<u64, Unanswered> {
        const NS_PER_S: u64 = 1_000_000_000;
        let (s, ns) = match clock {
            Self::CLOCK_MONOTONIC => {
                let now_ns = self.now_ns();
                (now_ns / NS_PER_S, now_ns % NS_PER_S)
            }
            Self::CLOCK_REALTIME => {
                let now = UnixTime::from(SystemTime::now());
                (now.s.cast_unsigned(), u64::from(now.ns))
            }
            _ => return Err(Errno::Invalid.into()),
        };
        let mut time = [0; 16];
        time[..8].copy_from_slice(&s.to_le_bytes());
        time[8..].copy_from_slice(&ns.to_le_bytes());
        machine.fill(Self::pointer(into)?, &time)?;
        Ok(0)
    }
}
