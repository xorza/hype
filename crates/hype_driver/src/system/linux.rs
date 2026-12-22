//! The system calls of Linux.

use std::io::Write;

use hype_sema::{ExternArg, ExternResult, Machine, Value};
use hype_syntax::IntType;
use hype_target::Arch;

use crate::system::open_flags::OpenFlags;
use crate::system::{Errno, System, Unanswered};

/// A system call of Linux the interpreter answers.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum LinuxCall {
    Openat,
    Close,
    Read,
    Write,
    ClockGettime,
}

impl LinuxCall {
    /// The call of a number: on aarch64 by `asm-generic/unistd.h`, and on x86-64 by
    /// `asm/unistd_64.h`.
    const fn find(arch: Arch, number: u64) -> Option<Self> {
        Some(match (arch, number) {
            (Arch::Aarch64, 56) | (Arch::X86_64, 257) => Self::Openat,
            (Arch::Aarch64, 57) | (Arch::X86_64, 3) => Self::Close,
            (Arch::Aarch64, 63) | (Arch::X86_64, 0) => Self::Read,
            (Arch::Aarch64, 64) | (Arch::X86_64, 1) => Self::Write,
            (Arch::Aarch64, 113) | (Arch::X86_64, 228) => Self::ClockGettime,
            _ => return None,
        })
    }
}

impl<W: Write> System<'_, W> {
    /// What a path is relative to where Linux is told so: the program's own folder.
    const AT_FDCWD: i64 = -100;
    const CLOCK_MONOTONIC: u64 = 1;

    /// Linux's system calls. One that fails gives its error's number below zero.
    pub(super) fn syscall(
        &mut self,
        machine: &mut Machine,
        arch: Arch,
        args: &[ExternArg],
    ) -> Result<ExternResult, Unanswered> {
        let &[number, a, b, c, ..] = args else {
            unreachable!("a system call takes its number and six words");
        };
        let call = LinuxCall::find(arch, Self::number(number)?).ok_or(Unanswered::Unknown)?;
        let given = match call {
            LinuxCall::Openat => {
                if Self::number(a)?.cast_signed() == Self::AT_FDCWD {
                    let flags = Self::number(c)?;
                    self.open_by(machine, b, OpenFlags::LINUX, flags)
                } else {
                    Err(Errno::BadFile.into())
                }
            }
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

    /// Writes a `timespec` of the clock at `into`: its seconds, then the nanoseconds past them.
    fn clock(&self, machine: &mut Machine, clock: u64, into: ExternArg) -> Result<u64, Unanswered> {
        const NS_PER_S: u64 = 1_000_000_000;
        if clock != Self::CLOCK_MONOTONIC {
            return Err(Errno::Invalid.into());
        }
        let now_ns = self.now_ns();
        let mut time = [0; 16];
        time[..8].copy_from_slice(&(now_ns / NS_PER_S).to_le_bytes());
        time[8..].copy_from_slice(&(now_ns % NS_PER_S).to_le_bytes());
        machine.fill(Self::pointer(into)?, &time)?;
        Ok(0)
    }
}
