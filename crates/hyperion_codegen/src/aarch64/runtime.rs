//! The functions of an executable that no source file holds, written as instructions: where
//! the program starts, what a panic runs, and the one external function a program has until
//! a library can print. Each asks Linux by a system call: its number in `x8`, its arguments
//! from `x0`, `svc #0`, and the result in `x0`.

use hyperion_link::SymbolRef;

use crate::aarch64::assembler::{Assembler, Label};
use crate::aarch64::inst::{BinaryOp, Cond, ImmOp, Inst, MulAddOp, Width};
use crate::aarch64::reg::Reg;

/// `write(fd, bytes, len)`.
const SYS_WRITE: u64 = 64;
/// `exit_group(status)`: the whole program ends.
const SYS_EXIT_GROUP: u64 = 94;
const STDOUT: u64 = 1;
const STDERR: u64 = 2;
/// The status of a program that panicked, as `DESIGN.md` states it.
const EXIT_PANIC: u64 = 101;
/// The status of a program that could not print.
const EXIT_FAILURE: u64 = 1;

/// The kernel starts the program here, with the stack it made. It runs `main` and ends
/// the program with the status 0.
pub(crate) fn start(asm: &mut Assembler, main: SymbolRef) {
    asm.call(main);
    exit(asm, 0);
}

/// Prints the `x1` bytes at `x0` to the standard error and ends the program.
pub(crate) fn panic(asm: &mut Assembler) {
    asm.push(Inst::mov(Reg::X2, Reg::X1));
    asm.push(Inst::mov(Reg::X1, Reg::X0));
    let done = asm.label();
    // With no one to print to, the status still says it.
    write_all(asm, STDERR, done);
    asm.bind(done);
    exit(asm, EXIT_PANIC);
}

/// `extern fn debug_i64(x: i64)`: prints the number in `x0` and a line end to the standard
/// output. It ends the program with a failure where that cannot be written.
pub(crate) fn debug_i64(asm: &mut Assembler) {
    /// The sign, the 19 digits of 2^63 and the line end are 21 bytes, in a frame that
    /// keeps the stack pointer a multiple of 16.
    const BUFFER_SIZE: u32 = 32;
    let (number, ten, quotient, digit) = (Reg::X11, Reg::X12, Reg::X13, Reg::X14);
    // Where the text starts: it is written from its last byte backwards.
    let text = Reg::X9;
    let byte = Reg::X10;
    let imm = |op, rd, rn, imm| Inst::Imm { op, rd, rn, imm };
    let push = |asm: &mut Assembler, value: u64| {
        asm.mov_imm(byte, value);
        asm.push(imm(ImmOp::Sub, text, text, 1));
        asm.push(Inst::Store {
            width: Width::B,
            rt: byte,
            base: text,
            offset: 0,
        });
    };

    asm.push(imm(ImmOp::Sub, Reg::SP, Reg::SP, BUFFER_SIZE));
    asm.push(imm(ImmOp::Add, text, Reg::SP, BUFFER_SIZE));
    push(asm, u64::from(b'\n'));

    // The number without its sign: the least `i64` is its own negative, and read without
    // a sign is 2^63, as it should be.
    let positive = asm.label();
    asm.push(Inst::mov(number, Reg::X0));
    asm.push(Inst::cmp_imm(Reg::X0, 0));
    asm.branch_if(Cond::Ge, positive);
    asm.binary(BinaryOp::Sub, number, Reg::ZR, Reg::X0);
    asm.bind(positive);

    asm.mov_imm(ten, 10);
    let next_digit = asm.label();
    asm.bind(next_digit);
    asm.binary(BinaryOp::Udiv, quotient, number, ten);
    asm.push(Inst::MulAdd {
        op: MulAddOp::Msub,
        rd: digit,
        rn: quotient,
        rm: ten,
        ra: number,
    });
    asm.push(imm(ImmOp::Add, digit, digit, u32::from(b'0')));
    asm.push(imm(ImmOp::Sub, text, text, 1));
    asm.push(Inst::Store {
        width: Width::B,
        rt: digit,
        base: text,
        offset: 0,
    });
    asm.push(Inst::mov(number, quotient));
    asm.push(Inst::cmp_imm(number, 0));
    asm.branch_if(Cond::Ne, next_digit);

    let unsigned = asm.label();
    asm.push(Inst::cmp_imm(Reg::X0, 0));
    asm.branch_if(Cond::Ge, unsigned);
    push(asm, u64::from(b'-'));
    asm.bind(unsigned);

    // From the text's start to the buffer's end.
    asm.push(Inst::mov(Reg::X1, text));
    asm.push(imm(ImmOp::Add, Reg::X2, Reg::SP, BUFFER_SIZE));
    asm.binary(BinaryOp::Sub, Reg::X2, Reg::X2, text);
    let failed = asm.label();
    write_all(asm, STDOUT, failed);
    asm.push(imm(ImmOp::Add, Reg::SP, Reg::SP, BUFFER_SIZE));
    asm.push(Inst::Ret);
    asm.bind(failed);
    exit(asm, EXIT_FAILURE);
}

/// Writes the `x2` bytes at `x1` to a file, in as many writes as the kernel makes of them,
/// and branches to `failed` when one writes nothing. `x0`, `x1`, `x2` and `x8` are lost.
fn write_all(asm: &mut Assembler, fd: u64, failed: Label) {
    let (bytes, len, written) = (Reg::X1, Reg::X2, Reg::X0);
    let more = asm.label();
    asm.bind(more);
    asm.mov_imm(Reg::X0, fd);
    asm.mov_imm(Reg::X8, SYS_WRITE);
    asm.push(Inst::Svc);
    // An error is a negative number, and no byte written would be asked for ever.
    asm.push(Inst::cmp_imm(written, 0));
    asm.branch_if(Cond::Le, failed);
    asm.binary(BinaryOp::Add, bytes, bytes, written);
    asm.binary(BinaryOp::Subs, len, len, written);
    asm.branch_if(Cond::Ne, more);
}

fn exit(asm: &mut Assembler, status: u64) {
    asm.mov_imm(Reg::X0, status);
    asm.mov_imm(Reg::X8, SYS_EXIT_GROUP);
    asm.push(Inst::Svc);
}
