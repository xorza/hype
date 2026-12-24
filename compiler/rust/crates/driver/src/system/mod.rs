//! What `interpret` answers a program that asks its system: the calls the standard library
//! makes, with this machine's own files and clock, whatever it is.

use std::fs::{self, File, Metadata, OpenOptions};
use std::io::{self, ErrorKind, Read, Write};
use std::path::{Path, PathBuf};
use std::time::{Instant, SystemTime};

use sema::{
    ExternArg, ExternCall, ExternPointer, ExternResult, Machine, Program, Undefined, Value,
};
use target::Os;

use crate::error::InterpretError;
use crate::host;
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
    files: Vec<Option<Opened>>,
    /// Where the program's clock starts.
    started: Instant,
    /// Where macOS's library keeps the number of the last error, in the program's memory.
    errno: ExternPointer,
    /// What Windows answers with beside the files.
    windows: Windows,
    /// What a read fills before the program's memory: a buffer.
    room: Vec<u8>,
}

/// What a number of a program's stands for.
#[derive(Debug)]
enum Opened {
    File(File),
    /// A path opened to ask of what is there, and no more.
    Path(PathBuf),
    Folder(FolderNames),
}

/// The names of what a folder holds, from `next` on.
#[derive(Debug)]
struct FolderNames {
    names: Vec<Vec<u8>>,
    next: usize,
}

impl FolderNames {
    fn read(path: &Path) -> io::Result<Self> {
        let mut names = Vec::new();
        for entry in fs::read_dir(path)? {
            names.push(entry?.file_name().as_encoded_bytes().to_vec());
        }
        Ok(Self { names, next: 0 })
    }

    /// The next name, which stays the next.
    fn peek(&self) -> Option<&[u8]> {
        self.names.get(self.next).map(Vec::as_slice)
    }
}

/// What is at a path, which each system tells in a struct of its own.
#[derive(Debug, Clone, Copy)]
struct Info {
    /// The kind, as Linux and macOS have it in the high bits of a file's mode.
    mode: u16,
    size: u64,
    modified: UnixTime,
}

impl Info {
    const FOLDER: u16 = 0o040_000;

    fn new(of: &Metadata) -> io::Result<Self> {
        Ok(Self {
            mode: if of.is_dir() {
                Self::FOLDER
            } else if of.is_file() {
                0o100_000
            } else {
                0o020_000
            },
            size: of.len(),
            modified: UnixTime::from(of.modified()?),
        })
    }
}

/// Seconds since the start of 1970, and the nanoseconds after them.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct UnixTime {
    s: i64,
    ns: u32,
}

impl From<SystemTime> for UnixTime {
    fn from(time: SystemTime) -> Self {
        let seconds = |s: u64| i64::try_from(s).expect("a system counts seconds in 63 bits");
        match time.duration_since(SystemTime::UNIX_EPOCH) {
            Ok(since) => Self {
                s: seconds(since.as_secs()),
                ns: since.subsec_nanos(),
            },
            Err(error) => {
                let before = error.duration();
                match before.subsec_nanos() {
                    0 => Self {
                        s: -seconds(before.as_secs()),
                        ns: 0,
                    },
                    ns => Self {
                        s: -seconds(before.as_secs()) - 1,
                        ns: 1_000_000_000 - ns,
                    },
                }
            }
        }
    }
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
    /// Windows' alone, by a number of none of the others: a folder has no more names.
    NoMoreFiles = 0,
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

    /// The path a call of Linux's or of macOS's is lent.
    fn path(machine: &Machine, at: ExternArg) -> Result<PathBuf, Unanswered> {
        let path = machine.lent_text(Self::pointer(at)?)?;
        let path = str::from_utf8(path).map_err(|_| Errno::Invalid)?;
        Ok(host::path_from_posix(path))
    }

    fn open(&mut self, path: &Path, options: &OpenOptions) -> Result<u64, Errno> {
        let file = options.open(path);
        self.keep(Opened::File(Self::at_path(path, file)?))
    }

    /// Opens a path to ask of what is there.
    fn open_path(&mut self, path: PathBuf) -> Result<u64, Errno> {
        Self::at_path(&path, path.metadata())?;
        self.keep(Opened::Path(path))
    }

    fn open_folder(&mut self, path: &Path) -> Result<u64, Errno> {
        let names = Self::at_path(path, FolderNames::read(path))?;
        self.keep(Opened::Folder(names))
    }

