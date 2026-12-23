#![expect(
    clippy::decimal_bitwise_operands,
    reason = "a register is named by its number in decimal, as `x30` is"
)]

use alloc::vec::Vec;

use super::*;

const X0: Reg = Reg::X0;
const X30: Reg = Reg::LR;
const SP: Reg = Reg::SP;
const ZR: Reg = Reg::ZR;
const V0: FpReg = FpReg::V0;
const V1: FpReg = FpReg::V1;
const V31: FpReg = FpReg::v(31);

/// Every instruction with the word it is, the differences listed first.
fn assert_words(cases: &[(Inst, u32)]) {
    let wrong: Vec<_> = cases
        .iter()
        .filter(|(inst, word)| inst.encode() != word.to_le_bytes())
        .map(|(inst, word)| (inst, *word, u32::from_le_bytes(inst.encode())))
        .collect();
    assert!(wrong.is_empty(), "{wrong:#x?}");
}

#[test]
fn a_word_of_a_number_is_moved_at_each_end() {
    let movz = |rd, imm, word| Inst::MovZ { rd, imm, word };
    let movk = |rd, imm, word| Inst::MovK { rd, imm, word };
    assert_words(&[
        // The word number at bit 21, the number at bit 5, the register at bit 0.
        (movz(X0, 0, 0), 0xd280_0000),
        (
            movz(X30, 0xffff, 3),
            0xd280_0000 | (3 << 21) | (0xffff << 5) | 30,
        ),
        (movz(Reg::X9, 0x1234, 1), 0xd2a2_4689),
        (movk(X0, 0, 0), 0xf280_0000),
        (
            movk(X30, 0xffff, 3),
            0xf280_0000 | (3 << 21) | (0xffff << 5) | 30,
        ),
    ]);
}

#[test]
fn a_number_is_added_in_either_half_of_24_bits() {
    let imm = |op, rd, rn, imm| Inst::Imm { op, rd, rn, imm };
    assert_words(&[
        // The number at bit 10, and bit 22 where it is the upper half; `rn` at bit 5.
        (imm(ImmOp::Add, X0, X0, 0), 0x9100_0000),
        (
            imm(ImmOp::Add, SP, SP, 4095),
            0x9100_0000 | (0xfff << 10) | (31 << 5) | 31,
        ),
        (
            imm(ImmOp::Add, X30, X30, 4096),
            0x9100_0000 | (1 << 22) | (1 << 10) | (30 << 5) | 30,
        ),
        (imm(ImmOp::Add, Reg::X16, SP, 0xff_f000), 0x917f_fff0),
        // `cmn x0, #1`: the result goes to the zero register.
        (imm(ImmOp::Adds, ZR, X0, 1), 0xb100_0000 | (1 << 10) | 31),
        (imm(ImmOp::Adds, X30, X30, 4095), 0xb13f_ffde),
        (imm(ImmOp::Sub, SP, SP, 4095), 0xd13f_ffff),
        (imm(ImmOp::Sub, X0, X30, 0xff_f000), 0xd17f_ffc0),
        (Inst::cmp_imm(X0, 0), 0xf100_001f),
        (imm(ImmOp::Subs, X30, SP, 4095), 0xf13f_fffe),
    ]);
}

#[test]
#[should_panic(expected = "4097 is in neither half")]
fn a_number_across_both_halves_is_no_instruction() {
    let _ = Inst::Imm {
        op: ImmOp::Add,
        rd: X0,
        rn: X0,
        imm: 4097,
    }
    .encode();
}

#[test]
#[should_panic(expected = "16777216 is past 24 bits")]
fn a_number_of_25_bits_is_no_instruction() {
    let _ = Inst::Imm {
        op: ImmOp::Sub,
        rd: X0,
        rn: X0,
        imm: Inst::IMM_END,
    }
    .encode();
}

