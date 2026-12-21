//! Linux is asked by a system call: its number in `x8`, its arguments from `x0`, `svc #0`,
//! and the result in `x0`, a number below zero where it failed. Every other register is
//! kept.

use crate::aarch64::assembler::Assembler;
use crate::aarch64::inst::Inst;
use crate::aarch64::reg::Reg;

/// `write(fd, bytes, len)`.
const SYS_WRITE: u64 = 64;
/// `exit_group(status)`: the whole program ends.
const SYS_EXIT_GROUP: u64 = 94;

pub(super) fn write(asm: &mut Assembler, fd: u64) {
    asm.mov_imm(Reg::X0, fd);
    asm.mov_imm(Reg::X8, SYS_WRITE);
    asm.push(Inst::Svc);
}

pub(super) fn exit(asm: &mut Assembler, status: u64) {
    asm.mov_imm(Reg::X0, status);
    asm.mov_imm(Reg::X8, SYS_EXIT_GROUP);
    asm.push(Inst::Svc);
}
