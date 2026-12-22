//! What `hype interpret` answers a program that asks its system: the calls the standard library
//! makes, with this machine's own files and clock, whatever it is.

use std::fs::{File, OpenOptions};
use std::io::{self, ErrorKind, Read, Write};
use std::path::Path;
use std::time::Instant;

use hype_sema::{
    Arity, ExternArg, ExternCall, ExternPointer, ExternResult, Machine, Program, Undefined, Value,
};
use hype_syntax::{BitWidth, IntType, Signedness};
use hype_target::Os;

use crate::error::InterpretError;

/// The system a run in the interpreter is given.
#[derive(Debug)]
pub(crate) struct System<'w, W> {
    /// The standard output.
    out: &'w mut W,
    /// The files the program has open, each by its number less [`System::FILES_START`].
    files: Vec<Option<File>>,
    /// Where the program's clock starts.
    started: Instant,
    /// Where macOS's library keeps the number of the last error, in the program's memory.
    errno: ExternPointer,
    /// What a read fills before the program's memory: a buffer.
    room: Vec<u8>,
}

/// Why the system does not do a call: what Linux and macOS both number so.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[repr(u16)]
enum Errno {
    NotPermitted = 1,
    NotFound = 2,
    Io = 5,
    BadFile = 9,
    NoAccess = 13,
    BadAddress = 14,
    Exists = 17,
    NotAFolder = 20,
    IsAFolder = 21,
    Invalid = 22,
    TooManyFiles = 24,
    NoSpace = 28,
}

/// Why a call has no answer.
#[derive(Debug)]
enum Unanswered {
    /// The system says no, and the program is told.
    Failed(Errno),
    /// The call is not in the table, by its name, its number or its types.
    Unknown,
    /// The program lent it memory it has not.
    Undefined(Undefined),
    /// The standard output takes no more.
    Output(io::Error),
}

impl From<Errno> for Unanswered {
    fn from(errno: Errno) -> Self {
        Self::Failed(errno)
    }
}

impl From<Undefined> for Unanswered {
    fn from(what: Undefined) -> Self {
        Self::Undefined(what)
    }
}

impl From<io::Error> for Errno {
    /// By the kind of the error, as the machine's own numbers are another system's.
    fn from(error: io::Error) -> Self {
        match error.kind() {
            ErrorKind::NotFound => Self::NotFound,
            ErrorKind::PermissionDenied => Self::NoAccess,
            ErrorKind::AlreadyExists => Self::Exists,
            ErrorKind::NotADirectory => Self::NotAFolder,
            ErrorKind::IsADirectory => Self::IsAFolder,
            ErrorKind::InvalidInput => Self::Invalid,
            ErrorKind::StorageFull => Self::NoSpace,
            ErrorKind::ReadOnlyFilesystem => Self::NotPermitted,
            _ => Self::Io,
        }
    }
}

/// The bits of an `open`'s flags the library sets, whose numbers each system has its own.
#[derive(Debug, Clone, Copy)]
struct OpenFlags {
    create: u64,
    truncate: u64,
    append: u64,
    close_on_exec: u64,
}

impl OpenFlags {
    /// The one number the two share.
    const WRITE_ONLY: u64 = 1;
    const LINUX: Self = Self {
        create: 0x40,
        truncate: 0x200,
        append: 0x400,
        close_on_exec: 0x8_0000,
    };
    const MACOS: Self = Self {
        create: 0x200,
        truncate: 0x400,
        append: 0x8,
        close_on_exec: 0x100_0000,
    };

    /// What `flags` opens a file to do, where each bit is one the library sets.
    fn read(self, flags: u64) -> Result<OpenOptions, Errno> {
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
        Ok(options)
    }
}

impl<'w, W: Write> System<'w, W> {
    /// The first number a file gets: the standard streams have those below.
    const FILES_START: u64 = 3;
    /// As many files as Linux lets a process have open, where nobody says another number.
    const FILES_MAX: usize = 1024;
    /// The most bytes one read gives: a system may give fewer than are asked for.
    const READ_MAX: u64 = 1 << 20;
    /// What a path is relative to where Linux is told so: the program's own folder.
    const AT_FDCWD: i64 = -100;
    const CLOCK_MONOTONIC: u64 = 1;
    const CLOCK_UPTIME_RAW: u64 = 8;

    /// The system of the run `machine` is about to begin.
    pub(crate) fn new(out: &'w mut W, machine: &mut Machine) -> Self {
        let errno = machine.give(&[0; 4], 4);
        Self {
            out,
            files: Vec::new(),
            started: Instant::now(),
            errno: errno.expect("a heap that holds nothing has room"),
            room: Vec::new(),
        }
    }

