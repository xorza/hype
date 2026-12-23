//! The bytes are those `llvm-mc` gives for the text beside each. Of the two forms `mov` has
//! between two registers, that of a load is the one it does not give, and reads back as.

use alloc::string::String;
use core::fmt::Write as _;

use super::*;
use crate::extension::Extension::{Sign, Zero};

const RAX: Reg = Reg::RAX;
const RCX: Reg = Reg::RCX;
const RBX: Reg = Reg::RBX;
const RSP: Reg = Reg::RSP;
const RBP: Reg = Reg::RBP;
const RSI: Reg = Reg::RSI;
const RDI: Reg = Reg::RDI;
const R8: Reg = Reg::R8;
const R9: Reg = Reg::R9;
const R12: Reg = Reg::R12;
const R13: Reg = Reg::R13;
const R14: Reg = Reg::R14;
const R15: Reg = Reg::R15;
const XMM0: FpReg = FpReg::XMM0;
const XMM1: FpReg = FpReg::XMM1;
const XMM15: FpReg = FpReg::xmm(15);

fn assert_bytes(cases: &[(Inst, &str, &[u8])]) {
    let mut wrong = String::new();
    for (inst, text, bytes) in cases {
        let encoding = inst.encode();
        if encoding.as_slice() != *bytes {
            writeln!(
                wrong,
                "{text}: {:02x?}, not {bytes:02x?}",
                encoding.as_slice()
            )
            .unwrap();
        }
    }
    assert!(wrong.is_empty(), "{wrong}");
}

const fn mov_imm(rd: Reg, imm: u64) -> Inst {
    Inst::MovImm { rd, imm }
}

const fn load(width: Width, extension: Extension, rd: Reg, base: Reg, offset: i32) -> Inst {
    let from = Operand::Mem(Address { base, offset });
    Inst::Load {
        width,
        extension,
        rd,
        from,
    }
}

const fn extend(width: Width, extension: Extension, rd: Reg, rn: Reg) -> Inst {
    let from = Operand::Reg(rn);
    Inst::Load {
        width,
        extension,
        rd,
        from,
    }
}

const fn store(width: Width, rn: Reg, base: Reg, offset: i32) -> Inst {
    let to = Address { base, offset };
    Inst::Store { width, rn, to }
}

const fn binary(op: BinaryOp, rd: Reg, rn: Reg) -> Inst {
    Inst::Binary { op, rd, rn }
}

const fn imm(op: BinaryOp, rd: Reg, imm: i32) -> Inst {
    Inst::Imm { op, rd, imm }
}

#[rustfmt::skip]
#[test]
fn a_number_is_moved_in_the_shortest_form() {
    assert_bytes(&[
        (mov_imm(RAX, 0), "mov eax, 0", &[0xb8, 0x00, 0x00, 0x00, 0x00]),
        (mov_imm(R15, 0xffff_ffff), "mov r15d, 0xffffffff", &[0x41, 0xbf, 0xff, 0xff, 0xff, 0xff]),
        (mov_imm(RDI, 0x8000_0000), "mov edi, 0x80000000", &[0xbf, 0x00, 0x00, 0x00, 0x80]),
        (mov_imm(RAX, u64::MAX), "mov rax, -1", &[0x48, 0xc7, 0xc0, 0xff, 0xff, 0xff, 0xff]),
        (mov_imm(R15, 0xffff_ffff_8000_0000), "mov r15, -0x80000000", &[0x49, 0xc7, 0xc7, 0x00, 0x00, 0x00, 0x80]),
        (mov_imm(RCX, 0x1_0000_0000), "movabs rcx, 0x100000000", &[0x48, 0xb9, 0x00, 0x00, 0x00, 0x00, 0x01, 0x00, 0x00, 0x00]),
        (mov_imm(R8, 0xffff_ffff_7fff_ffff), "movabs r8, 0xffffffff7fffffff", &[0x49, 0xb8, 0xff, 0xff, 0xff, 0x7f, 0xff, 0xff, 0xff, 0xff]),
    ]);
}

#[rustfmt::skip]
#[test]
fn a_register_is_copied() {
    assert_bytes(&[
        (Inst::Mov { rd: RAX, rn: R15 }, "mov rax, r15", &[0x4c, 0x89, 0xf8]),
        (Inst::Mov { rd: R15, rn: RAX }, "mov r15, rax", &[0x49, 0x89, 0xc7]),
        (Inst::Mov { rd: RBP, rn: RSP }, "mov rbp, rsp", &[0x48, 0x89, 0xe5]),
    ]);
}

