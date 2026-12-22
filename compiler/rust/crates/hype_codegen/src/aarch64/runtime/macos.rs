//! macOS is asked through its library, `libSystem`, which every program there loads: the
//! system calls under it are not an interface Apple keeps. A function of it is called as C
//! calls one, so every register a call does not keep is lost.

use crate::aarch64::assembler::Assembler;
use crate::aarch64::reg::Reg;
use crate::macro_assembler::MacroAssembler;
use crate::symbols::{Import, Symbols};

/// `write` gives -1 where it failed.
pub(super) fn write(asm: &mut Assembler, symbols: &mut Symbols, fd: u64) {
    asm.mov_imm(Reg::X0, fd);
    asm.call_import(symbols.import(Import::Write.name()));
}

/// Not `exit`: the program has nothing of the library to finish. The status is in `x0`, whose
/// low byte the system takes.
pub(super) fn exit(asm: &mut Assembler, symbols: &mut Symbols) {
    asm.call_import(symbols.import(Import::Exit.name()));
}