    /// Answers `call`, which `machine` waits for.
    pub(crate) fn answer(
        &mut self,
        program: &Program,
        machine: &mut Machine,
        call: ExternCall,
    ) -> Result<ExternResult, InterpretError> {
        let args = machine.args().to_vec();
        let answered = match call {
            ExternCall::Syscall => self.syscall(machine, &args),
            ExternCall::Function { callee } => {
                let name = program.name(callee);
                match (program.target().os, program.arity(callee)) {
                    (_, Arity::Fixed) if name.starts_with("debug_") => {
                        self.debug(program, machine, name, &args)
                    }
                    (Os::Macos, arity) => self.library(program, machine, name, arity, &args),
                    _ => Err(Unanswered::Unknown),
                }
            }
        };
        answered.map_err(|why| match why {
            Unanswered::Failed(_) => unreachable!("each system's failure is a result"),
            Unanswered::Undefined(what) => InterpretError::Undefined {
                what,
                at: machine.waits_at(program),
            },
            Unanswered::Output(error) => InterpretError::Output(error),
            Unanswered::Unknown => match (call, args.first()) {
                (ExternCall::Function { callee }, _) => InterpretError::NoExtern { callee },
                (ExternCall::Syscall, Some(&ExternArg::Value(Value::Int { bits, .. }))) => {
                    InterpretError::NoSyscall { number: bits }
                }
                (ExternCall::Syscall, _) => InterpretError::Undefined {
                    what: Undefined::PointerRead,
                    at: machine.waits_at(program),
                },
            },
        })
    }

    /// The functions a program prints with that names no library: `debug_i64(x: i64)` and
    /// `debug_str(s: &Str)`.
    fn debug(
        &mut self,
        program: &Program,
        machine: &Machine,
        name: &str,
        args: &[ExternArg],
    ) -> Result<ExternResult, Unanswered> {
        const I64: IntType = IntType::Bits {
            signedness: Signedness::Signed,
            width: BitWidth::new(64).unwrap(),
        };
        let result = ExternResult::Value(Value::Unit);
        if !machine.waits_for(program, result) {
            return Err(Unanswered::Unknown);
        }
        let written = match (name, args) {
            ("debug_i64", &[ExternArg::Value(Value::Int { ty: I64, bits })]) => {
                writeln!(self.out, "{}", bits.cast_signed())
            }
            ("debug_str", &[ExternArg::Text(text)]) => {
                let text = machine.text(text);
                self.out
                    .write_all(text)
                    .and_then(|()| self.out.write_all(b"\n"))
            }
            _ => return Err(Unanswered::Unknown),
        };
        written.map_err(Unanswered::Output)?;
        Ok(result)
    }