/// `rsp` and `r12` take a byte more, and `rbp` and `r13` an offset of zero.
#[rustfmt::skip]
#[test]
fn an_address_is_a_base_and_an_offset_in_as_few_bytes_as_hold_it() {
    assert_bytes(&[
        (load(Width::X, Zero, RAX, RAX, 0), "mov rax, qword ptr [rax]", &[0x48, 0x8b, 0x00]),
        (load(Width::X, Zero, RAX, RSP, 0), "mov rax, qword ptr [rsp]", &[0x48, 0x8b, 0x04, 0x24]),
        (load(Width::X, Zero, RAX, RBP, 0), "mov rax, qword ptr [rbp]", &[0x48, 0x8b, 0x45, 0x00]),
        (load(Width::X, Zero, RAX, R12, 0), "mov rax, qword ptr [r12]", &[0x49, 0x8b, 0x04, 0x24]),
        (load(Width::X, Zero, RAX, R13, 0), "mov rax, qword ptr [r13]", &[0x49, 0x8b, 0x45, 0x00]),
        (load(Width::X, Zero, RAX, RSP, 127), "mov rax, qword ptr [rsp + 0x7f]", &[0x48, 0x8b, 0x44, 0x24, 0x7f]),
        (load(Width::X, Zero, RAX, RBP, -128), "mov rax, qword ptr [rbp - 0x80]", &[0x48, 0x8b, 0x45, 0x80]),
        (load(Width::X, Zero, RAX, R12, 128), "mov rax, qword ptr [r12 + 0x80]", &[0x49, 0x8b, 0x84, 0x24, 0x80, 0x00, 0x00, 0x00]),
        (load(Width::X, Zero, RAX, R13, -129), "mov rax, qword ptr [r13 - 0x81]", &[0x49, 0x8b, 0x85, 0x7f, 0xff, 0xff, 0xff]),
        (load(Width::X, Zero, RAX, R8, 2147483647), "mov rax, qword ptr [r8 + 0x7fffffff]", &[0x49, 0x8b, 0x80, 0xff, 0xff, 0xff, 0x7f]),
        (store(Width::X, R9, RAX, 0), "mov qword ptr [rax], r9", &[0x4c, 0x89, 0x08]),
        (store(Width::X, R9, RSP, 0), "mov qword ptr [rsp], r9", &[0x4c, 0x89, 0x0c, 0x24]),
        (store(Width::X, R9, RBP, 0), "mov qword ptr [rbp], r9", &[0x4c, 0x89, 0x4d, 0x00]),
        (store(Width::X, R9, R12, 0), "mov qword ptr [r12], r9", &[0x4d, 0x89, 0x0c, 0x24]),
        (store(Width::X, R9, R13, 0), "mov qword ptr [r13], r9", &[0x4d, 0x89, 0x4d, 0x00]),
        (store(Width::X, R9, R12, 128), "mov qword ptr [r12 + 0x80], r9", &[0x4d, 0x89, 0x8c, 0x24, 0x80, 0x00, 0x00, 0x00]),
        (Inst::Lea { rd: RSP, of: Address { base: RBP, offset: 0 } }, "lea rsp, [rbp + 0]", &[0x48, 0x8d, 0x65, 0x00]),
        (Inst::Lea { rd: R15, of: Address { base: RSP, offset: 128 } }, "lea r15, [rsp + 128]", &[0x4c, 0x8d, 0xbc, 0x24, 0x80, 0x00, 0x00, 0x00]),
        (Inst::LeaRip { rd: RAX }, "lea rax, [rip + 0]", &[0x48, 0x8d, 0x05, 0x00, 0x00, 0x00, 0x00]),
        (Inst::LeaRip { rd: R15 }, "lea r15, [rip + 0]", &[0x4c, 0x8d, 0x3d, 0x00, 0x00, 0x00, 0x00]),
    ]);
}