    /// The number of what was opened.
    fn keep(&mut self, opened: Opened) -> Result<u64, Errno> {
        let slot = self.files.iter().position(Option::is_none);
        let slot = slot.unwrap_or(self.files.len());
        if slot == Self::FILES_MAX {
            return Err(Errno::TooManyFiles);
        }
        if slot == self.files.len() {
            self.files.push(None);
        }
        self.files[slot] = Some(opened);
        Ok(Self::FILES_START + u64::try_from(slot).expect("a `usize` is 64 bits at most"))
    }

    /// What this machine gave of `path`, or the error the program's system has for it.
    fn at_path<T>(path: &Path, given: io::Result<T>) -> Result<T, Errno> {
        given.map_err(|error| match Errno::from(error) {
            // A path below a file is no folder's to every target, and is not found to
            // Windows.
            Errno::NotFound if Self::is_below_file(path) => Errno::NotAFolder,
            // Windows and macOS have one error for a folder taken for a file and for what they
            // forbid.
            Errno::NoAccess | Errno::NotPermitted if path.is_dir() => Errno::IsAFolder,
            errno => errno,
        })
    }

    fn info(path: &Path) -> Result<Info, Errno> {
        Self::at_path(path, path.metadata().and_then(|it| Info::new(&it)))
    }

    fn make_folder(path: &Path) -> Result<u64, Errno> {
        Self::at_path(path, fs::create_dir(path)).map(|()| 0)
    }

    fn remove(path: &Path) -> Result<u64, Errno> {
        Self::at_path(path, fs::remove_file(path)).map(|()| 0)
    }

    /// The path from the root of what is at `path`, as this machine writes it.
    fn real_path(path: &Path) -> Result<String, Errno> {
        let real = Self::at_path(path, fs::canonicalize(path))?;
        let real = real
            .into_os_string()
            .into_string()
            .map_err(|_| Errno::Invalid)?;
        // Windows writes a drive's path this way, which no other system does.
        Ok(match real.strip_prefix(r"\\?\") {
            Some(rest) => rest.to_owned(),
            None => real,
        })
    }

    fn is_below_file(path: &Path) -> bool {
        path.ancestors().skip(1).any(Path::is_file)
    }

    /// Where the file of a number is among those open.
    fn slot(file: u64) -> Result<usize, Errno> {
        let slot = file.checked_sub(Self::FILES_START).ok_or(Errno::BadFile)?;
        usize::try_from(slot).map_err(|_| Errno::BadFile)
    }

    fn opened(&mut self, number: u64) -> Result<&mut Opened, Errno> {
        let opened = self.files.get_mut(Self::slot(number)?);
        opened.and_then(Option::as_mut).ok_or(Errno::BadFile)
    }

    fn file(&mut self, number: u64) -> Result<&mut File, Errno> {
        match self.opened(number)? {
            Opened::File(file) => Ok(file),
            Opened::Path(_) => Err(Errno::BadFile),
            Opened::Folder(_) => Err(Errno::IsAFolder),
        }
    }

    fn folder(&mut self, number: u64) -> Result<&mut FolderNames, Errno> {
        match self.opened(number)? {
            Opened::Folder(names) => Ok(names),
            Opened::File(_) | Opened::Path(_) => Err(Errno::NotAFolder),
        }
    }

    /// Where a number was opened to ask of it.
    fn asked_path(&mut self, number: u64) -> Result<&Path, Errno> {
        match self.opened(number)? {
            Opened::Path(path) => Ok(path),
            Opened::File(_) | Opened::Folder(_) => Err(Errno::BadFile),
        }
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
        let read = match file {
            0 => io::stdin().read(&mut room),
            file => self.file(file)?.read(&mut room),
        };
        let count = read.map_err(Errno::from)?;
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

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use super::*;

    #[test]
    fn a_time_before_1970_has_its_nanoseconds_after_the_second() {
        let start = SystemTime::UNIX_EPOCH;
        let time = |s, ns| UnixTime { s, ns };
        assert_eq!(UnixTime::from(start), time(0, 0));
        // Windows counts in steps of 100 ns.
        assert_eq!(UnixTime::from(start + Duration::new(5, 700)), time(5, 700));
        assert_eq!(UnixTime::from(start - Duration::new(5, 0)), time(-5, 0));
        assert_eq!(
            UnixTime::from(start - Duration::new(5, 100)),
            time(-6, 999_999_900)
        );
    }
}