#[test]
fn two_registers_give_a_third() {
    let binary = |op, rd, rn, rm| Inst::Binary { op, rd, rn, rm };
    assert_words(&[
        // `rm` at bit 16, `rn` at bit 5, `rd` at bit 0.
        (binary(BinaryOp::Add, X0, X0, X0), 0x8b00_0000),
        (
            binary(BinaryOp::Add, X30, X30, X30),
            0x8b00_0000 | (30 << 16) | (30 << 5) | 30,
        ),
        (
            binary(BinaryOp::Adds, X0, X30, ZR),
            0xab00_0000 | (31 << 16) | (30 << 5),
        ),
        (
            binary(BinaryOp::Sub, X30, X0, X30),
            0xcb00_0000 | (30 << 16) | 30,
        ),
        (Inst::cmp(X0, X30), 0xeb00_0000 | (30 << 16) | 31),
        (binary(BinaryOp::And, X0, X30, X0), 0x8a00_0000 | (30 << 5)),
        (Inst::mov(X30, X0), 0xaa00_0000 | (31 << 5) | 30),
        (binary(BinaryOp::Eor, X0, X0, X30), 0xca00_0000 | (30 << 16)),
        // `mvn x30, x0`.
        (
            binary(BinaryOp::Orn, X30, ZR, X0),
            0xaa20_0000 | (31 << 5) | 30,
        ),
        (binary(BinaryOp::Udiv, X0, X30, X0), 0x9ac0_0800 | (30 << 5)),
        (
            binary(BinaryOp::Sdiv, X30, X0, X30),
            0x9ac0_0c00 | (30 << 16) | 30,
        ),
        (binary(BinaryOp::Lsl, X0, X30, X0), 0x9ac0_2000 | (30 << 5)),
        (
            binary(BinaryOp::Lsr, X30, X0, X30),
            0x9ac0_2400 | (30 << 16) | 30,
        ),
        (binary(BinaryOp::Asr, X0, X0, X30), 0x9ac0_2800 | (30 << 16)),
        (binary(BinaryOp::Smulh, X30, X0, X0), 0x9b40_7c00 | 30),
        (
            binary(BinaryOp::Umulh, X0, X30, X30),
            0x9bc0_7c00 | (30 << 16) | (30 << 5),
        ),
    ]);
}

#[test]
fn a_product_is_added_to_a_register_or_taken_from_it() {
    let mul_add = |op, rd, rn, rm, ra| Inst::MulAdd { op, rd, rn, rm, ra };
    assert_words(&[
        // `rm` at bit 16, `ra` at bit 10, `rn` at bit 5. `mul x0, x30, x0` adds to zero.
        (
            mul_add(MulAddOp::Madd, X0, X30, X0, ZR),
            0x9b00_0000 | (31 << 10) | (30 << 5),
        ),
        (
            mul_add(MulAddOp::Madd, X30, X0, X30, X0),
            0x9b00_0000 | (30 << 16) | 30,
        ),
        (
            mul_add(MulAddOp::Msub, X0, X0, X30, X30),
            0x9b00_8000 | (30 << 16) | (30 << 10),
        ),
        (
            mul_add(MulAddOp::Msub, X30, X30, X0, X0),
            0x9b00_8000 | (30 << 5) | 30,
        ),
    ]);
}

#[test]
fn the_low_bits_of_a_register_are_extended() {
    assert_words(&[
        // The count of bits less one at bit 10: `sbfx x0, x30, #0, #1`.
        (
            Inst::extend(Extension::Sign, X0, X30, 1),
            0x9340_0000 | (30 << 5),
        ),
        (
            Inst::extend(Extension::Sign, X30, X0, 64),
            0x9340_0000 | (63 << 10) | 30,
        ),
        (
            Inst::extend(Extension::Zero, X0, X30, 1),
            0xd340_0000 | (30 << 5),
        ),
        (
            Inst::extend(Extension::Zero, X30, X0, 64),
            0xd340_0000 | (63 << 10) | 30,
        ),
        // `asr x0, x30, #63`: the shift at bit 16.
        (
            Inst::sign_of(X0, X30),
            0x9340_0000 | (63 << 16) | (63 << 10) | (30 << 5),
        ),
    ]);
}

