//! Windows is asked through its library, `kernel32.dll`, whose functions the loader finds by
//! name. A call of one has 32 bytes of the stack to itself above the stack pointer, below
//! what it is passed there.

use crate::extension::Extension;
use crate::macro_assembler::{MacroAssembler, Mem};
use crate::symbols::Symbols;
use crate::width::Width;
use crate::x86_64::assembler::Assembler;
use crate::x86_64::reg::Reg;

/// The frame of a function that calls [`write`]: what the call has to itself, its fifth
/// argument, and how many bytes it says were written.
pub(super) const FRAME_SIZE: u32 = 48;
const OVERLAPPED: Mem<Reg> = Mem {
    base: Reg::RSP,
    offset: 32,
};
const WRITTEN: Mem<Reg> = Mem {
    base: Reg::RSP,
    offset: 40,
};

/// `STD_ERROR_HANDLE`, which is -12.
const STDERR: u32 = 0xffff_fff4;

/// `rax` is how many of the `len` bytes at `bytes` the system wrote to the standard error: 0
/// where it failed. A call keeps `bytes` and `len`, and `len` is below 4 GiB.
pub(super) fn write_error(asm: &mut Assembler, symbols: &mut Symbols, bytes: Reg, len: Reg) {
    let [handle, from, count, written] = ARGUMENTS;
    asm.mov_imm(handle, u64::from(STDERR));
    asm.call_import(symbols.import("GetStdHandle"));
    asm.mov(handle, Reg::RAX);
    asm.mov(from, bytes);
    asm.mov(count, len);
    asm.address(written, WRITTEN);
    // No place in the file is given, and nothing is written yet.
    asm.mov_imm(Reg::RAX, 0);
    asm.store(Width::X, Reg::RAX, OVERLAPPED);
    asm.store(Width::X, Reg::RAX, WRITTEN);
    asm.call_import(symbols.import("WriteFile"));
    asm.load(Width::W, Extension::Zero, Reg::RAX, WRITTEN);
}

/// The status is in `rax`, whose low half the system takes.
pub(super) fn exit(asm: &mut Assembler, symbols: &mut Symbols) {
    asm.mov(ARGUMENTS[0], Reg::RAX);
    asm.call_import(symbols.import("ExitProcess"));
}

/// Ends this thread alone.
pub(super) fn exit_thread(asm: &mut Assembler, symbols: &mut Symbols) {
    asm.mov_imm(ARGUMENTS[0], 0);
    asm.call_import(symbols.import("ExitThread"));
}

const ARGUMENTS: [Reg; 4] = [Reg::RCX, Reg::RDX, Reg::R8, Reg::R9];