    /// Linux's system calls on aarch64, by the numbers of `asm-generic/unistd.h`. One that
    /// fails gives its error's number below zero.
    fn syscall(
        &mut self,
        machine: &mut Machine,
        args: &[ExternArg],
    ) -> Result<ExternResult, Unanswered> {
        let &[number, a, b, c, ..] = args else {
            unreachable!("a system call takes its number and six words");
        };
        let given = match Self::number(number)? {
            56 => {
                if Self::number(a)?.cast_signed() == Self::AT_FDCWD {
                    let flags = Self::number(c)?;
                    self.open(machine, b, OpenFlags::LINUX, flags)
                } else {
                    Err(Errno::BadFile.into())
                }
            }
            57 => self.close(Self::number(a)?),
            63 => self.read(machine, Self::number(a)?, b, Self::number(c)?),
            64 => self.write(machine, Self::number(a)?, b, Self::number(c)?),
            113 => self.clock(machine, Self::number(a)?, b),
            _ => return Err(Unanswered::Unknown),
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

    /// The functions of macOS's library, by name. One that fails gives -1, and its error's
    /// number is where `__error` says.
    fn library(
        &mut self,
        program: &Program,
        machine: &mut Machine,
        name: &str,
        arity: Arity,
        args: &[ExternArg],
    ) -> Result<ExternResult, Unanswered> {
        const I32: IntType = IntType::Bits {
            signedness: Signedness::Signed,
            width: BitWidth::new(32).unwrap(),
        };
        const U64: IntType = IntType::Bits {
            signedness: Signedness::Unsigned,
            width: BitWidth::new(64).unwrap(),
        };
        if (name, arity, args) == ("__error", Arity::Fixed, &[]) {
            return Ok(ExternResult::Pointer(self.errno));
        }
        let ty = match (name, arity) {
            ("clock_gettime_nsec_np", Arity::Fixed) => U64,
            ("close", Arity::Fixed) | ("open", Arity::Variadic) => I32,
            ("read" | "write", Arity::Fixed) => IntType::Isize,
            _ => return Err(Unanswered::Unknown),
        };
        if !machine.waits_for(program, ExternResult::Value(Value::Int { ty, bits: 0 })) {
            return Err(Unanswered::Unknown);
        }
        let given = match (name, args) {
            ("clock_gettime_nsec_np", &[clock]) => {
                let is_known = Self::number(clock)? == Self::CLOCK_UPTIME_RAW;
                // As the library gives where it has no such clock.
                Ok(if is_known { self.now_ns() } else { 0 })
            }
            ("close", &[file]) => self.close(Self::number(file)?),
            ("open", &[path, flags, ..]) => {
                self.open(machine, path, OpenFlags::MACOS, Self::number(flags)?)
            }
            ("read", &[file, into, len]) => {
                self.read(machine, Self::number(file)?, into, Self::number(len)?)
            }
            ("write", &[file, from, len]) => {
                self.write(machine, Self::number(file)?, from, Self::number(len)?)
            }
            _ => return Err(Unanswered::Unknown),
        };
        let bits = match given {
            Ok(given) => given,
            Err(Unanswered::Failed(errno)) => {
                machine.fill(self.errno, &u32::from(errno as u16).to_le_bytes())?;
                u64::MAX
            }
            Err(why) => return Err(why),
        };
        Ok(ExternResult::Value(Value::Int { ty, bits }))
    }

    /// The bits of a number a call is given.
    const fn number(arg: ExternArg) -> Result<u64, Unanswered> {
        match arg {
            ExternArg::Value(Value::Int { bits, .. }) => Ok(bits),
            _ => Err(Unanswered::Unknown),
        }
    }

    /// The memory a call is lent, of a byte or more.
    fn pointer(arg: ExternArg) -> Result<ExternPointer, Unanswered> {
        match arg {
            ExternArg::Pointer(at) => Ok(at),
            _ => Err(Errno::BadAddress.into()),
        }
    }

    fn open(
        &mut self,
        machine: &Machine,
        path: ExternArg,
        flags: OpenFlags,
        given: u64,
    ) -> Result<u64, Unanswered> {
        let path = machine.lent_text(Self::pointer(path)?)?;
        let path = str::from_utf8(path).map_err(|_| Errno::Invalid)?;
        let slot = self.files.iter().position(Option::is_none);
        let slot = slot.unwrap_or(self.files.len());
        if slot == Self::FILES_MAX {
            return Err(Errno::TooManyFiles.into());
        }
        let file = flags.read(given)?.open(path);
        let file = file.map_err(|error| match Errno::from(error) {
            // A path below a file is no folder's to both targets, and is not found to Windows.
            Errno::NotFound if Self::is_below_file(Path::new(path)) => Errno::NotAFolder,
            errno => errno,
        })?;
        if slot == self.files.len() {
            self.files.push(None);
        }
        self.files[slot] = Some(file);
        Ok(Self::FILES_START + u64::try_from(slot).expect("a `usize` is 64 bits at most"))
    }

    fn is_below_file(path: &Path) -> bool {
        path.ancestors().skip(1).any(Path::is_file)
    }

    /// Where the file of a number is among those open.
    fn slot(file: u64) -> Result<usize, Errno> {
        let slot = file.checked_sub(Self::FILES_START).ok_or(Errno::BadFile)?;
        usize::try_from(slot).map_err(|_| Errno::BadFile)
    }

    fn file(&mut self, number: u64) -> Result<&mut File, Errno> {
        let file = self.files.get_mut(Self::slot(number)?);
        file.and_then(Option::as_mut).ok_or(Errno::BadFile)
    }

    fn close(&mut self, file: u64) -> Result<u64, Unanswered> {
        let file = self.files.get_mut(Self::slot(file)?);
        let closed = file.and_then(Option::take).ok_or(Errno::BadFile)?;
        drop(closed);
        Ok(0)
    }

    fn read(
        &mut self,
        machine: &mut Machine,
        file: u64,
        into: ExternArg,
        len: u64,
    ) -> Result<u64, Unanswered> {
        let mut room = std::mem::take(&mut self.room);
        let len = usize::try_from(len.min(Self::READ_MAX)).expect("the bound fits");
        room.resize(len, 0);
        let count = self.file(file)?.read(&mut room).map_err(Errno::from)?;
        if count > 0 {
            machine.fill(Self::pointer(into)?, &room[..count])?;
        }
        self.room = room;
        Ok(u64::try_from(count).expect("a `usize` is 64 bits at most"))
    }

    fn write(
        &mut self,
        machine: &Machine,
        file: u64,
        from: ExternArg,
        len: u64,
    ) -> Result<u64, Unanswered> {
        let bytes = if len == 0 {
            &[]
        } else {
            machine.lent(Self::pointer(from)?, len)?
        };
        match file {
            1 => self.out.write_all(bytes).map_err(Unanswered::Output)?,
            2 => io::stderr().write_all(bytes).map_err(Errno::from)?,
            file => self.file(file)?.write_all(bytes).map_err(Errno::from)?,
        }
        Ok(len)
    }

    /// Nanoseconds since the program started: 584 years of them fit.
    fn now_ns(&self) -> u64 {
        u64::try_from(self.started.elapsed().as_nanos()).unwrap_or(u64::MAX)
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
