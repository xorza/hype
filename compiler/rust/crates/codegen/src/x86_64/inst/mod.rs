use syntax::FloatType;

use crate::extension::Extension;
use crate::width::Width;
use crate::x86_64::inst::encoding::Encoding;
use crate::x86_64::reg::{FpReg, Reg};

mod encoding;

/// One x86-64 instruction, of the forms the backend writes. Every register is read as 64 bits
/// unless a form says otherwise. The opcodes are those of Intel's
/// [manual](https://www.intel.com/content/www/us/en/developer/articles/technical/intel-sdm.html),
/// volume 2.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Inst {
    /// `mov rd, imm`, in the shortest of its three forms.
    MovImm {
        rd: Reg,
        imm: u64,
    },
    /// `mov rd, rn`.
    Mov {
        rd: Reg,
        rn: Reg,
    },
    /// `mov`, `movzx`, `movsx` or `movsxd` to a register: the low bytes of the operand, the
    /// rest filled as `extension` says.
    Load {
        width: Width,
        extension: Extension,
        rd: Reg,
        from: Operand,
    },
    /// `mov [base + offset], rn`, of the register's low bytes.
    Store {
        width: Width,
        rn: Reg,
        to: Address,
    },
    /// `lea rd, [base + offset]`.
    Lea {
        rd: Reg,
        of: Address,
    },
    /// `lea rd, [rip + distance]`, the distance for the linker to fill.
    LeaRip {
        rd: Reg,
    },
    /// `op rd, rn`: `rd` is the first operand and the result.
    Binary {
        op: BinaryOp,
        rd: Reg,
        rn: Reg,
    },
    /// `op rd, imm`, the number extended with its sign.
    Imm {
        op: BinaryOp,
        rd: Reg,
        imm: i32,
    },
    /// `imul rd, rn`: the low 64 bits of the product, and the overflow flag where a signed one
    /// needs more.
    Imul {
        rd: Reg,
        rn: Reg,
    },
    Unary {
        op: UnaryOp,
        rd: Reg,
    },
    /// `popcnt`, `lzcnt` and `tzcnt`: the last two give 64 of zero.
    Count {
        op: CountOp,
        rd: Reg,
        rn: Reg,
    },
    /// `cqo`: `rdx` is the sign of `rax` in every bit.
    Cqo,
    /// A shift by the low six bits of `rcx`.
    Shift {
        op: ShiftOp,
        rd: Reg,
    },
    /// A shift by a number below 64.
    ShiftImm {
        op: ShiftOp,
        rd: Reg,
        by: u8,
    },
    /// `setcc`: the low byte is 1 where the condition holds and 0 where not. The rest is kept.
    Set {
        cond: Cond,
        rd: Reg,
    },
    Push {
        rn: Reg,
    },
    Pop {
        rd: Reg,
    },
    /// `jmp`: to a place `offset` bytes past the next instruction.
    Jmp {
        offset: i32,
    },
    /// `jcc`, as `jmp`.
    Jcc {
        cond: Cond,
        offset: i32,
    },
    /// `call`, as `jmp`.
    Call {
        offset: i32,
    },
    /// `call rn`: of the function whose address the register holds.
    CallReg {
        rn: Reg,
    },
    /// `call [rip + distance]`: of the function whose address is in the eight bytes there, the
    /// distance for the linker to fill.
    CallRip,
    /// `xchg [base + offset], rn`: the two change places, at once and in one order for every
    /// thread.
    Xchg {
        rn: Reg,
        at: Address,
    },
    /// `lock cmpxchg [base + offset], rn`: where the place holds `rax` it holds `rn` after, and
    /// `rax` is what it held, as `Xchg` runs.
    LockCmpxchg {
        rn: Reg,
        at: Address,
    },
    Ret,
    /// Stops the program: what stands where nothing is run.
    Int3,
    Syscall,
    /// `movd` and `movq`: a general register's bits to a floating-point one.
    MovToFp {
        size: FloatSize,
        rd: FpReg,
        rn: Reg,
    },
    /// `movd` and `movq`: a floating-point register's bits to a general one, the rest zero.
    MovFromFp {
        size: FloatSize,
        rd: Reg,
        rn: FpReg,
    },
    /// `op rd, rn`: `rd` is the first operand and the result.
    Float {
        op: FloatOp,
        size: FloatSize,
        rd: FpReg,
        rn: FpReg,
    },
    /// `sqrtss` and `sqrtsd`.
    Sqrt {
        size: FloatSize,
        rd: FpReg,
        rn: FpReg,
    },
    /// `roundss` and `roundsd`: to a whole number, with no exception for one that is none.
    Round {
        mode: RoundMode,
        size: FloatSize,
        rd: FpReg,
        rn: FpReg,
    },
    /// `vfmadd213ss` and `vfmadd213sd`: `rd = rd * rn + rm`, rounded once.
    MulAdd {
        size: FloatSize,
        rd: FpReg,
        rn: FpReg,
        rm: FpReg,
    },
    /// `ucomiss` and `ucomisd`: the flags of an unsigned comparison of two floats, all three
    /// of zero, parity and carry set where one is a NaN.
    Ucomi {
        size: FloatSize,
        rn: FpReg,
        rm: FpReg,
    },
    /// `cvtsi2ss` and `cvtsi2sd`: the float nearest the signed 64-bit integer.
    IntToFloat {
        size: FloatSize,
        rd: FpReg,
        rn: Reg,
    },
    /// `cvttss2si` and `cvttsd2si`: the signed 64-bit integer of a float with its fraction
    /// dropped.
    FloatToInt {
        size: FloatSize,
        rd: Reg,
        rn: FpReg,
    },
    /// `cvtsd2ss` and `cvtss2sd`: the float of the size `to` nearest that of the other size.
    FloatToFloat {
        to: FloatSize,
        rd: FpReg,
        rn: FpReg,
    },
}