/// The low bytes of `rsi` and `rdi` are named with a prefix.
#[rustfmt::skip]
#[test]
fn a_narrow_value_is_loaded_extended_and_stored_alone() {
    assert_bytes(&[
        (load(Width::B, Zero, RAX, RCX, 0), "movzx eax, byte ptr [rcx]", &[0x0f, 0xb6, 0x01]),
        (load(Width::B, Zero, R15, R14, 0), "movzx r15d, byte ptr [r14]", &[0x45, 0x0f, 0xb6, 0x3e]),
        (load(Width::B, Zero, RSI, R12, 0), "movzx esi, byte ptr [r12]", &[0x41, 0x0f, 0xb6, 0x34, 0x24]),
        (extend(Width::B, Zero, RAX, RCX), "movzx eax, cl", &[0x0f, 0xb6, 0xc1]),
        (extend(Width::B, Zero, R15, RAX), "movzx r15d, al", &[0x44, 0x0f, 0xb6, 0xf8]),
        (extend(Width::B, Zero, RAX, R15), "movzx eax, r15b", &[0x41, 0x0f, 0xb6, 0xc7]),
        (extend(Width::B, Zero, RAX, RSI), "movzx eax, sil", &[0x40, 0x0f, 0xb6, 0xc6]),
        (load(Width::B, Sign, RAX, RCX, 0), "movsx rax, byte ptr [rcx]", &[0x48, 0x0f, 0xbe, 0x01]),
        (load(Width::B, Sign, R15, R14, 0), "movsx r15, byte ptr [r14]", &[0x4d, 0x0f, 0xbe, 0x3e]),
        (load(Width::B, Sign, RSI, R12, 0), "movsx rsi, byte ptr [r12]", &[0x49, 0x0f, 0xbe, 0x34, 0x24]),
        (extend(Width::B, Sign, RAX, RCX), "movsx rax, cl", &[0x48, 0x0f, 0xbe, 0xc1]),
        (extend(Width::B, Sign, R15, RAX), "movsx r15, al", &[0x4c, 0x0f, 0xbe, 0xf8]),
        (extend(Width::B, Sign, RAX, R15), "movsx rax, r15b", &[0x49, 0x0f, 0xbe, 0xc7]),
        (extend(Width::B, Sign, RAX, RSI), "movsx rax, sil", &[0x48, 0x0f, 0xbe, 0xc6]),
        (store(Width::B, RAX, RCX, 0), "mov byte ptr [rcx], al", &[0x88, 0x01]),
        (store(Width::B, R15, RAX, 0), "mov byte ptr [rax], r15b", &[0x44, 0x88, 0x38]),
        (store(Width::B, RAX, R15, 0), "mov byte ptr [r15], al", &[0x41, 0x88, 0x07]),
        (store(Width::B, RSI, RAX, 0), "mov byte ptr [rax], sil", &[0x40, 0x88, 0x30]),
        (store(Width::B, RDI, RSP, 0), "mov byte ptr [rsp], dil", &[0x40, 0x88, 0x3c, 0x24]),
        (load(Width::H, Zero, RAX, RCX, 0), "movzx eax, word ptr [rcx]", &[0x0f, 0xb7, 0x01]),
        (load(Width::H, Zero, R15, R14, 0), "movzx r15d, word ptr [r14]", &[0x45, 0x0f, 0xb7, 0x3e]),
        (load(Width::H, Zero, RSI, R12, 0), "movzx esi, word ptr [r12]", &[0x41, 0x0f, 0xb7, 0x34, 0x24]),
        (extend(Width::H, Zero, RAX, RCX), "movzx eax, cx", &[0x0f, 0xb7, 0xc1]),
        (extend(Width::H, Zero, R15, RAX), "movzx r15d, ax", &[0x44, 0x0f, 0xb7, 0xf8]),
        (extend(Width::H, Zero, RAX, R15), "movzx eax, r15w", &[0x41, 0x0f, 0xb7, 0xc7]),
        (extend(Width::H, Zero, RAX, RSI), "movzx eax, si", &[0x0f, 0xb7, 0xc6]),
        (load(Width::H, Sign, RAX, RCX, 0), "movsx rax, word ptr [rcx]", &[0x48, 0x0f, 0xbf, 0x01]),
        (load(Width::H, Sign, R15, R14, 0), "movsx r15, word ptr [r14]", &[0x4d, 0x0f, 0xbf, 0x3e]),
        (load(Width::H, Sign, RSI, R12, 0), "movsx rsi, word ptr [r12]", &[0x49, 0x0f, 0xbf, 0x34, 0x24]),
        (extend(Width::H, Sign, RAX, RCX), "movsx rax, cx", &[0x48, 0x0f, 0xbf, 0xc1]),
        (extend(Width::H, Sign, R15, RAX), "movsx r15, ax", &[0x4c, 0x0f, 0xbf, 0xf8]),
        (extend(Width::H, Sign, RAX, R15), "movsx rax, r15w", &[0x49, 0x0f, 0xbf, 0xc7]),
        (extend(Width::H, Sign, RAX, RSI), "movsx rax, si", &[0x48, 0x0f, 0xbf, 0xc6]),
        (store(Width::H, RAX, RCX, 0), "mov word ptr [rcx], ax", &[0x66, 0x89, 0x01]),
        (store(Width::H, R15, RAX, 0), "mov word ptr [rax], r15w", &[0x66, 0x44, 0x89, 0x38]),
        (store(Width::H, RAX, R15, 0), "mov word ptr [r15], ax", &[0x66, 0x41, 0x89, 0x07]),
        (store(Width::H, RSI, RAX, 0), "mov word ptr [rax], si", &[0x66, 0x89, 0x30]),
        (store(Width::H, RDI, RSP, 0), "mov word ptr [rsp], di", &[0x66, 0x89, 0x3c, 0x24]),
        (load(Width::W, Zero, RAX, RCX, 0), "mov eax, dword ptr [rcx]", &[0x8b, 0x01]),
        (load(Width::W, Zero, R15, R14, 0), "mov r15d, dword ptr [r14]", &[0x45, 0x8b, 0x3e]),
        (load(Width::W, Zero, RSI, R12, 0), "mov esi, dword ptr [r12]", &[0x41, 0x8b, 0x34, 0x24]),
        (extend(Width::W, Zero, RAX, RCX), "mov eax, ecx", &[0x8b, 0xc1]),
        (extend(Width::W, Zero, R15, RAX), "mov r15d, eax", &[0x44, 0x8b, 0xf8]),
        (extend(Width::W, Zero, RAX, R15), "mov eax, r15d", &[0x41, 0x8b, 0xc7]),
        (extend(Width::W, Zero, RAX, RSI), "mov eax, esi", &[0x8b, 0xc6]),
        (load(Width::W, Sign, RAX, RCX, 0), "movsxd rax, dword ptr [rcx]", &[0x48, 0x63, 0x01]),
        (load(Width::W, Sign, R15, R14, 0), "movsxd r15, dword ptr [r14]", &[0x4d, 0x63, 0x3e]),
        (load(Width::W, Sign, RSI, R12, 0), "movsxd rsi, dword ptr [r12]", &[0x49, 0x63, 0x34, 0x24]),
        (extend(Width::W, Sign, RAX, RCX), "movsxd rax, ecx", &[0x48, 0x63, 0xc1]),
        (extend(Width::W, Sign, R15, RAX), "movsxd r15, eax", &[0x4c, 0x63, 0xf8]),
        (extend(Width::W, Sign, RAX, R15), "movsxd rax, r15d", &[0x49, 0x63, 0xc7]),
        (extend(Width::W, Sign, RAX, RSI), "movsxd rax, esi", &[0x48, 0x63, 0xc6]),
        (store(Width::W, RAX, RCX, 0), "mov dword ptr [rcx], eax", &[0x89, 0x01]),
        (store(Width::W, R15, RAX, 0), "mov dword ptr [rax], r15d", &[0x44, 0x89, 0x38]),
        (store(Width::W, RAX, R15, 0), "mov dword ptr [r15], eax", &[0x41, 0x89, 0x07]),
        (store(Width::W, RSI, RAX, 0), "mov dword ptr [rax], esi", &[0x89, 0x30]),
        (store(Width::W, RDI, RSP, 0), "mov dword ptr [rsp], edi", &[0x89, 0x3c, 0x24]),
        (load(Width::X, Zero, RAX, RCX, 0), "mov rax, qword ptr [rcx]", &[0x48, 0x8b, 0x01]),
        (load(Width::X, Zero, R15, R14, 0), "mov r15, qword ptr [r14]", &[0x4d, 0x8b, 0x3e]),
        (load(Width::X, Zero, RSI, R12, 0), "mov rsi, qword ptr [r12]", &[0x49, 0x8b, 0x34, 0x24]),
        (store(Width::X, RAX, RCX, 0), "mov qword ptr [rcx], rax", &[0x48, 0x89, 0x01]),
        (store(Width::X, R15, RAX, 0), "mov qword ptr [rax], r15", &[0x4c, 0x89, 0x38]),
        (store(Width::X, RAX, R15, 0), "mov qword ptr [r15], rax", &[0x49, 0x89, 0x07]),
        (store(Width::X, RSI, RAX, 0), "mov qword ptr [rax], rsi", &[0x48, 0x89, 0x30]),
        (store(Width::X, RDI, RSP, 0), "mov qword ptr [rsp], rdi", &[0x48, 0x89, 0x3c, 0x24]),
    ]);
}