#[test]
fn a_condition_becomes_a_number() {
    let cset = |rd, cond| Inst::Cset { rd, cond };
    assert_words(&[
        // The condition that does not hold at bit 12: `ne`, 1, for `cset x0, eq`.
        (cset(X0, Cond::Eq), 0x9a9f_07e0 | (1 << 12)),
        (cset(X30, Cond::Ne), 0x9a9f_07e0 | 30),
        (cset(X0, Cond::Hs), 0x9a9f_07e0 | (3 << 12)),
        (cset(X0, Cond::Lo), 0x9a9f_07e0 | (2 << 12)),
        (cset(X0, Cond::Mi), 0x9a9f_07e0 | (5 << 12)),
        (cset(X0, Cond::Vs), 0x9a9f_07e0 | (7 << 12)),
        (cset(X0, Cond::Hi), 0x9a9f_07e0 | (9 << 12)),
        (cset(X0, Cond::Ls), 0x9a9f_07e0 | (8 << 12)),
        (cset(X0, Cond::Ge), 0x9a9f_07e0 | (11 << 12)),
        (cset(X0, Cond::Lt), 0x9a9f_07e0 | (10 << 12)),
        (cset(X0, Cond::Gt), 0x9a9f_07e0 | (13 << 12)),
        (cset(X30, Cond::Le), 0x9a9f_07e0 | (12 << 12) | 30),
    ]);
    let ccmp = |rn, imm, nzcv, cond| Inst::Ccmp {
        rn,
        imm,
        nzcv,
        cond,
    };
    assert_words(&[
        // The number at bit 16, the condition at bit 12, the flags at bit 0.
        (ccmp(X0, 0, 0, Cond::Eq), 0xfa40_0800),
        (
            ccmp(X30, 31, 15, Cond::Le),
            0xfa40_0800 | (31 << 16) | (13 << 12) | (30 << 5) | 15,
        ),
    ]);
}

#[test]
fn a_value_is_loaded_and_stored_at_each_end_of_its_reach() {
    let load = |kind, rt, base, offset| Inst::Load {
        kind,
        rt,
        base,
        offset,
    };
    let store = |width, rt, base, offset| Inst::Store {
        width,
        rt,
        base,
        offset,
    };
    // The offset counted in the bytes moved at bit 10, so 4095 of them is the last.
    let last = (0xfff << 10) | (31 << 5) | 30;
    assert_words(&[
        (load(LoadKind::B, X0, X30, 0), 0x3940_0000 | (30 << 5)),
        (load(LoadKind::B, X30, SP, 4095), 0x3940_0000 | last),
        (load(LoadKind::Sb, X0, X30, 0), 0x3980_0000 | (30 << 5)),
        (load(LoadKind::Sb, X30, SP, 4095), 0x3980_0000 | last),
        (load(LoadKind::H, X0, X30, 0), 0x7940_0000 | (30 << 5)),
        (load(LoadKind::H, X30, SP, 8190), 0x7940_0000 | last),
        (load(LoadKind::Sh, X0, X30, 0), 0x7980_0000 | (30 << 5)),
        (load(LoadKind::Sh, X30, SP, 8190), 0x7980_0000 | last),
        (load(LoadKind::W, X0, X30, 0), 0xb940_0000 | (30 << 5)),
        (load(LoadKind::W, X30, SP, 16380), 0xb940_0000 | last),
        (load(LoadKind::Sw, X0, X30, 0), 0xb980_0000 | (30 << 5)),
        (load(LoadKind::Sw, X30, SP, 16380), 0xb980_0000 | last),
        (load(LoadKind::X, X0, X30, 0), 0xf940_0000 | (30 << 5)),
        (load(LoadKind::X, X30, SP, 32760), 0xf940_0000 | last),
        (store(Width::B, X0, X30, 0), 0x3900_0000 | (30 << 5)),
        (store(Width::B, X30, SP, 4095), 0x3900_0000 | last),
        (store(Width::H, X0, X30, 0), 0x7900_0000 | (30 << 5)),
        (store(Width::H, X30, SP, 8190), 0x7900_0000 | last),
        (store(Width::W, X0, X30, 0), 0xb900_0000 | (30 << 5)),
        (store(Width::W, X30, SP, 16380), 0xb900_0000 | last),
        (store(Width::X, X0, X30, 0), 0xf900_0000 | (30 << 5)),
        // `str xzr, [sp, #32760]`.
        (
            store(Width::X, ZR, SP, 32760),
            0xf900_0000 | (0xfff << 10) | (31 << 5) | 31,
        ),
    ]);

    // Past the last, or between two of them, a load takes an address in a register.
    assert!(Inst::is_scaled(32760, Width::X));
    assert!(!Inst::is_scaled(32768, Width::X));
    assert!(!Inst::is_scaled(32764, Width::X));
    assert!(Inst::is_scaled(4095, Width::B));
    assert!(!Inst::is_scaled(4096, Width::B));
    assert!(!Inst::is_scaled(2, Width::W));
}

