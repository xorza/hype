//! The functions of macOS's library.

use std::io::Write;

use hype_sema::{Arity, ExternArg, ExternResult, Machine, Program, Value};
use hype_syntax::{BitWidth, IntType, Signedness};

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
                self.open_by(machine, path, OpenFlags::MACOS, Self::number(flags)?)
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
}