#[rustfmt::skip]
#[test]
fn an_operation_is_of_64_bits() {
    assert_bytes(&[
        (binary(BinaryOp::Add, RAX, R15), "add rax, r15", &[0x4c, 0x01, 0xf8]),
        (binary(BinaryOp::Add, R15, RAX), "add r15, rax", &[0x49, 0x01, 0xc7]),
        (imm(BinaryOp::Add, RCX, 127), "add rcx, 127", &[0x48, 0x83, 0xc1, 0x7f]),
        (imm(BinaryOp::Add, R15, -128), "add r15, -128", &[0x49, 0x83, 0xc7, 0x80]),
        (imm(BinaryOp::Add, RCX, 128), "add rcx, 128", &[0x48, 0x81, 0xc1, 0x80, 0x00, 0x00, 0x00]),
        (imm(BinaryOp::Add, R15, i32::MIN), "add r15, -2147483648", &[0x49, 0x81, 0xc7, 0x00, 0x00, 0x00, 0x80]),
        (binary(BinaryOp::Or, RAX, R15), "or rax, r15", &[0x4c, 0x09, 0xf8]),
        (binary(BinaryOp::Or, R15, RAX), "or r15, rax", &[0x49, 0x09, 0xc7]),
        (imm(BinaryOp::Or, RCX, 127), "or rcx, 127", &[0x48, 0x83, 0xc9, 0x7f]),
        (imm(BinaryOp::Or, R15, -128), "or r15, -128", &[0x49, 0x83, 0xcf, 0x80]),
        (imm(BinaryOp::Or, RCX, 128), "or rcx, 128", &[0x48, 0x81, 0xc9, 0x80, 0x00, 0x00, 0x00]),
        (imm(BinaryOp::Or, R15, i32::MIN), "or r15, -2147483648", &[0x49, 0x81, 0xcf, 0x00, 0x00, 0x00, 0x80]),
        (binary(BinaryOp::And, RAX, R15), "and rax, r15", &[0x4c, 0x21, 0xf8]),
        (binary(BinaryOp::And, R15, RAX), "and r15, rax", &[0x49, 0x21, 0xc7]),
        (imm(BinaryOp::And, RCX, 127), "and rcx, 127", &[0x48, 0x83, 0xe1, 0x7f]),
        (imm(BinaryOp::And, R15, -128), "and r15, -128", &[0x49, 0x83, 0xe7, 0x80]),
        (imm(BinaryOp::And, RCX, 128), "and rcx, 128", &[0x48, 0x81, 0xe1, 0x80, 0x00, 0x00, 0x00]),
        (imm(BinaryOp::And, R15, i32::MIN), "and r15, -2147483648", &[0x49, 0x81, 0xe7, 0x00, 0x00, 0x00, 0x80]),
        (binary(BinaryOp::Sub, RAX, R15), "sub rax, r15", &[0x4c, 0x29, 0xf8]),
        (binary(BinaryOp::Sub, R15, RAX), "sub r15, rax", &[0x49, 0x29, 0xc7]),
        (imm(BinaryOp::Sub, RCX, 127), "sub rcx, 127", &[0x48, 0x83, 0xe9, 0x7f]),
        (imm(BinaryOp::Sub, R15, -128), "sub r15, -128", &[0x49, 0x83, 0xef, 0x80]),
        (imm(BinaryOp::Sub, RCX, 128), "sub rcx, 128", &[0x48, 0x81, 0xe9, 0x80, 0x00, 0x00, 0x00]),
        (imm(BinaryOp::Sub, R15, i32::MIN), "sub r15, -2147483648", &[0x49, 0x81, 0xef, 0x00, 0x00, 0x00, 0x80]),
        (binary(BinaryOp::Xor, RAX, R15), "xor rax, r15", &[0x4c, 0x31, 0xf8]),
        (binary(BinaryOp::Xor, R15, RAX), "xor r15, rax", &[0x49, 0x31, 0xc7]),
        (imm(BinaryOp::Xor, RCX, 127), "xor rcx, 127", &[0x48, 0x83, 0xf1, 0x7f]),
        (imm(BinaryOp::Xor, R15, -128), "xor r15, -128", &[0x49, 0x83, 0xf7, 0x80]),
        (imm(BinaryOp::Xor, RCX, 128), "xor rcx, 128", &[0x48, 0x81, 0xf1, 0x80, 0x00, 0x00, 0x00]),
        (imm(BinaryOp::Xor, R15, i32::MIN), "xor r15, -2147483648", &[0x49, 0x81, 0xf7, 0x00, 0x00, 0x00, 0x80]),
        (binary(BinaryOp::Cmp, RAX, R15), "cmp rax, r15", &[0x4c, 0x39, 0xf8]),
        (binary(BinaryOp::Cmp, R15, RAX), "cmp r15, rax", &[0x49, 0x39, 0xc7]),
        (imm(BinaryOp::Cmp, RCX, 127), "cmp rcx, 127", &[0x48, 0x83, 0xf9, 0x7f]),
        (imm(BinaryOp::Cmp, R15, -128), "cmp r15, -128", &[0x49, 0x83, 0xff, 0x80]),
        (imm(BinaryOp::Cmp, RCX, 128), "cmp rcx, 128", &[0x48, 0x81, 0xf9, 0x80, 0x00, 0x00, 0x00]),
        (imm(BinaryOp::Cmp, R15, i32::MIN), "cmp r15, -2147483648", &[0x49, 0x81, 0xff, 0x00, 0x00, 0x00, 0x80]),
        (Inst::Imul { rd: RAX, rn: R15 }, "imul rax, r15", &[0x49, 0x0f, 0xaf, 0xc7]),
        (Inst::Imul { rd: R15, rn: RAX }, "imul r15, rax", &[0x4c, 0x0f, 0xaf, 0xf8]),
        (Inst::Count { op: CountOp::Ones, rd: RAX, rn: RAX }, "popcnt rax, rax", &[0xf3, 0x48, 0x0f, 0xb8, 0xc0]),
        (Inst::Count { op: CountOp::Ones, rd: R15, rn: R8 }, "popcnt r15, r8", &[0xf3, 0x4d, 0x0f, 0xb8, 0xf8]),
        (Inst::Count { op: CountOp::LeadingZeros, rd: RAX, rn: R15 }, "lzcnt rax, r15", &[0xf3, 0x49, 0x0f, 0xbd, 0xc7]),
        (Inst::Count { op: CountOp::TrailingZeros, rd: R15, rn: RAX }, "tzcnt r15, rax", &[0xf3, 0x4c, 0x0f, 0xbc, 0xf8]),
        (Inst::Unary { op: UnaryOp::Not, rd: RAX }, "not rax", &[0x48, 0xf7, 0xd0]),
        (Inst::Unary { op: UnaryOp::Not, rd: R15 }, "not r15", &[0x49, 0xf7, 0xd7]),
        (Inst::Unary { op: UnaryOp::Neg, rd: RAX }, "neg rax", &[0x48, 0xf7, 0xd8]),
        (Inst::Unary { op: UnaryOp::Neg, rd: R15 }, "neg r15", &[0x49, 0xf7, 0xdf]),
        (Inst::Unary { op: UnaryOp::Mul, rd: RAX }, "mul rax", &[0x48, 0xf7, 0xe0]),
        (Inst::Unary { op: UnaryOp::Mul, rd: R15 }, "mul r15", &[0x49, 0xf7, 0xe7]),
        (Inst::Unary { op: UnaryOp::Div, rd: RAX }, "div rax", &[0x48, 0xf7, 0xf0]),
        (Inst::Unary { op: UnaryOp::Div, rd: R15 }, "div r15", &[0x49, 0xf7, 0xf7]),
        (Inst::Unary { op: UnaryOp::Idiv, rd: RAX }, "idiv rax", &[0x48, 0xf7, 0xf8]),
        (Inst::Unary { op: UnaryOp::Idiv, rd: R15 }, "idiv r15", &[0x49, 0xf7, 0xff]),
        (Inst::Cqo, "cqo", &[0x48, 0x99]),
        (Inst::Shift { op: ShiftOp::Shl, rd: RAX }, "shl rax, cl", &[0x48, 0xd3, 0xe0]),
        (Inst::Shift { op: ShiftOp::Shl, rd: R15 }, "shl r15, cl", &[0x49, 0xd3, 0xe7]),
        (Inst::ShiftImm { op: ShiftOp::Shl, rd: RAX, by: 2 }, "shl rax, 2", &[0x48, 0xc1, 0xe0, 0x02]),
        (Inst::ShiftImm { op: ShiftOp::Shl, rd: R15, by: 63 }, "shl r15, 63", &[0x49, 0xc1, 0xe7, 0x3f]),
        (Inst::Shift { op: ShiftOp::Shr, rd: RAX }, "shr rax, cl", &[0x48, 0xd3, 0xe8]),
        (Inst::Shift { op: ShiftOp::Shr, rd: R15 }, "shr r15, cl", &[0x49, 0xd3, 0xef]),
        (Inst::ShiftImm { op: ShiftOp::Shr, rd: RAX, by: 2 }, "shr rax, 2", &[0x48, 0xc1, 0xe8, 0x02]),
        (Inst::ShiftImm { op: ShiftOp::Shr, rd: R15, by: 63 }, "shr r15, 63", &[0x49, 0xc1, 0xef, 0x3f]),
        (Inst::Shift { op: ShiftOp::Sar, rd: RAX }, "sar rax, cl", &[0x48, 0xd3, 0xf8]),
        (Inst::Shift { op: ShiftOp::Sar, rd: R15 }, "sar r15, cl", &[0x49, 0xd3, 0xff]),
        (Inst::ShiftImm { op: ShiftOp::Sar, rd: RAX, by: 2 }, "sar rax, 2", &[0x48, 0xc1, 0xf8, 0x02]),
        (Inst::ShiftImm { op: ShiftOp::Sar, rd: R15, by: 63 }, "sar r15, 63", &[0x49, 0xc1, 0xff, 0x3f]),
    ]);
}

