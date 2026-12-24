//! The functions of macOS's library.

use std::io::Write;
use std::time::SystemTime;

use sema::{Arity, ExternArg, ExternResult, Machine, Program, Value};
use syntax::{BitWidth, IntType, Signedness};

use crate::host;
use crate::system::open_flags::OpenFlags;
use crate::system::{Errno, Info, Opened, System, Unanswered, UnixTime};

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
            (
                "clock_gettime" | "close" | "closedir" | "fstat" | "mkdir" | "readdir_r" | "stat"
                | "unlink",
                Arity::Fixed,
            )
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
            ("clock_gettime", &[clock, into]) => {
                if Self::number(clock)? == Self::CLOCK_REALTIME {
                    let time = Self::timespec(UnixTime::from(SystemTime::now()));
                    machine.fill(Self::pointer(into)?, &time)?;
                    Ok(0)
                } else {
                    Err(Errno::Invalid.into())
                }
            }
            ("close", &[file]) => self.close(Self::number(file)?),
            ("open", &[path, flags, mode]) => {
                let (flags, mode) = (Self::number(flags)?, Self::number(mode)?);
                Self::path(machine, path).and_then(|path| {
                    Ok(
                        if flags == OpenFlags::MACOS.close_on_exec && path.is_dir() {
                            self.open_folder(&path)?
                        } else {
                            self.open(&path, &OpenFlags::MACOS.read(flags, mode)?)?
                        },
                    )
                })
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
            ("stat", &[path, into]) => Self::path(machine, path)
                .and_then(|path| Self::stat(machine, Self::info(&path)?, into)),
            ("fstat", &[file, into]) => {
                let info = match self.opened(Self::number(file)?)? {
                    Opened::File(file) => {
                        Info::new(&file.metadata().map_err(Errno::from)?).map_err(Errno::from)?
                    }
                    // Of an open folder the library asks no more than whether it is one.
                    Opened::Folder(_) | Opened::Path(_) => Info {
                        mode: Info::FOLDER,
                        size: 0,
                        modified: UnixTime { s: 0, ns: 0 },
                    },
                };
                Self::stat(machine, info, into)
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

    /// Writes a `struct stat`: of it the kind, the time of the last change and the size.
    fn stat(machine: &mut Machine, info: Info, into: ExternArg) -> Result<u64, Unanswered> {
        let mut bytes = [0; 144];
        bytes[4..6].copy_from_slice(&info.mode.to_le_bytes());
        bytes[48..64].copy_from_slice(&Self::timespec(info.modified));
        bytes[96..104].copy_from_slice(&info.size.to_le_bytes());
        machine.fill(Self::pointer(into)?, &bytes)?;
        Ok(0)
    }

    /// The seconds, then the nanoseconds past them.
    fn timespec(time: UnixTime) -> [u8; 16] {
        let mut bytes = [0; 16];
        bytes[..8].copy_from_slice(&time.s.to_le_bytes());
        bytes[8..].copy_from_slice(&u64::from(time.ns).to_le_bytes());
        bytes
    }
}