#[test]
fn a_pair_is_pushed_and_popped() {
    let push = |rt, rt2, base, offset| Inst::StpPre {
        rt,
        rt2,
        base,
        offset,
    };
    let pop = |rt, rt2, base, offset| Inst::LdpPost {
        rt,
        rt2,
        base,
        offset,
    };
    assert_words(&[
        // The offset in words of 8 bytes, 7 bits with a sign, at bit 15: -64 is 0x40. The
        // second register at bit 10.
        (
            push(X0, X30, SP, -512),
            0xa980_0000 | (0x40 << 15) | (30 << 10) | (31 << 5),
        ),
        (
            push(X30, X0, Reg::X1, 504),
            0xa980_0000 | (0x3f << 15) | (1 << 5) | 30,
        ),
        // -2 words is 0x7e: `stp x29, x30, [sp, #-16]!`.
        (push(Reg::FP, X30, SP, -16), 0xa9bf_7bfd),
        (
            pop(X0, X30, SP, -512),
            0xa8c0_0000 | (0x40 << 15) | (30 << 10) | (31 << 5),
        ),
        (
            pop(X30, X0, Reg::X1, 504),
            0xa8c0_0000 | (0x3f << 15) | (1 << 5) | 30,
        ),
        (pop(Reg::FP, X30, SP, 16), 0xa8c1_7bfd),
    ]);
}

#[test]
fn a_branch_reaches_each_end_of_its_field() {
    assert_words(&[
        // 26 bits with a sign, counted in instructions.
        (Inst::B { offset: 0 }, 0x1400_0000),
        (Inst::B { offset: 1 }, 0x1400_0001),
        (Inst::B { offset: -1 }, 0x17ff_ffff),
        (
            Inst::B {
                offset: Inst::BRANCH_REACH - 1,
            },
            0x15ff_ffff,
        ),
        (
            Inst::B {
                offset: -Inst::BRANCH_REACH,
            },
            0x1600_0000,
        ),
        (Inst::Bl { offset: 0 }, 0x9400_0000),
        (
            Inst::Bl {
                offset: Inst::BRANCH_REACH - 1,
            },
            0x95ff_ffff,
        ),
        (
            Inst::Bl {
                offset: -Inst::BRANCH_REACH,
            },
            0x9600_0000,
        ),
        // 19 bits with a sign at bit 5, the condition at bit 0.
        (
            Inst::BCond {
                cond: Cond::Eq,
                offset: 0,
            },
            0x5400_0000,
        ),
        (
            Inst::BCond {
                cond: Cond::Le,
                offset: Inst::COND_REACH - 1,
            },
            0x5400_0000 | (0x3_ffff << 5) | 13,
        ),
        (
            Inst::BCond {
                cond: Cond::Ne,
                offset: -Inst::COND_REACH,
            },
            0x5400_0000 | (0x4_0000 << 5) | 1,
        ),
        (
            Inst::BCond {
                cond: Cond::Vs,
                offset: 1,
            },
            0x5400_0000 | (1 << 5) | 6,
        ),
        (Inst::Blr { rn: Reg::X16 }, 0xd63f_0200),
        (Inst::Ret, 0xd65f_03c0),
        (Inst::Adrp { rd: X0 }, 0x9000_0000),
        (Inst::Adrp { rd: X30 }, 0x9000_001e),
        (Inst::Svc, 0xd400_0001),
    ]);
}

