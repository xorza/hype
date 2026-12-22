//! Linux is asked by a system call: its number in `x8`, its arguments from `x0`, `svc #0`,
//! and the result in `x0`, a number below zero where it failed. Every other register is
//! kept.

use crate::aarch64::assembler::Assembler;
use crate::aarch64::inst::{ImmOp, Inst, LoadKind, MulAddOp};
use crate::aarch64::reg::Reg;
use crate::macro_assembler::MacroAssembler;

/// `write(fd, bytes, len)`.
const SYS_WRITE: u64 = 64;
/// `exit_group(status)`: the whole program ends.
const SYS_EXIT_GROUP: u64 = 94;
/// `exit(status)`: the thread ends.
const SYS_EXIT: u64 = 93;

/// Leaves in `x0` how many arguments the program has, in `x1` where their pointers are and in
/// `x2` where the environment's are, as C's `main` takes them. The kernel leaves the count at
/// the stack pointer, then the arguments' pointers, a null, and the environment's.
pub(super) fn started(asm: &mut Assembler) {
    asm.push(Inst::Load {
        kind: LoadKind::X,
        rt: Reg::X0,
        base: Reg::SP,
        offset: 0,
    });
    asm.offset(ImmOp::Add, Reg::X1, Reg::SP, 8);
    asm.mov_imm(Reg::X2, 8);
    asm.push(Inst::MulAdd {
        op: MulAddOp::Madd,
        rd: Reg::X2,
        rn: Reg::X0,
        rm: Reg::X2,
        ra: Reg::X1,
    });
    asm.offset(ImmOp::Add, Reg::X2, Reg::X2, 8);
}

pub(super) fn write(asm: &mut Assembler, fd: u64) {
    asm.mov_imm(Reg::X0, fd);
    asm.mov_imm(Reg::X8, SYS_WRITE);
    asm.push(Inst::Svc);
}

/// The status is in `x0`, whose low byte the system takes.
pub(super) fn exit(asm: &mut Assembler) {
    asm.mov_imm(Reg::X8, SYS_EXIT_GROUP);
    asm.push(Inst::Svc);
}

/// Ends this thread alone.
pub(crate) fn exit_thread(asm: &mut Assembler) {
    asm.mov_imm(Reg::X0, 0);
    asm.mov_imm(Reg::X8, SYS_EXIT);
    asm.push(Inst::Svc);
}