/// A place in memory: a number of bytes above a register, or below it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Address {
    pub(crate) base: Reg,
    pub(crate) offset: i32,
}

/// What an instruction reads that takes a register or memory.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Operand {
    Reg(Reg),
    Mem(Address),
}

/// An operation of two operands, with the number its form with a constant names it by: eight
/// times it is the opcode's part that tells one from another.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum BinaryOp {
    Add = 0,
    Or = 1,
    And = 4,
    Sub = 5,
    Xor = 6,
    /// The flags of a difference, which is dropped.
    Cmp = 7,
}

/// An operation of one operand, with the number its instruction names it by.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum UnaryOp {
    Not = 2,
    /// The carry flag is set but where the operand is zero.
    Neg = 3,
    /// `rdx:rax = rax * rd`, and the carry flag where the high half is not zero.
    Mul = 4,
    /// `rax = rdx:rax / rd` and `rdx` the remainder, without a sign.
    Div = 6,
    /// As `Div`, with a sign. A quotient past 64 bits is a trap.
    Idiv = 7,
}

/// A shift, with the number its instruction names it by.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum ShiftOp {
    Shl = 4,
    Shr = 5,
    Sar = 7,
}

/// A condition on the flags, with the number an instruction holds it as.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Cond {
    /// A signed overflow.
    O = 0,
    /// Unsigned below, and a carry.
    B = 2,
    Ae = 3,
    E = 4,
    Ne = 5,
    Be = 6,
    /// Unsigned above.
    A = 7,
    /// A comparison of floats, one of them a NaN.
    P = 10,
    Np = 11,
    L = 12,
    Ge = 13,
    Le = 14,
    G = 15,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum FloatSize {
    /// An `f32`, with a general register read as its low 32 bits.
    S,
    /// An `f64`.
    D,
}

/// A count of the bits of a register, with its opcode.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum CountOp {
    Ones = 0xb8,
    LeadingZeros = 0xbd,
    TrailingZeros = 0xbc,
}

/// Which way a float goes to a whole number, with the number that says so.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum RoundMode {
    Down = 9,
    Up = 10,
    TowardZero = 11,
}

/// An operation on two floats, with its opcode.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum FloatOp {
    Add = 0x58,
    Mul = 0x59,
    Sub = 0x5c,
    Div = 0x5e,
}

impl From<FloatType> for FloatSize {
    fn from(ty: FloatType) -> Self {
        match ty {
            FloatType::F32 => Self::S,
            FloatType::F64 => Self::D,
        }
    }
}