#[test]
#[should_panic(expected = "262144 in 19 bits")]
fn a_branch_past_its_reach_is_no_instruction() {
    let _ = Inst::BCond {
        cond: Cond::Eq,
        offset: Inst::COND_REACH,
    }
    .encode();
}

#[test]
fn floats_move_and_compute_in_both_sizes() {
    let to_fp = |size, rd, rn| Inst::FmovToFp { size, rd, rn };
    let from_fp = |size, rd, rn| Inst::FmovFromFp { size, rd, rn };
    let unary = |op, size, rd, rn| Inst::FloatUnary { op, size, rd, rn };
    let float = |op, size, rd, rn, rm| Inst::Float {
        op,
        size,
        rd,
        rn,
        rm,
    };
    let (s, d) = (FloatSize::S, FloatSize::D);
    assert_words(&[
        // The source at bit 5 and the destination at bit 0, whichever kind each is.
        (to_fp(s, V0, X30), 0x1e27_0000 | (30 << 5)),
        (to_fp(s, V31, X0), 0x1e27_0000 | 31),
        (to_fp(d, V0, X30), 0x9e67_0000 | (30 << 5)),
        (to_fp(d, V31, X0), 0x9e67_0000 | 31),
        (from_fp(s, X0, V31), 0x1e26_0000 | (31 << 5)),
        (from_fp(s, X30, V0), 0x1e26_0000 | 30),
        (from_fp(d, X0, V31), 0x9e66_0000 | (31 << 5)),
        (from_fp(d, X30, V0), 0x9e66_0000 | 30),
        // An `f64` sets bit 22. `rm` at bit 16.
        (float(FloatOp::Mul, s, V0, V31, V0), 0x1e20_0800 | (31 << 5)),
        (
            float(FloatOp::Mul, d, V31, V0, V31),
            0x1e20_0800 | (1 << 22) | (31 << 16) | 31,
        ),
        (
            float(FloatOp::Div, s, V0, V0, V31),
            0x1e20_1800 | (31 << 16),
        ),
        (
            float(FloatOp::Div, d, V31, V31, V0),
            0x1e20_1800 | (1 << 22) | (31 << 5) | 31,
        ),
        (
            float(FloatOp::Add, s, V0, V31, V31),
            0x1e20_2800 | (31 << 16) | (31 << 5),
        ),
        (
            float(FloatOp::Add, d, V31, V0, V0),
            0x1e20_2800 | (1 << 22) | 31,
        ),
        (float(FloatOp::Sub, s, V31, V0, V0), 0x1e20_3800 | 31),
        (
            float(FloatOp::Sub, d, V0, V31, V31),
            0x1e20_3800 | (1 << 22) | (31 << 16) | (31 << 5),
        ),
        // `fneg`, `fsqrt`, `frintm`, `frintp` and `frintz`.
        (unary(FloatUnaryOp::Neg, s, V0, V31), 0x1e21_43e0),
        (unary(FloatUnaryOp::Neg, d, V31, V0), 0x1e61_401f),
        (unary(FloatUnaryOp::Sqrt, s, V0, V31), 0x1e21_c3e0),
        (unary(FloatUnaryOp::Sqrt, d, V31, V0), 0x1e61_c01f),
        (unary(FloatUnaryOp::Floor, d, V0, V31), 0x1e65_43e0),
        (unary(FloatUnaryOp::Ceil, d, V0, V31), 0x1e64_c3e0),
        (unary(FloatUnaryOp::Trunc, s, V31, V0), 0x1e25_c01f),
        (
            Inst::Fmadd {
                size: s,
                rd: V0,
                rn: V31,
                rm: V1,
                ra: V0,
            },
            0x1f01_03e0,
        ),
        (
            Inst::Fmadd {
                size: d,
                rd: V31,
                rn: V0,
                rm: V31,
                ra: V1,
            },
            0x1f5f_041f,
        ),
        (Inst::Cnt { rd: V0, rn: V31 }, 0x0e20_5be0),
        (Inst::Addv { rd: V31, rn: V0 }, 0x0e31_b81f),
        (
            Inst::Clz {
                rd: Reg::X0,
                rn: Reg::LR,
            },
            0xdac0_13c0,
        ),
        (
            Inst::Clz {
                rd: Reg::LR,
                rn: Reg::X0,
            },
            0xdac0_101e,
        ),
        (
            Inst::Rbit {
                rd: Reg::X0,
                rn: Reg::LR,
            },
            0xdac0_03c0,
        ),
        (
            Inst::Fcmp {
                size: s,
                rn: V0,
                rm: V31,
            },
            0x1e20_2000 | (31 << 16),
        ),
        (
            Inst::Fcmp {
                size: d,
                rn: V31,
                rm: V0,
            },
            0x1e20_2000 | (1 << 22) | (31 << 5),
        ),
    ]);
}

