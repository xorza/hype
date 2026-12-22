//! Linux is asked by a system call: its number in `rax`, its arguments from `rdi`, and the
//! result in `rax`, a number below zero where it failed. Every other register is kept but
//! `rcx` and `r11`.

use crate::extension::Extension;
use crate::macro_assembler::{MacroAssembler, Mem};
use crate::width::Width;
use crate::x86_64::assembler::Assembler;
use crate::x86_64::inst::{BinaryOp, Inst, ShiftOp};
use crate::x86_64::reg::Reg;

/// `write(fd, bytes, len)`.
const SYS_WRITE: u64 = 1;
/// `exit_group(status)`: the whole program ends.
const SYS_EXIT_GROUP: u64 = 231;
/// `exit(status)`: the thread ends.
const SYS_EXIT: u64 = 60;

/// The registers that hold how many arguments the program has, where their pointers are and
/// where the environment's are. The kernel leaves the count at the stack pointer, then the
/// arguments' pointers, a null, and the environment's.
pub(super) fn started(asm: &mut Assembler) -> [Reg; 3] {
    let (count, args, vars) = (Reg::RAX, Reg::RCX, Reg::RDX);
    let on_stack = |offset| Mem {
        base: Reg::RSP,
        offset,
    };
    asm.load(Width::X, Extension::Zero, count, on_stack(0));
    asm.address(args, on_stack(8));
    asm.mov(vars, count);
    asm.push(Inst::ShiftImm {
        op: ShiftOp::Shl,
        rd: vars,
        by: 3,
    });
    asm.arith(BinaryOp::Add, vars, args);
    asm.arith_imm(BinaryOp::Add, vars, 8);
    [count, args, vars]
}

/// `rax` is how many of the `len` bytes at `bytes` the system wrote to a file, or a number
/// below zero.
pub(super) fn write(asm: &mut Assembler, fd: u64, bytes: Reg, len: Reg) {
    asm.mov_imm(Reg::RDI, fd);
    asm.mov(Reg::RSI, bytes);
    asm.mov(Reg::RDX, len);
    asm.mov_imm(Reg::RAX, SYS_WRITE);
    asm.push(Inst::Syscall);
}

/// The status is in `rax`, whose low byte the system takes.
pub(super) fn exit(asm: &mut Assembler) {
    asm.mov(Reg::RDI, Reg::RAX);
    asm.mov_imm(Reg::RAX, SYS_EXIT_GROUP);
    asm.push(Inst::Syscall);
}

/// Ends this thread alone.
pub(crate) fn exit_thread(asm: &mut Assembler) {
    asm.mov_imm(Reg::RDI, 0);
    asm.mov_imm(Reg::RAX, SYS_EXIT);
    asm.push(Inst::Syscall);
}
