//! The functions of Windows' `kernel32.dll`. One that fails gives 0, or what its own rule says,
//! and its error's number is what `GetLastError` gives next.

use std::cmp::Ordering;
use std::ffi::{OsStr, OsString};
use std::fs::OpenOptions;
use std::io::Write;
use std::path::{self, Path, PathBuf};
use std::time::SystemTime;

use sema::{Arity, ExternArg, ExternResult, Machine, Program, Value};
use syntax::{BitWidth, IntType, Signedness};

use crate::system::{Errno, System, Unanswered, UnixTime};

/// What Windows keeps of a program beside its files.
#[derive(Debug, Default)]
pub(crate) struct Windows {
    /// What `GetCommandLineW` gives, and `GetEnvironmentStringsW`: UTF-16, with its ends.
    command_line: Vec<u16>,
    vars: Vec<u16>,
    last_error: u32,
}

impl Windows {
    /// The start of a program with the arguments `args`, its name the first, and the
    /// environment `vars`, each a `NAME=value`.
    pub(crate) fn new(args: &[OsString], vars: &[OsString]) -> Self {
        let mut command_line = Vec::new();
        for (nth, arg) in args.iter().enumerate() {
            if nth > 0 {
                command_line.push(u16::from(b' '));
            }
            quote(arg, nth == 0, &mut command_line);
        }
        command_line.push(0);
        let mut block = Vec::new();
        for var in vars {
            push_units(var, &mut block);
            block.push(0);
        }
        block.push(0);
        Self {
            command_line,
            vars: block,
            last_error: 0,
        }
    }
}

/// Writes an argument as a program that starts another does, by the
/// [rules of Microsoft's C](https://learn.microsoft.com/en-us/cpp/c-language/parsing-c-command-line-arguments):
/// between quotes, one inside after a backslash, and the backslashes before a quote doubled.
/// The name of the program, whose backslashes are themselves, holds no quote.
fn quote(arg: &OsStr, is_name: bool, line: &mut Vec<u16>) {
    const QUOTE: u16 = 0x22;
    const BACKSLASH: u16 = 0x5c;
    let mut units = Vec::new();
    push_units(arg, &mut units);
    line.push(QUOTE);
    let mut backslashes = 0;
    for unit in units {
        if unit == QUOTE && !is_name {
            line.extend(std::iter::repeat_n(BACKSLASH, backslashes + 1));
        }
        backslashes = if unit == BACKSLASH {
            backslashes + 1
        } else {
            0
        };
        line.push(unit);
    }
    if !is_name {
        line.extend(std::iter::repeat_n(BACKSLASH, backslashes));
    }
    line.push(QUOTE);
}

/// A text as UTF-16. A byte that is of no UTF-8 is half a surrogate pair, which is of no text
/// there either.
fn push_units(text: &OsStr, units: &mut Vec<u16>) {
    for chunk in text.as_encoded_bytes().utf8_chunks() {
        units.extend(chunk.valid().encode_utf16());
        units.extend(chunk.invalid().iter().map(|&byte| 0xdc00 + u16::from(byte)));
    }
}

fn units_of(bytes: &[u8]) -> Vec<u16> {
    let (units, _) = bytes.as_chunks::<2>();
    units.iter().map(|&unit| u16::from_le_bytes(unit)).collect()
}

/// Two texts in the order `CompareStringOrdinal` has them in where it ignores case: by the
/// capital of each unit, one that is of two characters itself.
fn compare_ignoring_case(a: &[u16], b: &[u16]) -> Ordering {
    let capital = |unit: &u16| {
        let Some(character) = char::from_u32(u32::from(*unit)) else {
            return *unit;
        };
        let mut capitals = character.to_uppercase();
        match (capitals.next(), capitals.next()) {
            (Some(capital), None) => u16::try_from(u32::from(capital)).unwrap_or(*unit),
            _ => *unit,
        }
    };
    a.iter().map(capital).cmp(b.iter().map(capital))
}

/// The number Windows has for why it does not do a call.
const fn code(errno: Errno) -> u32 {
    match errno {
        Errno::NotFound => 2,
        // What it says of a path below a file and of one below no folder.
        Errno::NotAFolder => 3,
        Errno::TooManyFiles => 4,
        Errno::NotPermitted | Errno::NoAccess | Errno::IsAFolder => 5,
        Errno::BadFile => 6,
        Errno::Exists => 80,
        Errno::NoMoreFiles => 18,
        Errno::NoSpace => 112,
        Errno::Invalid => 123,
        Errno::BrokenPipe => 232,
        Errno::BadAddress => 998,
        Errno::Io => 1117,
    }
}

/// How an answer's bits are typed.
const fn bits_type(signedness: Signedness) -> IntType {
    IntType::Bits {
        signedness,
        width: BitWidth::new(32).unwrap(),
    }
}

