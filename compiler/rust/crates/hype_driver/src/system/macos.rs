//! The functions of macOS's library.

use std::io::Write;
use std::path::Path;

use hype_sema::{Arity, ExternArg, ExternResult, Machine, Program, Value};
use hype_syntax::{BitWidth, IntType, Signedness};

use crate::host;
use crate::system::open_flags::OpenFlags;
use crate::system::{System, Unanswered};

impl<W: Write> System<'_, W> {
    const CLOCK_UPTIME_RAW: u64 = 8;

    /// The functions of macOS's library, by name. One that fails gives -1, and its error's
    /// number is where `__error` says.
    pub(super) fn library(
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
            ("close" | "closedir" | "mkdir" | "readdir_r" | "stat" | "unlink", Arity::Fixed)
            | ("open", Arity::Variadic) => I32,
            ("opendir" | "realpath", Arity::Fixed) => IntType::Usize,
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
            ("open", &[path, flags, mode]) => {
                let options = OpenFlags::MACOS.read(Self::number(flags)?, Self::number(mode)?);
                Self::path(machine, path).and_then(|path| Ok(self.open(&path, &options?)?))
            }
            ("closedir", &[folder]) => self.close(Self::number(folder)?),
            ("mkdir", &[path, _]) => {
                Self::path(machine, path).and_then(|path| Ok(Self::make_folder(&path)?))
            }
            ("opendir", &[path]) => {
                Self::path(machine, path).and_then(|path| Ok(self.open_folder(&path)?))
            }
            ("readdir_r", &[folder, entry, found]) => {
                self.readdir(machine, Self::number(folder)?, entry, found)
            }
            ("realpath", &[path, into]) => Self::path(machine, path).and_then(|path| {
                let mut real = host::path_to_posix(&Self::real_path(&path)?).into_bytes();
                real.push(0);
                machine.fill(Self::pointer(into)?, &real)?;
                // Where it was put, of which a program asks no more than whether it is null.
                Ok(1)
            }),
            ("stat", &[path, into]) => {
                Self::path(machine, path).and_then(|path| Self::stat(machine, &path, into))
            }
            ("unlink", &[path]) => {
                Self::path(machine, path).and_then(|path| Ok(Self::remove(&path)?))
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
                // No pointer, or -1.
                if ty == IntType::Usize { 0 } else { u64::MAX }
            }
            Err(why) => return Err(why),
        };
        Ok(ExternResult::Value(Value::Int { ty, bits }))
    }

    /// Writes the next `dirent` of a folder, and at `found` whether there is one.
    fn readdir(
        &mut self,
        machine: &mut Machine,
        folder: u64,
        entry: ExternArg,
        found: ExternArg,
    ) -> Result<u64, Unanswered> {
        let names = self.folder(folder)?;
        let is_found = if let Some(name) = names.peek() {
            // Numbers, of which the library reads none, and the name with a zero.
            let mut bytes = vec![0; 21];
            bytes.extend(name);
            bytes.push(0);
            machine.fill(Self::pointer(entry)?, &bytes)?;
            names.next += 1;
            1_u64
        } else {
            0
        };
        machine.fill(Self::pointer(found)?, &is_found.to_le_bytes())?;
        Ok(0)
    }

    /// Writes the start of a `struct stat`: a device's number, and the kind of what is at `path`.
    fn stat(machine: &mut Machine, path: &Path, into: ExternArg) -> Result<u64, Unanswered> {
        let is_folder = Self::at_path(path, path.metadata())?.is_dir();
        let mode: u16 = if is_folder { 0o040_000 } else { 0o100_000 };
        let [low, high] = mode.to_le_bytes();
        machine.fill(Self::pointer(into)?, &[0, 0, 0, 0, low, high])?;
        Ok(0)
    }
}
