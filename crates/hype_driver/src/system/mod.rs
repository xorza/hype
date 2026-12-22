//! What `hype interpret` answers a program that asks its system: the calls the standard library
//! makes, with this machine's own files and clock, whatever it is.

use std::fs::{File, OpenOptions};
use std::io::{self, ErrorKind, Read, Write};
use std::path::Path;
use std::time::Instant;

use hype_sema::{
    ExternArg, ExternCall, ExternPointer, ExternResult, Machine, Program, Undefined, Value,
};
use hype_target::Os;

use crate::error::InterpretError;
use crate::system::open_flags::OpenFlags;
use crate::system::windows::Windows;

mod linux;
mod macos;
mod open_flags;
pub(crate) mod windows;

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
    /// What Windows answers with beside the files.
    windows: Windows,
    /// What a read fills before the program's memory: a buffer.
    room: Vec<u8>,
}

/// Why the system does not do a call: as Linux and macOS both number it.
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
    BrokenPipe = 32,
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
            ErrorKind::BrokenPipe => Self::BrokenPipe,
            ErrorKind::ReadOnlyFilesystem => Self::NotPermitted,
            _ => Self::Io,
        }
    }
}

impl<'w, W: Write> System<'w, W> {
    /// The first number a file gets: the standard streams have those below.
    const FILES_START: u64 = 3;
    /// As many files as Linux lets a process have open, where nobody says another number.
    const FILES_MAX: usize = 1024;
    /// The most bytes one read gives: a system may give fewer than are asked for.
    const READ_MAX: u64 = 1 << 20;

    /// The system of the run `machine` is about to begin.
    pub(crate) fn new(out: &'w mut W, machine: &mut Machine, windows: Windows) -> Self {
        let errno = machine.give(&[0; 4], 4);
        Self {
            out,
            files: Vec::new(),
            started: Instant::now(),
            errno: errno.expect("a heap that holds nothing has room"),
            windows,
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
            ExternCall::Syscall => self.syscall(machine, program.target().arch, &args),
            ExternCall::Function { callee } => {
                let name = program.name(callee);
                match program.target().os {
                    Os::Linux => Err(Unanswered::Unknown),
                    Os::Macos => self.library(program, machine, name, program.arity(callee), &args),
                    Os::Windows => {
                        self.kernel32(program, machine, name, program.arity(callee), &args)
                    }
                }
            }
        };
        answered.map_err(|why| match why {
            Unanswered::Failed(_) => unreachable!("each system's failure is a result"),
            Unanswered::Undefined(what) => InterpretError::Undefined {
                what,
                at: machine.waits_at(program),
            },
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
            ExternArg::Value(_) => Err(Errno::BadAddress.into()),
        }
    }

    /// Opens the file at a path by flags whose bits are those of `bits`.
    fn open_by(
        &mut self,
        machine: &Machine,
        path: ExternArg,
        bits: OpenFlags,
        flags: u64,
    ) -> Result<u64, Unanswered> {
        let path = machine.lent_text(Self::pointer(path)?)?;
        let path = str::from_utf8(path).map_err(|_| Errno::Invalid)?;
        Ok(self.open(path, &bits.read(flags)?)?)
    }

    fn open(&mut self, path: &str, options: &OpenOptions) -> Result<u64, Errno> {
        let slot = self.files.iter().position(Option::is_none);
        let slot = slot.unwrap_or(self.files.len());
        if slot == Self::FILES_MAX {
            return Err(Errno::TooManyFiles);
        }
        let file = options
            .open(path)
            .map_err(|error| match Errno::from(error) {
                // A path below a file is no folder's to every target, and is not found to
                // Windows.
                Errno::NotFound if Self::is_below_file(Path::new(path)) => Errno::NotAFolder,
                // Windows has one error for a folder opened as a file and for what it forbids.
                Errno::NoAccess if Path::new(path).is_dir() => Errno::IsAFolder,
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
            // At once, as the system does: nothing waits for a line's end, and what cannot be
            // written is told now.
            1 => {
                let written = self.out.write_all(bytes).and_then(|()| self.out.flush());
                written.map_err(Errno::from)?;
            }
            2 => io::stderr().write_all(bytes).map_err(Errno::from)?,
            file => self.file(file)?.write_all(bytes).map_err(Errno::from)?,
        }
        Ok(len)
    }

    /// Nanoseconds since the program started: 584 years of them fit.
    fn now_ns(&self) -> u64 {
        u64::try_from(self.started.elapsed().as_nanos()).unwrap_or(u64::MAX)
    }
}