#[rustfmt::skip]
#[test]
fn a_condition_is_a_byte() {
    assert_bytes(&[
        (Inst::Set { cond: Cond::O, rd: RAX }, "seto al", &[0x0f, 0x90, 0xc0]),
        (Inst::Set { cond: Cond::B, rd: RAX }, "setb al", &[0x0f, 0x92, 0xc0]),
        (Inst::Set { cond: Cond::Ae, rd: RAX }, "setae al", &[0x0f, 0x93, 0xc0]),
        (Inst::Set { cond: Cond::E, rd: RAX }, "sete al", &[0x0f, 0x94, 0xc0]),
        (Inst::Set { cond: Cond::Ne, rd: RAX }, "setne al", &[0x0f, 0x95, 0xc0]),
        (Inst::Set { cond: Cond::Be, rd: RAX }, "setbe al", &[0x0f, 0x96, 0xc0]),
        (Inst::Set { cond: Cond::A, rd: RAX }, "seta al", &[0x0f, 0x97, 0xc0]),
        (Inst::Set { cond: Cond::P, rd: RAX }, "setp al", &[0x0f, 0x9a, 0xc0]),
        (Inst::Set { cond: Cond::Np, rd: RAX }, "setnp al", &[0x0f, 0x9b, 0xc0]),
        (Inst::Set { cond: Cond::L, rd: RAX }, "setl al", &[0x0f, 0x9c, 0xc0]),
        (Inst::Set { cond: Cond::Ge, rd: RAX }, "setge al", &[0x0f, 0x9d, 0xc0]),
        (Inst::Set { cond: Cond::Le, rd: RAX }, "setle al", &[0x0f, 0x9e, 0xc0]),
        (Inst::Set { cond: Cond::G, rd: RAX }, "setg al", &[0x0f, 0x9f, 0xc0]),
        (Inst::Set { cond: Cond::E, rd: RSI }, "sete sil", &[0x40, 0x0f, 0x94, 0xc6]),
        (Inst::Set { cond: Cond::E, rd: R15 }, "sete r15b", &[0x41, 0x0f, 0x94, 0xc7]),
    ]);
}