#[test]
fn a_number_converts_between_an_integer_and_a_float_and_between_floats() {
    let to_float = |extension, size, rd, rn| Inst::IntToFloat {
        extension,
        size,
        rd,
        rn,
    };
    let to_int = |extension, size, rd, rn| Inst::FloatToInt {
        extension,
        size,
        rd,
        rn,
    };
    let fcvt = |to, rd, rn| Inst::Fcvt { to, rd, rn };
    let (s, d) = (FloatSize::S, FloatSize::D);
    let (sign, zero) = (Extension::Sign, Extension::Zero);
    // The words of LLVM's assembler, `llvm-mc -triple=aarch64 -show-encoding`.
    assert_words(&[
        (to_float(sign, d, V0, X0), 0x9e62_0000),
        (to_float(sign, s, V0, X0), 0x9e22_0000),
        (to_float(zero, d, V0, X0), 0x9e63_0000),
        (to_float(zero, s, V0, X0), 0x9e23_0000),
        (to_float(sign, d, V31, X30), 0x9e62_03df),
        (to_int(sign, d, X0, V0), 0x9e78_0000),
        (to_int(sign, s, X0, V0), 0x9e38_0000),
        (to_int(zero, d, X0, V0), 0x9e79_0000),
        (to_int(zero, s, X0, V0), 0x9e39_0000),
        (to_int(sign, d, X30, V31), 0x9e78_03fe),
        (fcvt(d, V0, V0), 0x1e22_c000),
        (fcvt(s, V0, V0), 0x1e62_4000),
        (fcvt(s, V31, FpReg::v(30)), 0x1e62_43df),
    ]);
}

#[test]
fn a_word_changes_at_once() {
    let ldar = |rt, base| Inst::Ldar { rt, base };
    let stlr = |rt, base| Inst::Stlr { rt, base };
    let ldaxr = |rt, base| Inst::Ldaxr { rt, base };
    let stlxr = |status, rt, base| Inst::Stlxr { status, rt, base };
    // The words of GNU's assembler.
    assert_words(&[
        (ldar(X0, X0), 0xc8df_fc00),
        (ldar(Reg::X9, Reg::X16), 0xc8df_fe09),
        (ldar(X30, SP), 0xc8df_fffe),
        (stlr(X0, X0), 0xc89f_fc00),
        (stlr(Reg::X9, Reg::X16), 0xc89f_fe09),
        (stlr(ZR, SP), 0xc89f_ffff),
        (ldaxr(X0, X0), 0xc85f_fc00),
        (ldaxr(Reg::X11, Reg::X16), 0xc85f_fe0b),
        (ldaxr(X30, SP), 0xc85f_fffe),
        (stlxr(X0, Reg::X1, Reg::X2), 0xc800_fc41),
        (stlxr(Reg::X14, Reg::X10, Reg::X16), 0xc80e_fe0a),
        (stlxr(X30, ZR, SP), 0xc81e_ffff),
    ]);
}

#[test]
#[should_panic(expected = "this place takes no stack pointer")]
fn the_stack_pointer_is_no_operand_of_a_register_form() {
    let _ = Inst::mov(X0, SP).encode();
}

#[test]
#[should_panic(expected = "this place takes no zero register")]
fn the_zero_register_is_no_base_of_a_load() {
    let _ = Inst::Load {
        kind: LoadKind::X,
        rt: X0,
        base: ZR,
        offset: 0,
    }
    .encode();
}