/// How many times 100 nanoseconds have passed since the start of 1601.
fn filetime(time: UnixTime) -> u64 {
    let since = (time.s + 11_644_473_600) * 10_000_000 + i64::from(time.ns / 100);
    u64::try_from(since).unwrap_or(0)
}

impl<W: Write> System<'_, W> {
    const INVALID: u32 = u32::MAX;
    const ATTRIBUTE_DIRECTORY: u32 = 0x10;
    const ATTRIBUTE_NORMAL: u32 = 0x80;
    const GENERIC_READ: u64 = 0x8000_0000;
    const GENERIC_WRITE: u64 = 0x4000_0000;
    const APPEND: u64 = 0x12_0114;

    /// The functions of the library, by name.
    pub(super) fn kernel32(
        &mut self,
        program: &Program,
        machine: &mut Machine,
        name: &str,
        arity: Arity,
        args: &[ExternArg],
    ) -> Result<ExternResult, Unanswered> {
        const BOOL: IntType = bits_type(Signedness::Signed);
        const DWORD: IntType = bits_type(Signedness::Unsigned);
        if arity == Arity::Variadic {
            return Err(Unanswered::Unknown);
        }
        // The two texts the system keeps for the program, given anew at each call.
        let kept = match name {
            "GetCommandLineW" => Some(&self.windows.command_line),
            "GetEnvironmentStringsW" => Some(&self.windows.vars),
            _ => None,
        };
        if let (Some(units), []) = (kept, args) {
            let bytes: Vec<u8> = units.iter().flat_map(|unit| unit.to_le_bytes()).collect();
            let given = machine.give(&bytes, 2);
            return Ok(ExternResult::Pointer(given.ok_or(Unanswered::Unknown)?));
        }
        if let ("GetSystemTimePreciseAsFileTime", &[into]) = (name, args) {
            if !machine.waits_for(program, ExternResult::Value(Value::Unit)) {
                return Err(Unanswered::Unknown);
            }
            let now = filetime(UnixTime::from(SystemTime::now()));
            machine.fill(Self::pointer(into)?, &now.to_le_bytes())?;
            return Ok(ExternResult::Value(Value::Unit));
        }
        let (ty, failure) = match name {
            "CreateFileW" | "FindFirstFileW" | "GetStdHandle" => (IntType::Isize, u64::MAX),
            "GetFileAttributesW" => (DWORD, u64::from(Self::INVALID)),
            "GetFinalPathNameByHandleW" | "GetFullPathNameW" | "GetLastError" => (DWORD, 0),
            "CloseHandle"
            | "CompareStringOrdinal"
            | "CreateDirectoryW"
            | "DeleteFileW"
            | "FindClose"
            | "FindNextFileW"
            | "GetConsoleMode"
            | "GetFileInformationByHandle"
            | "QueryPerformanceCounter"
            | "QueryPerformanceFrequency"
            | "ReadFile"
            | "WriteFile" => (BOOL, 0),
            _ => return Err(Unanswered::Unknown),
        };
        if !machine.waits_for(program, ExternResult::Value(Value::Int { ty, bits: 0 })) {
            return Err(Unanswered::Unknown);
        }
        let given = match (name, args) {
            ("GetLastError", []) => Ok(u64::from(self.windows.last_error)),
            // The streams' own numbers for their handles.
            ("GetStdHandle", &[stream]) => match Self::number(stream)? {
                0xffff_fff6 => Ok(0),
                0xffff_fff5 => Ok(1),
                0xffff_fff4 => Ok(2),
                _ => Err(Errno::BadFile.into()),
            },
            // No stream is a console here, so what is read and printed is bytes.
            ("GetConsoleMode", [_, _]) => Err(Errno::BadFile.into()),
            ("CloseHandle", &[file]) => self.close(Self::number(file)?).map(|_| 1),
            ("CreateFileW", &[path, access, _, _, disposition, ..]) => {
                let path = Self::wide_path(machine, path)?;
                self.create_file(path, Self::number(access)?, Self::number(disposition)?)
                    .map_err(Unanswered::from)
            }
            ("CreateDirectoryW", &[path, _]) => {
                let path = Self::wide_path(machine, path)?;
                Self::make_folder(&path)
                    .map(|_| 1)
                    .map_err(Unanswered::from)
            }
            ("DeleteFileW", &[path]) => {
                let path = Self::wide_path(machine, path)?;
                Self::remove(&path).map(|_| 1).map_err(Unanswered::from)
            }
            ("FindFirstFileW", &[pattern, into]) => {
                let pattern = Self::wide_path(machine, pattern)?;
                self.find_first(machine, &pattern, into)
            }
            ("FindNextFileW", &[find, into]) => self.find_next(machine, Self::number(find)?, into),
            ("FindClose", &[find]) => self.close(Self::number(find)?).map(|_| 1),
            ("GetFileAttributesW", &[path]) => {
                let path = Self::wide_path(machine, path)?;
                Self::attributes(&path).map_err(Unanswered::from)
            }
            ("GetFileInformationByHandle", &[file, into]) => {
                let path = self.asked_path(Self::number(file)?)?;
                let attributes = Self::attributes(path)?;
                let info = Self::info(path)?;
                // A `BY_HANDLE_FILE_INFORMATION`: the attributes, the time of the last change, the size,
                // the high half of it first.
                let mut bytes = [0; 52];
                bytes[..4].copy_from_slice(&attributes.to_le_bytes()[..4]);
                bytes[20..28].copy_from_slice(&filetime(info.modified).to_le_bytes());
                bytes[32..40].copy_from_slice(&info.size.rotate_left(32).to_le_bytes());
                machine.fill(Self::pointer(into)?, &bytes)?;
                Ok(1)
            }
            ("GetFinalPathNameByHandleW", &[file, into, len, _]) => {
                let real = Self::real_path(self.asked_path(Self::number(file)?)?)?;
                Self::give_path(machine, &real, into, len)
            }
            ("GetFullPathNameW", &[path, len, into, _]) => {
                let path = Self::wide_path(machine, path)?;
                let whole = path::absolute(path).map_err(|_| Errno::Invalid)?;
                let whole = whole.to_str().ok_or(Errno::Invalid)?;
                Self::give_path(machine, whole, into, len)
            }
            ("ReadFile", &[file, into, len, count, _]) => self
                .read(machine, Self::number(file)?, into, Self::number(len)?)
                .and_then(|read| Self::tell_count(machine, count, read)),
            ("WriteFile", &[file, from, len, count, _]) => self
                .write(machine, Self::number(file)?, from, Self::number(len)?)
                .and_then(|written| Self::tell_count(machine, count, written)),
            ("CompareStringOrdinal", &[a, a_len, b, b_len, ignore_case]) => {
                let a = Self::wide(machine, a, Self::number(a_len)?)?;
                let b = Self::wide(machine, b, Self::number(b_len)?)?;
                let order = match Self::number(ignore_case)? {
                    0 => a.cmp(&b),
                    _ => compare_ignoring_case(&a, &b),
                };
                // Less, equal and greater.
                Ok(match order {
                    Ordering::Less => 1,
                    Ordering::Equal => 2,
                    Ordering::Greater => 3,
                })
            }
            // A clock that counts nanoseconds.
            ("QueryPerformanceCounter", &[into]) => {
                machine.fill(Self::pointer(into)?, &self.now_ns().to_le_bytes())?;
                Ok(1)
            }
            ("QueryPerformanceFrequency", &[into]) => {
                machine.fill(Self::pointer(into)?, &1_000_000_000_u64.to_le_bytes())?;
                Ok(1)
            }
            _ => return Err(Unanswered::Unknown),
        };
        let bits = match given {
            Ok(given) => given,
            Err(Unanswered::Failed(errno)) => {
                self.windows.last_error = code(errno);
                failure
            }
            Err(why) => return Err(why),
        };
        Ok(ExternResult::Value(Value::Int { ty, bits }))
    }

    /// Writes a path into room for `len` units, and gives how many it has, with its end where they are not written, as
    /// it does not fit.
    fn give_path(
        machine: &mut Machine,
        path: &str,
        into: ExternArg,
        len: ExternArg,
    ) -> Result<u64, Unanswered> {
        let units: Vec<u16> = path.encode_utf16().chain([0]).collect();
        let count = u64::try_from(units.len()).expect("a `usize` is 64 bits at most");
        if count > Self::number(len)? {
            return Ok(count);
        }
        let bytes: Vec<u8> = units.iter().flat_map(|it| it.to_le_bytes()).collect();
        machine.fill(Self::pointer(into)?, &bytes)?;
        Ok(count - 1)
    }

    /// What the files of a folder are asked for with, `folder\\*`, or `C:*`.
    fn find_first(
        &mut self,
        machine: &mut Machine,
        pattern: &Path,
        into: ExternArg,
    ) -> Result<u64, Unanswered> {
        let folder = pattern.as_os_str().to_str();
        let folder = folder.and_then(|it| it.strip_suffix('*'));
        // A drive's root keeps its separator, as `C:` is another folder. On other machines than Windows
        // one would be a part of the name.
        let folder = folder.map(|it| match it.strip_suffix('\\') {
            Some(name) if !name.ends_with(':') => name,
            _ => it,
        });
        let find = self.open_folder(Path::new(folder.ok_or(Errno::Invalid)?))?;
        // A folder has a name for itself.
        self.folder(find)?.names.insert(0, b".".to_vec());
        self.find_next(machine, find, into)?;
        Ok(find)
    }

    /// Writes the next `WIN32_FIND_DATAW`: numbers, of which the library reads none, and the name.
    fn find_next(
        &mut self,
        machine: &mut Machine,
        find: u64,
        into: ExternArg,
    ) -> Result<u64, Unanswered> {
        let names = self.folder(find)?;
        let name = names.peek().ok_or(Errno::NoMoreFiles)?;
        let name = str::from_utf8(name).map_err(|_| Errno::Invalid)?;
        let mut bytes = vec![0; 44];
        for unit in name.encode_utf16().chain([0]) {
            bytes.extend(unit.to_le_bytes());
        }
        machine.fill(Self::pointer(into)?, &bytes)?;
        names.next += 1;
        Ok(1)
    }

    fn create_file(&mut self, path: PathBuf, access: u64, disposition: u64) -> Result<u64, Errno> {
        if (access, disposition) == (0, 3) {
            return self.open_path(path);
        }
        if path.is_dir() {
            return Err(Errno::IsAFolder);
        }
        let mut options = OpenOptions::new();
        // Each as the library asks for it.
        match (access, disposition) {
            (Self::GENERIC_READ, 3) => options.read(true),
            (Self::GENERIC_WRITE, 2) => options.write(true).create(true).truncate(true),
            (Self::APPEND, 4) => options.append(true).create(true),
            _ => return Err(Errno::Invalid),
        };
        self.open(&path, &options)
    }

    fn attributes(path: &Path) -> Result<u64, Errno> {
        let is_folder = Self::at_path(path, path.metadata())?.is_dir();
        Ok(u64::from(if is_folder {
            Self::ATTRIBUTE_DIRECTORY
        } else {
            Self::ATTRIBUTE_NORMAL
        }))
    }

    /// Writes how many bytes went, for a call that says so by a pointer and gives 1.
    fn tell_count(machine: &mut Machine, to: ExternArg, count: u64) -> Result<u64, Unanswered> {
        let count = u32::try_from(count).expect("a call is asked for 32 bits of bytes");
        machine.fill(Self::pointer(to)?, &count.to_le_bytes())?;
        Ok(1)
    }

    /// The `len` units lent at `at`.
    fn wide(machine: &Machine, at: ExternArg, len: u64) -> Result<Vec<u16>, Unanswered> {
        let bytes = machine.lent(Self::pointer(at)?, len.saturating_mul(2))?;
        Ok(units_of(bytes))
    }

    /// The text of the units from `at` on to the first zero, which is a path.
    fn wide_path(machine: &Machine, at: ExternArg) -> Result<PathBuf, Unanswered> {
        let units = units_of(machine.lent_wide_text(Self::pointer(at)?)?);
        let path = String::from_utf16(&units).map_err(|_| Errno::Invalid)?;
        Ok(PathBuf::from(path))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_program_is_started_with_a_command_line_and_a_block() {
        let args = ["c:\\a b\\", "", "x y", "a\\b", "a\"b", "a\\\"", "a\\"];
        let started = Windows::new(
            &args.map(OsString::from),
            &["A=1", "é="].map(OsString::from),
        );
        // The name as it is; a quote after a backslash of its own, and the backslashes before a
        // quote twice.
        let line = "\"c:\\a b\\\" \"\" \"x y\" \"a\\b\" \"a\\\"b\" \"a\\\\\\\"\" \"a\\\\\"\0";
        assert_eq!(String::from_utf16(&started.command_line).unwrap(), line);
        assert_eq!(String::from_utf16(&started.vars).unwrap(), "A=1\0é=\0\0");
        // No variable at all is the end alone.
        assert_eq!(Windows::new(&[], &[]).vars, [0]);
    }

    #[test]
    fn a_time_is_counted_from_1601() {
        let time = |s, ns| filetime(UnixTime { s, ns });
        assert_eq!(time(-11_644_473_600, 0), 0);
        assert_eq!(time(-11_644_473_600, 199), 1);
        assert_eq!(time(0, 0), 116_444_736_000_000_000);
        assert_eq!(time(1, 200), 116_444_736_010_000_002);
    }

    #[test]
    fn case_is_ignored_a_unit_at_a_time() {
        let compare = |a: &str, b: &str| {
            let units = |text: &str| text.encode_utf16().collect::<Vec<u16>>();
            compare_ignoring_case(&units(a), &units(b))
        };
        assert_eq!(compare("Path", "PATH"), Ordering::Equal);
        assert_eq!(compare("é", "É"), Ordering::Equal);
        // The capital of `ß` is two characters.
        assert_eq!(compare("ß", "SS"), Ordering::Greater);
        assert_eq!(compare("a", "B"), Ordering::Less);
        assert_eq!(compare("ab", "A"), Ordering::Greater);
    }
}