/// A distance is from the next instruction.
#[rustfmt::skip]
#[test]
fn a_function_is_called_and_left() {
    assert_bytes(&[
        (Inst::Push { rn: RBP }, "push rbp", &[0x55]),
        (Inst::Push { rn: R15 }, "push r15", &[0x41, 0x57]),
        (Inst::Pop { rd: RBP }, "pop rbp", &[0x5d]),
        (Inst::Pop { rd: R15 }, "pop r15", &[0x41, 0x5f]),
        (Inst::CallReg { rn: RBX }, "call rbx", &[0xff, 0xd3]),
        (Inst::CallReg { rn: R15 }, "call r15", &[0x41, 0xff, 0xd7]),
        (Inst::CallRip, "call qword ptr [rip + 0]", &[0xff, 0x15, 0x00, 0x00, 0x00, 0x00]),
        (Inst::Ret, "ret", &[0xc3]),
        (Inst::Int3, "int3", &[0xcc]),
        (Inst::Syscall, "syscall", &[0x0f, 0x05]),
        (Inst::Jmp { offset: -2 }, "jmp -2", &[0xe9, 0xfe, 0xff, 0xff, 0xff]),
        (Inst::Call { offset: 0x0102_0304 }, "call 0x1020304", &[0xe8, 0x04, 0x03, 0x02, 0x01]),
        (Inst::Jcc { cond: Cond::O, offset: 1 }, "jo 1", &[0x0f, 0x80, 0x01, 0x00, 0x00, 0x00]),
        (Inst::Jcc { cond: Cond::G, offset: 1 }, "jg 1", &[0x0f, 0x8f, 0x01, 0x00, 0x00, 0x00]),
    ]);
}