impl FloatSize {
    /// The prefix that tells the size of an instruction on one float.
    const fn prefix(self) -> u8 {
        match self {
            Self::S => 0xf3,
            Self::D => 0xf2,
        }
    }
}

impl Inst {
    /// The bytes of the instruction. A distance the linker or a label fills in is its last
    /// four.
    pub(crate) fn encode(self) -> Encoding {
        let mut out = Encoding::default();
        match self {
            Self::MovImm { rd, imm } => {
                if let Ok(imm) = u32::try_from(imm) {
                    // The upper half of the register is zeros.
                    out.rex(false, 0, rd.number(), false);
                    out.byte(0xb8 + (rd.number() & 7));
                    out.bytes(&imm.to_le_bytes());
                } else if let Ok(imm) = i32::try_from(imm.cast_signed()) {
                    out.reg(true, &[0xc7], 0, rd.number());
                    out.bytes(&imm.to_le_bytes());
                } else {
                    out.rex(true, 0, rd.number(), false);
                    out.byte(0xb8 + (rd.number() & 7));
                    out.bytes(&imm.to_le_bytes());
                }
            }
            Self::Mov { rd, rn } => out.reg(true, &[0x89], rn.number(), rd.number()),
            Self::Load {
                width,
                extension,
                rd,
                from,
            } => {
                let (is_wide, opcode): (bool, &[u8]) = match (width, extension) {
                    // A write of a register's low half makes the upper one zeros.
                    (Width::B, Extension::Zero) => (false, &[0x0f, 0xb6]),
                    (Width::H, Extension::Zero) => (false, &[0x0f, 0xb7]),
                    (Width::W, Extension::Zero) => (false, &[0x8b]),
                    (Width::B, Extension::Sign) => (true, &[0x0f, 0xbe]),
                    (Width::H, Extension::Sign) => (true, &[0x0f, 0xbf]),
                    (Width::W, Extension::Sign) => (true, &[0x63]),
                    (Width::X, _) => (true, &[0x8b]),
                };
                match from {
                    Operand::Reg(rn) => {
                        out.rex(is_wide, rd.number(), rn.number(), width == Width::B);
                        out.bytes(opcode);
                        out.direct(rd.number(), rn.number());
                    }
                    Operand::Mem(at) => out.mem(is_wide, opcode, rd.number(), at),
                }
            }
            Self::Store { width, rn, to } => {
                if width == Width::H {
                    out.byte(0x66);
                }
                let opcode = if width == Width::B { 0x88 } else { 0x89 };
                let is_byte = width == Width::B;
                out.rex(width == Width::X, rn.number(), to.base.number(), is_byte);
                out.byte(opcode);
                out.indirect(rn.number(), to);
            }
            Self::Lea { rd, of } => out.mem(true, &[0x8d], rd.number(), of),
            Self::LeaRip { rd } => {
                out.rex(true, rd.number(), 0, false);
                out.byte(0x8d);
                // No base: the address of the next instruction, and four bytes.
                out.byte(((rd.number() & 7) << 3) | 5);
                out.bytes(&[0; 4]);
            }
            Self::Binary { op, rd, rn } => {
                out.reg(true, &[8 * op as u8 + 1], rn.number(), rd.number());
            }
            Self::Imm { op, rd, imm } => {
                if let Ok(imm) = i8::try_from(imm) {
                    out.reg(true, &[0x83], op as u8, rd.number());
                    out.bytes(&imm.to_le_bytes());
                } else {
                    out.reg(true, &[0x81], op as u8, rd.number());
                    out.bytes(&imm.to_le_bytes());
                }
            }
            Self::Imul { rd, rn } => out.reg(true, &[0x0f, 0xaf], rd.number(), rn.number()),
            Self::Unary { op, rd } => out.reg(true, &[0xf7], op as u8, rd.number()),
            Self::Count { op, rd, rn } => {
                out.byte(0xf3);
                out.reg(true, &[0x0f, op as u8], rd.number(), rn.number());
            }
            Self::Cqo => out.bytes(&[0x48, 0x99]),
            Self::Shift { op, rd } => out.reg(true, &[0xd3], op as u8, rd.number()),
            Self::ShiftImm { op, rd, by } => {
                assert!(by < 64, "a register has 64 bits");
                out.reg(true, &[0xc1], op as u8, rd.number());
                out.byte(by);
            }
            Self::Set { cond, rd } => {
                out.rex(false, 0, rd.number(), true);
                out.bytes(&[0x0f, 0x90 + cond as u8]);
                out.direct(0, rd.number());
            }
            Self::Push { rn } => {
                out.rex(false, 0, rn.number(), false);
                out.byte(0x50 + (rn.number() & 7));
            }
            Self::Pop { rd } => {
                out.rex(false, 0, rd.number(), false);
                out.byte(0x58 + (rd.number() & 7));
            }
            Self::Jmp { offset } => {
                out.byte(0xe9);
                out.bytes(&offset.to_le_bytes());
            }
            Self::Jcc { cond, offset } => {
                out.bytes(&[0x0f, 0x80 + cond as u8]);
                out.bytes(&offset.to_le_bytes());
            }
            Self::Call { offset } => {
                out.byte(0xe8);
                out.bytes(&offset.to_le_bytes());
            }
            Self::CallReg { rn } => out.reg(false, &[0xff], 2, rn.number()),
            Self::CallRip => out.bytes(&[0xff, 0x15, 0, 0, 0, 0]),
            Self::Xchg { rn, at } => out.mem(true, &[0x87], rn.number(), at),
            Self::LockCmpxchg { rn, at } => {
                out.byte(0xf0);
                out.mem(true, &[0x0f, 0xb1], rn.number(), at);
            }
            Self::Ret => out.byte(0xc3),
            Self::Int3 => out.byte(0xcc),
            Self::Syscall => out.bytes(&[0x0f, 0x05]),
            Self::MovToFp { size, rd, rn } => {
                out.byte(0x66);
                let is_wide = size == FloatSize::D;
                out.reg(is_wide, &[0x0f, 0x6e], rd.number(), rn.number());
            }
            Self::MovFromFp { size, rd, rn } => {
                out.byte(0x66);
                let is_wide = size == FloatSize::D;
                out.reg(is_wide, &[0x0f, 0x7e], rn.number(), rd.number());
            }
            Self::Float { op, size, rd, rn } => {
                out.byte(size.prefix());
                out.reg(false, &[0x0f, op as u8], rd.number(), rn.number());
            }
            Self::Sqrt { size, rd, rn } => {
                out.byte(size.prefix());
                out.reg(false, &[0x0f, 0x51], rd.number(), rn.number());
            }
            Self::Round { mode, size, rd, rn } => {
                out.byte(0x66);
                let opcode = match size {
                    FloatSize::S => 0x0a,
                    FloatSize::D => 0x0b,
                };
                let opcode = [0x0f, 0x3a, opcode];
                out.reg(false, &opcode, rd.number(), rn.number());
                out.byte(mode as u8);
            }
            Self::MulAdd { size, rd, rn, rm } => {
                // The prefix of three bytes that takes a third register: the high bits of the
                // registers in it are turned.
                let high = |number: u8, at: u8| ((number >> 3) ^ 1) << at;
                let is_wide = u8::from(size == FloatSize::D);
                out.byte(0xc4);
                out.byte(high(rd.number(), 7) | (1 << 6) | high(rm.number(), 5) | 2);
                out.byte((is_wide << 7) | ((!rn.number() & 15) << 3) | 1);
                out.byte(0xa9);
                out.direct(rd.number(), rm.number());
            }
            Self::Ucomi { size, rn, rm } => {
                if size == FloatSize::D {
                    out.byte(0x66);
                }
                out.reg(false, &[0x0f, 0x2e], rn.number(), rm.number());
            }
            Self::IntToFloat { size, rd, rn } => {
                out.byte(size.prefix());
                out.reg(true, &[0x0f, 0x2a], rd.number(), rn.number());
            }
            Self::FloatToInt { size, rd, rn } => {
                out.byte(size.prefix());
                out.reg(true, &[0x0f, 0x2c], rd.number(), rn.number());
            }
            Self::FloatToFloat { to, rd, rn } => {
                // The prefix is of the size it is converted from.
                out.byte(match to {
                    FloatSize::S => FloatSize::D.prefix(),
                    FloatSize::D => FloatSize::S.prefix(),
                });
                out.reg(false, &[0x0f, 0x5a], rd.number(), rn.number());
            }
        }
        out
    }
}

#[cfg(test)]
mod tests;
