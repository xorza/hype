use syntax::FloatType;

use crate::aarch64::reg::{FpReg, Reg};
use crate::extension::Extension;
use crate::width::Width;

/// One A64 instruction, of the forms the backend writes. Every register is read as 64 bits
/// unless a form says otherwise.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Inst {
    /// `movz rd, #imm, lsl #(16 * word)`: the register is `imm` at one of its four 16-bit
    /// words and zero elsewhere.
    MovZ { rd: Reg, imm: u16, word: u8 },
    /// `movk`: one 16-bit word of the register is set and the others are kept.
    MovK { rd: Reg, imm: u16, word: u8 },
    /// `add`, `adds`, `sub` or `subs` of a register and a number, which is below 4096 or a
    /// multiple of 4096 below 2^24. `rn` may be the stack pointer; `rd` may be it where the
    /// flags are not set, and the zero register where they are, which is `cmp` and `cmn`.
    Imm {
        op: ImmOp,
        rd: Reg,
        rn: Reg,
        imm: u32,
    },
    /// `rd = rn op rm`.
    Binary {
        op: BinaryOp,
        rd: Reg,
        rn: Reg,
        rm: Reg,
    },
    /// `madd` and `msub`: `rd = ra + rn * rm` and `rd = ra - rn * rm`.
    MulAdd {
        op: MulAddOp,
        rd: Reg,
        rn: Reg,
        rm: Reg,
        ra: Reg,
    },
    /// `sbfm` and `ubfm`, which `sbfx`, `ubfx` and `asr` by a number are written as.
    Bitfield {
        extension: Extension,
        rd: Reg,
        rn: Reg,
        immr: u8,
        imms: u8,
    },
    /// `cset`: 1 where the condition holds and 0 where not.
    Cset { rd: Reg, cond: Cond },
    /// `ccmp rn, #imm, #nzcv, cond`: the flags of `rn - imm` where the condition holds, and
    /// `nzcv` where not.
    Ccmp {
        rn: Reg,
        imm: u8,
        nzcv: u8,
        cond: Cond,
    },
    /// `ldr` and its narrower forms: from `base + offset`, a multiple of the bytes read below
    /// 4096 times them.
    Load {
        kind: LoadKind,
        rt: Reg,
        base: Reg,
        offset: u32,
    },
    /// `str` and its narrower forms, addressed as a load.
    Store {
        width: Width,
        rt: Reg,
        base: Reg,
        offset: u32,
    },
    /// `ldar`: the 8 bytes at `base`, an address that is a multiple of 8, read before any that a
    /// later instruction reads or writes, and after every `stlr` and `stlxr` before it.
    Ldar { rt: Reg, base: Reg },
    /// `stlr`: written after all an earlier instruction read or wrote.
    Stlr { rt: Reg, base: Reg },
    /// `ldaxr`: as `ldar`, and this processor watches the place.
    Ldaxr { rt: Reg, base: Reg },
    /// `stlxr`: as `stlr` where no other wrote to the place since the `ldaxr` of it, and `status`
    /// is 0; else it writes nothing and `status` is 1. It is none of the other two.
    Stlxr { status: Reg, rt: Reg, base: Reg },
    /// `stp rt, rt2, [base, #offset]!`: the base moves by the offset, a multiple of 8 from
    /// -512 to 504, then holds the pair.
    StpPre {
        rt: Reg,
        rt2: Reg,
        base: Reg,
        offset: i16,
    },
    /// `ldp rt, rt2, [base], #offset`: the pair is read, then the base moves.
    LdpPost {
        rt: Reg,
        rt2: Reg,
        base: Reg,
        offset: i16,
    },
    /// `b`: to an instruction `offset` instructions on, 26 bits with a sign.
    B { offset: i32 },
    /// `bl`: as `b`, and `x30` holds where to return to.
    Bl { offset: i32 },
    /// `b.cond`: 19 bits with a sign.
    BCond { cond: Cond, offset: i32 },
    /// `blr rn`: a call of the function whose address the register holds.
    Blr { rn: Reg },
    /// `ret`, to `x30`.
    Ret,
    /// `adrp rd`, with no address yet: a linker's relocation fills it.
    Adrp { rd: Reg },
    /// `svc #0`: a system call.
    Svc,
    /// `fmov` of a general register's bits to a floating-point one.
    FmovToFp { size: FloatSize, rd: FpReg, rn: Reg },
    /// `fmov` of a floating-point register's bits to a general one, the rest of it zero.
    FmovFromFp { size: FloatSize, rd: Reg, rn: FpReg },
    Float {
        op: FloatOp,
        size: FloatSize,
        rd: FpReg,
        rn: FpReg,
        rm: FpReg,
    },
    /// `fneg`, `fsqrt`, `frintm`, `frintp` and `frintz`.
    FloatUnary {
        op: FloatUnaryOp,
        size: FloatSize,
        rd: FpReg,
        rn: FpReg,
    },
    /// `fmadd`: `rd = rn * rm + ra`, rounded once.
    Fmadd {
        size: FloatSize,
        rd: FpReg,
        rn: FpReg,
        rm: FpReg,
        ra: FpReg,
    },
    /// `clz`: the zeros above the first one, 64 of zero.
    Clz { rd: Reg, rn: Reg },
    /// `rbit`: the bits in the other order.
    Rbit { rd: Reg, rn: Reg },
    /// `cnt rd.8b, rn.8b`: the ones of each of the low eight bytes.
    Cnt { rd: FpReg, rn: FpReg },
    /// `addv rd, rn.8b`: the sum of the low eight bytes, the rest zero.
    Addv { rd: FpReg, rn: FpReg },
    /// `fcmp`: the flags of comparing two floats.
    Fcmp {
        size: FloatSize,
        rn: FpReg,
        rm: FpReg,
    },
    /// `scvtf` and `ucvtf`: the float nearest the 64-bit integer, read with a sign or
    /// without as `extension` says.
    IntToFloat {
        extension: Extension,
        size: FloatSize,
        rd: FpReg,
        rn: Reg,
    },
    /// `fcvtzs` and `fcvtzu`: the 64-bit integer of a float with its fraction dropped,
    /// with a sign or without as `extension` says.
    FloatToInt {
        extension: Extension,
        size: FloatSize,
        rd: Reg,
        rn: FpReg,
    },
    /// `fcvt`: the float of the size `to` nearest the float of the other size.
    Fcvt { to: FloatSize, rd: FpReg, rn: FpReg },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum ImmOp {
    Add,
    Adds,
    Sub,
    Subs,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum BinaryOp {
    Add,
    Adds,
    Sub,
    Subs,
    And,
    Orr,
    Eor,
    /// `rn | !rm`.
    Orn,
    Udiv,
    Sdiv,
    /// A shift by the low six bits of `rm`.
    Lsl,
    Lsr,
    Asr,
    /// The high 64 bits of the 128-bit product.
    Smulh,
    Umulh,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum MulAddOp {
    Madd,
    Msub,
}

/// A load, named as its instruction is: `b`, `h` and `w` read 1, 2 and 4 bytes and fill the
/// register with zeros, `sb`, `sh` and `sw` with the sign, and `x` reads all 8.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum LoadKind {
    B,
    H,
    W,
    X,
    Sb,
    Sh,
    Sw,
}

/// A condition on the flags, with the number an instruction holds it as. The number with its
/// lowest bit flipped is the condition that holds exactly where this one does not.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Cond {
    Eq = 0,
    Ne = 1,
    /// Unsigned at least, and a carry.
    Hs = 2,
    /// Unsigned below, and no carry.
    Lo = 3,
    /// Negative, and a float below.
    Mi = 4,
    /// A signed overflow.
    Vs = 6,
    /// Unsigned above.
    Hi = 8,
    /// Unsigned at most, and a float at most.
    Ls = 9,
    Ge = 10,
    Lt = 11,
    Gt = 12,
    Le = 13,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum FloatSize {
    /// An `f32`, with a general register read as its low 32 bits.
    S,
    /// An `f64`.
    D,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum FloatOp {
    Add,
    Sub,
    Mul,
    Div,
}

/// An operation on one float, with its opcode.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum FloatUnaryOp {
    Neg = 0x1e21_4000,
    Sqrt = 0x1e21_c000,
    /// To a whole number not above it.
    Floor = 0x1e25_4000,
    Ceil = 0x1e24_c000,
    Trunc = 0x1e25_c000,
}

impl LoadKind {
    pub(crate) const fn new(width: Width, extension: Extension) -> Self {
        match (width, extension) {
            (Width::B, Extension::Zero) => Self::B,
            (Width::H, Extension::Zero) => Self::H,
            (Width::W, Extension::Zero) => Self::W,
            (Width::B, Extension::Sign) => Self::Sb,
            (Width::H, Extension::Sign) => Self::Sh,
            (Width::W, Extension::Sign) => Self::Sw,
            (Width::X, _) => Self::X,
        }
    }

    pub(crate) const fn width(self) -> Width {
        match self {
            Self::B | Self::Sb => Width::B,
            Self::H | Self::Sh => Width::H,
            Self::W | Self::Sw => Width::W,
            Self::X => Width::X,
        }
    }
}

impl Inst {
    /// How far a `b` and a `bl` reach, in instructions: 26 bits with a sign.
    pub(crate) const BRANCH_REACH: i32 = 1 << 25;
    /// How far a `b.cond` reaches, in instructions: 19 bits with a sign.
    pub(crate) const COND_REACH: i32 = 1 << 18;
    /// The largest number an `Imm` takes, and one more than the largest offset it reaches
    /// in two instructions.
    pub(crate) const IMM_END: u32 = 1 << 24;

    /// `mov rd, rm`.
    pub(crate) const fn mov(rd: Reg, rm: Reg) -> Self {
        Self::Binary {
            op: BinaryOp::Orr,
            rd,
            rn: Reg::ZR,
            rm,
        }
    }

    /// `cmp rn, rm`: the flags of `rn - rm`.
    pub(crate) const fn cmp(rn: Reg, rm: Reg) -> Self {
        Self::Binary {
            op: BinaryOp::Subs,
            rd: Reg::ZR,
            rn,
            rm,
        }
    }

    /// `cmp rn, #imm`.
    pub(crate) const fn cmp_imm(rn: Reg, imm: u32) -> Self {
        Self::Imm {
            op: ImmOp::Subs,
            rd: Reg::ZR,
            rn,
            imm,
        }
    }

    /// `rd` is the low `bits` bits of `rn`, the rest filled as `extension` says: `sbfx` and
    /// `ubfx` from bit 0.
    pub(crate) fn extend(extension: Extension, rd: Reg, rn: Reg, bits: u8) -> Self {
        assert!((1..=64).contains(&bits));
        Self::Bitfield {
            extension,
            rd,
            rn,
            immr: 0,
            imms: bits - 1,
        }
    }

    /// `asr rd, rn, #63`: every bit is the sign of `rn`.
    pub(crate) const fn sign_of(rd: Reg, rn: Reg) -> Self {
        Self::Bitfield {
            extension: Extension::Sign,
            rd,
            rn,
            immr: 63,
            imms: 63,
        }
    }

    /// The four bytes of the instruction, as memory holds them.
    pub(crate) fn encode(self) -> [u8; 4] {
        self.word().to_le_bytes()
    }

    fn word(self) -> u32 {
        // The low `bits` bits of a number that fits them with a sign.
        let signed = |value: i32, bits: u32| {
            let limit = 1_i32 << (bits - 1);
            assert!((-limit..limit).contains(&value), "{value} in {bits} bits");
            value.cast_unsigned() & ((1 << bits) - 1)
        };
        match self {
            Self::MovZ { rd, imm, word } | Self::MovK { rd, imm, word } => {
                assert!(word < 4);
                let base = match self {
                    Self::MovZ { .. } => 0xd280_0000,
                    _ => 0xf280_0000,
                };
                base | (u32::from(word) << 21) | (u32::from(imm) << 5) | rd.or_zr()
            }
            Self::Imm { op, rd, rn, imm } => {
                let (base, rd) = match op {
                    ImmOp::Add => (0x9100_0000, rd.or_sp()),
                    ImmOp::Adds => (0xb100_0000, rd.or_zr()),
                    ImmOp::Sub => (0xd100_0000, rd.or_sp()),
                    ImmOp::Subs => (0xf100_0000, rd.or_zr()),
                };
                // The number as it is, or its upper 12 bits with the bit that shifts them.
                let imm = if imm < 1 << 12 {
                    imm << 10
                } else {
                    assert!(imm < Self::IMM_END, "{imm} is past 24 bits");
                    assert_eq!(imm & 0xfff, 0, "{imm} is in neither half");
                    (1 << 22) | (imm >> 12 << 10)
                };
                base | imm | (rn.or_sp() << 5) | rd
            }
            Self::Binary { op, rd, rn, rm } => {
                let base = match op {
                    BinaryOp::Add => 0x8b00_0000,
                    BinaryOp::Adds => 0xab00_0000,
                    BinaryOp::Sub => 0xcb00_0000,
                    BinaryOp::Subs => 0xeb00_0000,
                    BinaryOp::And => 0x8a00_0000,
                    BinaryOp::Orr => 0xaa00_0000,
                    BinaryOp::Eor => 0xca00_0000,
                    BinaryOp::Orn => 0xaa20_0000,
                    BinaryOp::Udiv => 0x9ac0_0800,
                    BinaryOp::Sdiv => 0x9ac0_0c00,
                    BinaryOp::Lsl => 0x9ac0_2000,
                    BinaryOp::Lsr => 0x9ac0_2400,
                    BinaryOp::Asr => 0x9ac0_2800,
                    BinaryOp::Smulh => 0x9b40_7c00,
                    BinaryOp::Umulh => 0x9bc0_7c00,
                };
                base | (rm.or_zr() << 16) | (rn.or_zr() << 5) | rd.or_zr()
            }
            Self::MulAdd { op, rd, rn, rm, ra } => {
                let base = match op {
                    MulAddOp::Madd => 0x9b00_0000,
                    MulAddOp::Msub => 0x9b00_8000,
                };
                base | (rm.or_zr() << 16) | (ra.or_zr() << 10) | (rn.or_zr() << 5) | rd.or_zr()
            }
            Self::Bitfield {
                extension,
                rd,
                rn,
                immr,
                imms,
            } => {
                assert!(immr < 64);
                assert!(imms < 64);
                let base = match extension {
                    Extension::Sign => 0x9340_0000,
                    Extension::Zero => 0xd340_0000,
                };
                let fields = (u32::from(immr) << 16) | (u32::from(imms) << 10);
                base | fields | (rn.or_zr() << 5) | rd.or_zr()
            }
            // `csinc rd, xzr, xzr, cond` is 1 where its condition does not hold.
            Self::Cset { rd, cond } => 0x9a9f_07e0 | ((cond as u32 ^ 1) << 12) | rd.or_zr(),
            Self::Ccmp {
                rn,
                imm,
                nzcv,
                cond,
            } => {
                assert!(imm < 32);
                assert!(nzcv < 16);
                let fields = (u32::from(imm) << 16) | ((cond as u32) << 12);
                0xfa40_0800 | fields | (rn.or_zr() << 5) | u32::from(nzcv)
            }
            Self::Load {
                kind,
                rt,
                base,
                offset,
            } => {
                let word = match kind {
                    LoadKind::B => 0x3940_0000,
                    LoadKind::Sb => 0x3980_0000,
                    LoadKind::H => 0x7940_0000,
                    LoadKind::Sh => 0x7980_0000,
                    LoadKind::W => 0xb940_0000,
                    LoadKind::Sw => 0xb980_0000,
                    LoadKind::X => 0xf940_0000,
                };
                word | (Self::scaled(offset, kind.width()) << 10) | (base.or_sp() << 5) | rt.or_zr()
            }
            Self::Store {
                width,
                rt,
                base,
                offset,
            } => {
                let word = match width {
                    Width::B => 0x3900_0000,
                    Width::H => 0x7900_0000,
                    Width::W => 0xb900_0000,
                    Width::X => 0xf900_0000,
                };
                word | (Self::scaled(offset, width) << 10) | (base.or_sp() << 5) | rt.or_zr()
            }
            Self::Ldar { rt, base } => 0xc8df_fc00 | (base.or_sp() << 5) | rt.or_zr(),
            Self::Stlr { rt, base } => 0xc89f_fc00 | (base.or_sp() << 5) | rt.or_zr(),
            Self::Ldaxr { rt, base } => 0xc85f_fc00 | (base.or_sp() << 5) | rt.or_zr(),
            Self::Stlxr { status, rt, base } => {
                assert_ne!(status, rt, "the status is apart from what is written");
                assert_ne!(status, base, "the status is apart from the address");
                0xc800_fc00 | (status.or_zr() << 16) | (base.or_sp() << 5) | rt.or_zr()
            }
            Self::StpPre {
                rt,
                rt2,
                base,
                offset,
            }
            | Self::LdpPost {
                rt,
                rt2,
                base,
                offset,
            } => {
                let word = match self {
                    Self::StpPre { .. } => 0xa980_0000,
                    _ => 0xa8c0_0000,
                };
                assert_eq!(offset % 8, 0, "a pair moves by 8 bytes");
                let offset = signed(i32::from(offset / 8), 7);
                word | (offset << 15) | (rt2.or_zr() << 10) | (base.or_sp() << 5) | rt.or_zr()
            }
            Self::B { offset } => 0x1400_0000 | signed(offset, 26),
            Self::Bl { offset } => 0x9400_0000 | signed(offset, 26),
            Self::BCond { cond, offset } => 0x5400_0000 | (signed(offset, 19) << 5) | cond as u32,
            Self::Blr { rn } => 0xd63f_0000 | (rn.or_zr() << 5),
            Self::Ret => 0xd65f_0000 | (Reg::LR.or_zr() << 5),
            Self::Adrp { rd } => 0x9000_0000 | rd.or_zr(),
            Self::Svc => 0xd400_0001,
            Self::FmovToFp { size, rd, rn } => {
                let word = match size {
                    FloatSize::S => 0x1e27_0000,
                    FloatSize::D => 0x9e67_0000,
                };
                word | (rn.or_zr() << 5) | rd.number()
            }
            Self::FmovFromFp { size, rd, rn } => {
                let word = match size {
                    FloatSize::S => 0x1e26_0000,
                    FloatSize::D => 0x9e66_0000,
                };
                word | (rn.number() << 5) | rd.or_zr()
            }
            Self::Float {
                op,
                size,
                rd,
                rn,
                rm,
            } => {
                let word = match op {
                    FloatOp::Mul => 0x1e20_0800,
                    FloatOp::Div => 0x1e20_1800,
                    FloatOp::Add => 0x1e20_2800,
                    FloatOp::Sub => 0x1e20_3800,
                };
                word | size.field() | (rm.number() << 16) | (rn.number() << 5) | rd.number()
            }
            Self::FloatUnary { op, size, rd, rn } => {
                op as u32 | size.field() | (rn.number() << 5) | rd.number()
            }
            Self::Fmadd {
                size,
                rd,
                rn,
                rm,
                ra,
            } => {
                let factors = (rm.number() << 16) | (rn.number() << 5);
                0x1f00_0000 | size.field() | factors | (ra.number() << 10) | rd.number()
            }
            Self::Clz { rd, rn } => 0xdac0_1000 | (rn.or_zr() << 5) | rd.or_zr(),
            Self::Rbit { rd, rn } => 0xdac0_0000 | (rn.or_zr() << 5) | rd.or_zr(),
            Self::Cnt { rd, rn } => 0x0e20_5800 | (rn.number() << 5) | rd.number(),
            Self::Addv { rd, rn } => 0x0e31_b800 | (rn.number() << 5) | rd.number(),
            Self::Fcmp { size, rn, rm } => {
                0x1e20_2000 | size.field() | (rm.number() << 16) | (rn.number() << 5)
            }
            Self::IntToFloat {
                extension,
                size,
                rd,
                rn,
            } => {
                let unsigned = match extension {
                    Extension::Sign => 0,
                    Extension::Zero => 1 << 16,
                };
                0x9e22_0000 | unsigned | size.field() | (rn.or_zr() << 5) | rd.number()
            }
            Self::FloatToInt {
                extension,
                size,
                rd,
                rn,
            } => {
                let unsigned = match extension {
                    Extension::Sign => 0,
                    Extension::Zero => 1 << 16,
                };
                0x9e38_0000 | unsigned | size.field() | (rn.number() << 5) | rd.or_zr()
            }
            Self::Fcvt { to, rd, rn } => {
                let word = match to {
                    FloatSize::D => 0x1e22_c000,
                    FloatSize::S => 0x1e62_4000,
                };
                word | (rn.number() << 5) | rd.number()
            }
        }
    }

    /// An offset as a load and a store hold it: counted in the bytes they move, in 12 bits.
    fn scaled(offset: u32, width: Width) -> u32 {
        assert!(Self::is_scaled(offset, width));
        offset / width.bytes()
    }

    /// Whether a load or a store of `width` reaches `offset` from its base by itself.
    pub(crate) const fn is_scaled(offset: u32, width: Width) -> bool {
        let bytes = width.bytes();
        offset.is_multiple_of(bytes) && offset / bytes < 1 << 12
    }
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
    /// The bit that tells an `f64` operation from an `f32` one.
    const fn field(self) -> u32 {
        match self {
            Self::S => 0,
            Self::D => 1 << 22,
        }
    }
}

#[cfg(test)]
mod tests;