#[rustfmt::skip]
#[test]
fn a_float_is_computed_with_in_its_own_registers() {
    assert_bytes(&[
        (Inst::Float { op: FloatOp::Add, size: FloatSize::S, rd: XMM0, rn: XMM1 }, "addss xmm0, xmm1", &[0xf3, 0x0f, 0x58, 0xc1]),
        (Inst::Float { op: FloatOp::Add, size: FloatSize::S, rd: XMM1, rn: XMM15 }, "addss xmm1, xmm15", &[0xf3, 0x41, 0x0f, 0x58, 0xcf]),
        (Inst::Float { op: FloatOp::Add, size: FloatSize::S, rd: XMM15, rn: XMM0 }, "addss xmm15, xmm0", &[0xf3, 0x44, 0x0f, 0x58, 0xf8]),
        (Inst::Float { op: FloatOp::Mul, size: FloatSize::S, rd: XMM0, rn: XMM1 }, "mulss xmm0, xmm1", &[0xf3, 0x0f, 0x59, 0xc1]),
        (Inst::Float { op: FloatOp::Sub, size: FloatSize::S, rd: XMM0, rn: XMM1 }, "subss xmm0, xmm1", &[0xf3, 0x0f, 0x5c, 0xc1]),
        (Inst::Float { op: FloatOp::Div, size: FloatSize::S, rd: XMM0, rn: XMM1 }, "divss xmm0, xmm1", &[0xf3, 0x0f, 0x5e, 0xc1]),
        (Inst::Sqrt { size: FloatSize::S, rd: XMM0, rn: XMM1 }, "sqrtss xmm0, xmm1", &[0xf3, 0x0f, 0x51, 0xc1]),
        (Inst::Sqrt { size: FloatSize::D, rd: XMM15, rn: XMM0 }, "sqrtsd xmm15, xmm0", &[0xf2, 0x44, 0x0f, 0x51, 0xf8]),
        (Inst::Round { mode: RoundMode::Down, size: FloatSize::S, rd: XMM0, rn: XMM1 }, "roundss xmm0, xmm1, 9", &[0x66, 0x0f, 0x3a, 0x0a, 0xc1, 0x09]),
        (Inst::Round { mode: RoundMode::Up, size: FloatSize::D, rd: XMM15, rn: XMM0 }, "roundsd xmm15, xmm0, 10", &[0x66, 0x44, 0x0f, 0x3a, 0x0b, 0xf8, 0x0a]),
        (Inst::Round { mode: RoundMode::TowardZero, size: FloatSize::D, rd: XMM0, rn: XMM15 }, "roundsd xmm0, xmm15, 11", &[0x66, 0x41, 0x0f, 0x3a, 0x0b, 0xc7, 0x0b]),
        (Inst::MulAdd { size: FloatSize::S, rd: XMM0, rn: XMM1, rm: XMM0 }, "vfmadd213ss xmm0, xmm1, xmm0", &[0xc4, 0xe2, 0x71, 0xa9, 0xc0]),
        (Inst::MulAdd { size: FloatSize::D, rd: XMM15, rn: XMM0, rm: XMM1 }, "vfmadd213sd xmm15, xmm0, xmm1", &[0xc4, 0x62, 0xf9, 0xa9, 0xf9]),
        (Inst::MulAdd { size: FloatSize::D, rd: XMM0, rn: XMM15, rm: XMM1 }, "vfmadd213sd xmm0, xmm15, xmm1", &[0xc4, 0xe2, 0x81, 0xa9, 0xc1]),
        (Inst::MulAdd { size: FloatSize::D, rd: XMM0, rn: XMM1, rm: XMM15 }, "vfmadd213sd xmm0, xmm1, xmm15", &[0xc4, 0xc2, 0xf1, 0xa9, 0xc7]),
        (Inst::Ucomi { size: FloatSize::S, rn: XMM0, rm: XMM1 }, "ucomiss xmm0, xmm1", &[0x0f, 0x2e, 0xc1]),
        (Inst::Ucomi { size: FloatSize::S, rn: XMM1, rm: XMM15 }, "ucomiss xmm1, xmm15", &[0x41, 0x0f, 0x2e, 0xcf]),
        (Inst::Ucomi { size: FloatSize::S, rn: XMM15, rm: XMM0 }, "ucomiss xmm15, xmm0", &[0x44, 0x0f, 0x2e, 0xf8]),
        (Inst::MovToFp { size: FloatSize::S, rd: XMM0, rn: RAX }, "movd xmm0, eax", &[0x66, 0x0f, 0x6e, 0xc0]),
        (Inst::MovFromFp { size: FloatSize::S, rd: RAX, rn: XMM0 }, "movd eax, xmm0", &[0x66, 0x0f, 0x7e, 0xc0]),
        (Inst::IntToFloat { size: FloatSize::S, rd: XMM0, rn: RAX }, "cvtsi2ss xmm0, rax", &[0xf3, 0x48, 0x0f, 0x2a, 0xc0]),
        (Inst::FloatToInt { size: FloatSize::S, rd: RAX, rn: XMM0 }, "cvttss2si rax, xmm0", &[0xf3, 0x48, 0x0f, 0x2c, 0xc0]),
        (Inst::MovToFp { size: FloatSize::S, rd: XMM15, rn: RAX }, "movd xmm15, eax", &[0x66, 0x44, 0x0f, 0x6e, 0xf8]),
        (Inst::MovFromFp { size: FloatSize::S, rd: RAX, rn: XMM15 }, "movd eax, xmm15", &[0x66, 0x44, 0x0f, 0x7e, 0xf8]),
        (Inst::IntToFloat { size: FloatSize::S, rd: XMM15, rn: RAX }, "cvtsi2ss xmm15, rax", &[0xf3, 0x4c, 0x0f, 0x2a, 0xf8]),
        (Inst::FloatToInt { size: FloatSize::S, rd: RAX, rn: XMM15 }, "cvttss2si rax, xmm15", &[0xf3, 0x49, 0x0f, 0x2c, 0xc7]),
        (Inst::MovToFp { size: FloatSize::S, rd: XMM0, rn: R15 }, "movd xmm0, r15d", &[0x66, 0x41, 0x0f, 0x6e, 0xc7]),
        (Inst::MovFromFp { size: FloatSize::S, rd: R15, rn: XMM0 }, "movd r15d, xmm0", &[0x66, 0x41, 0x0f, 0x7e, 0xc7]),
        (Inst::IntToFloat { size: FloatSize::S, rd: XMM0, rn: R15 }, "cvtsi2ss xmm0, r15", &[0xf3, 0x49, 0x0f, 0x2a, 0xc7]),
        (Inst::FloatToInt { size: FloatSize::S, rd: R15, rn: XMM0 }, "cvttss2si r15, xmm0", &[0xf3, 0x4c, 0x0f, 0x2c, 0xf8]),
        (Inst::FloatToFloat { to: FloatSize::S, rd: XMM0, rn: XMM1 }, "cvtsd2ss xmm0, xmm1", &[0xf2, 0x0f, 0x5a, 0xc1]),
        (Inst::FloatToFloat { to: FloatSize::S, rd: XMM1, rn: XMM15 }, "cvtsd2ss xmm1, xmm15", &[0xf2, 0x41, 0x0f, 0x5a, 0xcf]),
        (Inst::FloatToFloat { to: FloatSize::S, rd: XMM15, rn: XMM0 }, "cvtsd2ss xmm15, xmm0", &[0xf2, 0x44, 0x0f, 0x5a, 0xf8]),
        (Inst::Float { op: FloatOp::Add, size: FloatSize::D, rd: XMM0, rn: XMM1 }, "addsd xmm0, xmm1", &[0xf2, 0x0f, 0x58, 0xc1]),
        (Inst::Float { op: FloatOp::Add, size: FloatSize::D, rd: XMM1, rn: XMM15 }, "addsd xmm1, xmm15", &[0xf2, 0x41, 0x0f, 0x58, 0xcf]),
        (Inst::Float { op: FloatOp::Add, size: FloatSize::D, rd: XMM15, rn: XMM0 }, "addsd xmm15, xmm0", &[0xf2, 0x44, 0x0f, 0x58, 0xf8]),
        (Inst::Float { op: FloatOp::Mul, size: FloatSize::D, rd: XMM0, rn: XMM1 }, "mulsd xmm0, xmm1", &[0xf2, 0x0f, 0x59, 0xc1]),
        (Inst::Float { op: FloatOp::Sub, size: FloatSize::D, rd: XMM0, rn: XMM1 }, "subsd xmm0, xmm1", &[0xf2, 0x0f, 0x5c, 0xc1]),
        (Inst::Float { op: FloatOp::Div, size: FloatSize::D, rd: XMM0, rn: XMM1 }, "divsd xmm0, xmm1", &[0xf2, 0x0f, 0x5e, 0xc1]),
        (Inst::Ucomi { size: FloatSize::D, rn: XMM0, rm: XMM1 }, "ucomisd xmm0, xmm1", &[0x66, 0x0f, 0x2e, 0xc1]),
        (Inst::Ucomi { size: FloatSize::D, rn: XMM1, rm: XMM15 }, "ucomisd xmm1, xmm15", &[0x66, 0x41, 0x0f, 0x2e, 0xcf]),
        (Inst::Ucomi { size: FloatSize::D, rn: XMM15, rm: XMM0 }, "ucomisd xmm15, xmm0", &[0x66, 0x44, 0x0f, 0x2e, 0xf8]),
        (Inst::MovToFp { size: FloatSize::D, rd: XMM0, rn: RAX }, "movq xmm0, rax", &[0x66, 0x48, 0x0f, 0x6e, 0xc0]),
        (Inst::MovFromFp { size: FloatSize::D, rd: RAX, rn: XMM0 }, "movq rax, xmm0", &[0x66, 0x48, 0x0f, 0x7e, 0xc0]),
        (Inst::IntToFloat { size: FloatSize::D, rd: XMM0, rn: RAX }, "cvtsi2sd xmm0, rax", &[0xf2, 0x48, 0x0f, 0x2a, 0xc0]),
        (Inst::FloatToInt { size: FloatSize::D, rd: RAX, rn: XMM0 }, "cvttsd2si rax, xmm0", &[0xf2, 0x48, 0x0f, 0x2c, 0xc0]),
        (Inst::MovToFp { size: FloatSize::D, rd: XMM15, rn: RAX }, "movq xmm15, rax", &[0x66, 0x4c, 0x0f, 0x6e, 0xf8]),
        (Inst::MovFromFp { size: FloatSize::D, rd: RAX, rn: XMM15 }, "movq rax, xmm15", &[0x66, 0x4c, 0x0f, 0x7e, 0xf8]),
        (Inst::IntToFloat { size: FloatSize::D, rd: XMM15, rn: RAX }, "cvtsi2sd xmm15, rax", &[0xf2, 0x4c, 0x0f, 0x2a, 0xf8]),
        (Inst::FloatToInt { size: FloatSize::D, rd: RAX, rn: XMM15 }, "cvttsd2si rax, xmm15", &[0xf2, 0x49, 0x0f, 0x2c, 0xc7]),
        (Inst::MovToFp { size: FloatSize::D, rd: XMM0, rn: R15 }, "movq xmm0, r15", &[0x66, 0x49, 0x0f, 0x6e, 0xc7]),
        (Inst::MovFromFp { size: FloatSize::D, rd: R15, rn: XMM0 }, "movq r15, xmm0", &[0x66, 0x49, 0x0f, 0x7e, 0xc7]),
        (Inst::IntToFloat { size: FloatSize::D, rd: XMM0, rn: R15 }, "cvtsi2sd xmm0, r15", &[0xf2, 0x49, 0x0f, 0x2a, 0xc7]),
        (Inst::FloatToInt { size: FloatSize::D, rd: R15, rn: XMM0 }, "cvttsd2si r15, xmm0", &[0xf2, 0x4c, 0x0f, 0x2c, 0xf8]),
        (Inst::FloatToFloat { to: FloatSize::D, rd: XMM0, rn: XMM1 }, "cvtss2sd xmm0, xmm1", &[0xf3, 0x0f, 0x5a, 0xc1]),
        (Inst::FloatToFloat { to: FloatSize::D, rd: XMM1, rn: XMM15 }, "cvtss2sd xmm1, xmm15", &[0xf3, 0x41, 0x0f, 0x5a, 0xcf]),
        (Inst::FloatToFloat { to: FloatSize::D, rd: XMM15, rn: XMM0 }, "cvtss2sd xmm15, xmm0", &[0xf3, 0x44, 0x0f, 0x5a, 0xf8]),
    ]);
}

#[test]
#[should_panic(expected = "a register has 64 bits")]
fn a_shift_by_every_bit_is_no_instruction() {
    let _ = Inst::ShiftImm {
        op: ShiftOp::Shl,
        rd: RAX,
        by: 64,
    }
    .encode();
}

#[rustfmt::skip]
#[test]
fn a_word_changes_at_once() {
    let xchg = |rn, base, offset| Inst::Xchg { rn, at: Address { base, offset } };
    let cmpxchg = |rn, base, offset| Inst::LockCmpxchg { rn, at: Address { base, offset } };
    assert_bytes(&[
        (xchg(RCX, RAX, 0), "xchg qword ptr [rax], rcx", &[0x48, 0x87, 0x08]),
        (xchg(RAX, RBX, 0), "xchg qword ptr [rbx], rax", &[0x48, 0x87, 0x03]),
        (xchg(R15, R12, 0), "xchg qword ptr [r12], r15", &[0x4d, 0x87, 0x3c, 0x24]),
        (xchg(RAX, R13, 0), "xchg qword ptr [r13], rax", &[0x49, 0x87, 0x45, 0x00]),
        (cmpxchg(RCX, RAX, 0), "lock cmpxchg qword ptr [rax], rcx", &[0xf0, 0x48, 0x0f, 0xb1, 0x08]),
        (cmpxchg(Reg::R10, RBX, 0), "lock cmpxchg qword ptr [rbx], r10", &[0xf0, 0x4c, 0x0f, 0xb1, 0x13]),
        (cmpxchg(R15, R12, 0), "lock cmpxchg qword ptr [r12], r15", &[0xf0, 0x4d, 0x0f, 0xb1, 0x3c, 0x24]),
        (cmpxchg(RAX, R13, 8), "lock cmpxchg qword ptr [r13 + 8], rax", &[0xf0, 0x49, 0x0f, 0xb1, 0x45, 0x08]),
    ]);
}
