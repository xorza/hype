use link::{ImportId, SymbolRef};
use sema::{BinOp, ConvertTy, PanicKind, Scalar, Step, UnOp};
use syntax::{FloatType, IntType, NumberType, Signedness};

use crate::arguments::{Convention, Registers, StackSlots};
use crate::checks::Site;
use crate::code::{Code, Label};
use crate::extension::Extension;
use crate::float_bounds::{FloatBounds, Least, PAST_F32};
use crate::frame::Frame;
use crate::macro_assembler::{MacroAssembler, Mem, Start, TooLarge};
use crate::symbols::Symbols;
use crate::system::System;
use crate::width::Width;
use crate::x86_64::assembler::Assembler;
use crate::x86_64::inst::{
    Address, BinaryOp, Cond, CountOp, FloatOp, FloatSize, Inst, Operand, RoundMode, ShiftOp,
    UnaryOp,
};
use crate::x86_64::reg::{FpReg, Reg};
use crate::x86_64::runtime::{Runtime, linux};

/// Every operation is in `rax` and `r10`, or in `xmm0` and `xmm1` for a float. `rbx` holds the
/// address written to and `r12` the address read from. A call keeps none of them: it keeps the
/// stack pointer and the frame pointer alone, so a function saves no other.
impl MacroAssembler for Assembler {
    type Reg = Reg;

    const LHS: Reg = Reg::RAX;
    const RHS: Reg = Reg::R10;
    const TABLE: Reg = Reg::R11;
    const TO: Reg = Reg::RBX;
    const FROM: Reg = Reg::R12;
    const INDEX: Reg = Reg::R13;
    const LEN: Reg = Reg::R14;
    const SP: Reg = Reg::RSP;
    const FP: Reg = Reg::RBP;

    /// System V's for scalars
    /// ([psABI](https://gitlab.com/x86-psABIs/x86-64-ABI)), on every system.
    const HYPE: Convention<Reg> = Convention {
        integers: &[Reg::RDI, Reg::RSI, Reg::RDX, Reg::RCX, Reg::R8, Reg::R9],
        float_count: 8,
        registers: Registers::ByKind,
        stack: StackSlots::Words,
        shadow_size: 0,
    };
    const RESULTS: [Reg; 2] = [Reg::RAX, Reg::RDX];
    const RESULT_ADDRESS: Reg = Reg::R10;
    /// As the kernel takes them on x86-64
    /// ([syscall(2)](https://man7.org/linux/man-pages/man2/syscall.2.html)), which loses `rcx`
    /// and `r11`.
    const SYSCALL_NUMBER: Reg = Reg::RAX;
    const SYSCALL_WORDS: [Reg; 6] = [Reg::RDI, Reg::RSI, Reg::RDX, Reg::R10, Reg::R8, Reg::R9];

    fn external(system: System) -> Option<Convention<Reg>> {
        match system {
            System::Linux => None,
            System::Macos => unreachable!("no code is written for macOS on x86-64"),
            // [Microsoft's](https://learn.microsoft.com/en-us/cpp/build/x64-calling-convention).
            System::Windows => Some(Convention {
                integers: &[Reg::RCX, Reg::RDX, Reg::R8, Reg::R9],
                float_count: 4,
                registers: Registers::ByPosition,
                stack: StackSlots::Words,
                shadow_size: 32,
            }),
        }
    }

    fn code(&self) -> &Code {
        &self.code
    }

    fn code_mut(&mut self) -> &mut Code {
        &mut self.code
    }

    fn clear(&mut self) {
        self.code.clear();
        self.branches.clear();
    }

    /// A function ends in an instruction that is not run, so that where a call at its end
    /// returns to is still in it: Windows finds by that address how a function is unwound.
    fn finish(&mut self) -> Result<(), TooLarge> {
        self.push(Inst::Int3);
        self.write_branches()
    }

    fn enter(&mut self, size: u32) {
        self.push(Inst::Push { rn: Reg::RBP });
        self.mov(Reg::RBP, Reg::RSP);
        self.grow(size);
    }

    /// The stack pointer by `lea`, as a function ends that
    /// [Windows unwinds](https://learn.microsoft.com/en-us/cpp/build/prolog-and-epilog).
    fn leave(&mut self) {
        self.push(Inst::Lea {
            rd: Reg::RSP,
            of: Address {
                base: Reg::RBP,
                offset: 0,
            },
        });
        self.push(Inst::Pop { rd: Reg::RBP });
        self.push(Inst::Ret);
    }

    fn branch(&mut self, to: Label) {
        self.jmp(to);
    }

    fn branch_if_equal(&mut self, value: u64, to: Label) {
        if let Ok(value) = i32::try_from(value.cast_signed()) {
            self.arith_imm(BinaryOp::Cmp, Self::LHS, value);
        } else {
            self.mov_imm(Self::RHS, value);
            self.arith(BinaryOp::Cmp, Self::LHS, Self::RHS);
        }
        self.branch_if(Cond::E, to);
    }

    fn branch_if_zero(&mut self, to: Label) {
        self.arith_imm(BinaryOp::Cmp, Self::LHS, 0);
        self.branch_if(Cond::E, to);
    }

    /// Where the instruction does not reach the address, the register loaded holds it first.
    fn load(&mut self, width: Width, extension: Extension, rd: Reg, mem: Mem<Reg>) {
        let at = Self::reached(mem).unwrap_or_else(|| {
            self.address(rd, mem);
            Address {
                base: rd,
                offset: 0,
            }
        });
        let from = Operand::Mem(at);
        self.push(Inst::Load {
            width,
            extension,
            rd,
            from,
        });
    }

    fn store(&mut self, width: Width, value: Reg, mem: Mem<Reg>) {
        let to = Self::reached(mem).unwrap_or_else(|| {
            assert_ne!(value, Self::TO, "the address would replace the value");
            self.address(Self::TO, mem);
            Address {
                base: Self::TO,
                offset: 0,
            }
        });
        self.push(Inst::Store {
            width,
            rn: value,
            to,
        });
    }

    fn address(&mut self, rd: Reg, mem: Mem<Reg>) {
        match Self::reached(mem) {
            Some(Address { base, offset: 0 }) if base == rd => {}
            Some(of) => self.push(Inst::Lea { rd, of }),
            None => {
                self.mov_imm(Self::TEMP, mem.offset);
                self.arith(BinaryOp::Add, Self::TEMP, mem.base);
                self.mov(rd, Self::TEMP);
            }
        }
    }

    fn address_of(&mut self, rd: Reg, target: SymbolRef) {
        self.push_linked(Inst::LeaRip { rd }, target);
    }

    fn copy(&mut self, size: u64) {
        let chunk = |asm: &mut Self, width: Width, offset: i32| {
            let (rd, rn) = (Self::RHS, Self::RHS);
            asm.push(Inst::Load {
                width,
                extension: Extension::Zero,
                rd,
                from: Operand::Mem(Address {
                    base: Self::FROM,
                    offset,
                }),
            });
            let base = Self::TO;
            asm.push(Inst::Store {
                width,
                rn,
                to: Address { base, offset },
            });
        };
        let (words, rest) = (size / 8, size % 8);
        // Where the bytes after the words start, from the two addresses.
        let mut offset = 0;
        if size <= Self::COPY_UNROLLED_MAX {
            for _ in 0..words {
                chunk(self, Width::X, offset);
                offset += 8;
            }
        } else {
            let step = self.code.label();
            self.mov_imm(Self::LHS, words);
            self.code.bind(step);
            chunk(self, Width::X, 0);
            self.arith_imm(BinaryOp::Add, Self::FROM, 8);
            self.arith_imm(BinaryOp::Add, Self::TO, 8);
            self.arith_imm(BinaryOp::Sub, Self::LHS, 1);
            self.branch_if(Cond::Ne, step);
        }
        for (width, bytes) in [(Width::W, 4), (Width::H, 2), (Width::B, 1)] {
            if rest & u64::from(width.bytes()) != 0 {
                chunk(self, width, offset);
                offset += bytes;
            }
        }
    }

    fn mov(&mut self, rd: Reg, rn: Reg) {
        self.push(Inst::Mov { rd, rn });
    }

    fn mov_imm(&mut self, rd: Reg, value: u64) {
        self.push(Inst::MovImm { rd, imm: value });
    }

    fn sub(&mut self, rd: Reg, rn: Reg) {
        self.arith(BinaryOp::Sub, rd, rn);
    }

    fn step(&mut self, step: Step, address: Reg, count: Reg, stride: u64) {
        let distance = self.product(count, stride);
        let op = match step {
            Step::Forward => BinaryOp::Add,
            Step::Back => BinaryOp::Sub,
        };
        self.arith(op, address, distance);
    }

    fn multiple(&mut self, count: Reg, size: u64) {
        let product = self.product(count, size);
        self.mov(Self::LHS, product);
    }

    fn distance(&mut self, stride: u64) {
        self.sub(Self::LHS, Self::RHS);
        self.mov_imm(Self::TEMP, stride);
        self.push(Inst::Cqo);
        self.push(Inst::Unary {
            op: UnaryOp::Idiv,
            rd: Self::TEMP,
        });
    }

    fn binary(&mut self, op: BinOp, scalar: Scalar, site: Site<'_>) {
        match scalar {
            Scalar::Int(ty) => self.binary_int(op, ty, site),
            Scalar::Char => self.binary_int(op, Scalar::CHAR_NUMBER, site),
            Scalar::Float(ty) => self.binary_float(op, ty),
            Scalar::Bool => {
                let cond = match op {
                    BinOp::Eq => Cond::E,
                    BinOp::Ne => Cond::Ne,
                    _ => unreachable!("{op:?} takes no `bool`"),
                };
                self.arith(BinaryOp::Cmp, Self::LHS, Self::RHS);
                self.set(cond);
            }
            Scalar::Pointer | Scalar::Unit => unreachable!("no operator takes {scalar:?}"),
        }
    }

    fn unary(&mut self, op: UnOp, scalar: Scalar, mut site: Site<'_>) {
        let rd = Self::LHS;
        match (op, scalar) {
            (UnOp::Neg, Scalar::Int(ty)) => {
                self.push(Inst::Unary {
                    op: UnaryOp::Neg,
                    rd,
                });
                if ty.bits() == 64 {
                    // As a difference from zero: a signed one overflows, an unsigned one
                    // borrows.
                    let cond = match ty.signedness() {
                        Signedness::Signed => Cond::O,
                        Signedness::Unsigned => Cond::B,
                    };
                    self.check(cond, PanicKind::Overflow, &mut site);
                } else {
                    self.check_fits(ty, &mut site);
                }
            }
            (UnOp::Not, Scalar::Int(ty)) => {
                self.push(Inst::Unary {
                    op: UnaryOp::Not,
                    rd,
                });
                // The bits above an unsigned type's are zero again; a signed one's are still
                // its sign.
                if ty.signedness() == Signedness::Unsigned && ty.bits() < 64 {
                    self.extend(ty, rd);
                }
            }
            // A `bool` is 0 or 1.
            (UnOp::Not, Scalar::Bool) => self.arith_imm(BinaryOp::Xor, rd, 1),
            (UnOp::Neg, Scalar::Float(ty)) => {
                let sign = match ty {
                    FloatType::F32 => 1 << 31,
                    FloatType::F64 => Self::SIGN,
                };
                self.mov_imm(Self::TEMP, sign);
                self.arith(BinaryOp::Xor, rd, Self::TEMP);
            }
            (UnOp::CountOnes, Scalar::Int(_)) => {
                let op = CountOp::Ones;
                self.push(Inst::Count { op, rd, rn: rd });
            }
            (UnOp::LeadingZeros, Scalar::Int(ty)) => {
                let op = CountOp::LeadingZeros;
                self.push(Inst::Count { op, rd, rn: rd });
                self.arith_imm(BinaryOp::Sub, rd, 64 - i32::from(ty.bits()));
            }
            (UnOp::TrailingZeros, Scalar::Int(ty)) => {
                // A one past the bits of the type ends the count of zero there.
                if ty.bits() < 64 {
                    self.mov_imm(Self::TEMP, 1 << ty.bits());
                    self.arith(BinaryOp::Or, rd, Self::TEMP);
                }
                let op = CountOp::TrailingZeros;
                self.push(Inst::Count { op, rd, rn: rd });
            }
            (UnOp::Sqrt | UnOp::Floor | UnOp::Ceil | UnOp::Trunc, Scalar::Float(ty)) => {
                let size = FloatSize::from(ty);
                let float = FpReg::XMM0;
                self.push(Inst::MovToFp {
                    size,
                    rd: float,
                    rn: rd,
                });
                let mode = match op {
                    UnOp::Floor => Some(RoundMode::Down),
                    UnOp::Ceil => Some(RoundMode::Up),
                    UnOp::Trunc => Some(RoundMode::TowardZero),
                    _ => None,
                };
                self.push(match mode {
                    Some(mode) => Inst::Round {
                        mode,
                        size,
                        rd: float,
                        rn: float,
                    },
                    None => Inst::Sqrt {
                        size,
                        rd: float,
                        rn: float,
                    },
                });
                self.push(Inst::MovFromFp {
                    size,
                    rd,
                    rn: float,
                });
            }
            _ => {
                unreachable!("{op:?} takes no {scalar:?}")
            }
        }
    }

    fn mul_add(&mut self, ty: FloatType) {
        let size = FloatSize::from(ty);
        let (rd, rn, rm) = (FpReg::XMM0, FpReg::XMM1, FpReg::XMM2);
        for (rd, rn) in [(rd, Self::LHS), (rn, Self::RHS), (rm, Self::FROM)] {
            self.push(Inst::MovToFp { size, rd, rn });
        }
        self.push(Inst::MulAdd { size, rd, rn, rm });
        self.push(Inst::MovFromFp {
            size,
            rd: Self::LHS,
            rn: rd,
        });
    }

    fn extend(&mut self, ty: IntType, reg: Reg) {
        self.extend_to(reg, reg, ty);
    }

    fn fits(&mut self, from: NumberType, to: ConvertTy, unfit: Label) {
        let (value, temp) = (Self::LHS, Self::TEMP);
        let ConvertTy::Number(to) = to else {
            // Past the last character, as a number below zero is too when read unsigned.
            self.arith_imm(BinaryOp::Cmp, value, 0x10_ffff);
            self.branch_if(Cond::A, unfit);
            // The surrogates: 0x800 numbers from 0xD800.
            self.mov(temp, value);
            self.arith_imm(BinaryOp::Sub, temp, 0xd800);
            self.arith_imm(BinaryOp::Cmp, temp, 0x800);
            self.branch_if(Cond::B, unfit);
            return;
        };
        match (from, to) {
            (NumberType::Int(from), NumberType::Int(to)) => {
                let is_wide_unsigned =
                    from.bits() == 64 && from.signedness() == Signedness::Unsigned;
                if is_wide_unsigned && to.signedness() == Signedness::Signed {
                    // Past `i64`, which `to` extends like `from` alone below it.
                    self.arith_imm(BinaryOp::Cmp, value, 0);
                    self.branch_if(Cond::L, unfit);
                }
                if to.bits() < 64 {
                    self.extend_to(temp, value, to);
                    self.arith(BinaryOp::Cmp, temp, value);
                    self.branch_if(Cond::Ne, unfit);
                } else if from.signedness() == Signedness::Signed {
                    // To `u64`: below zero.
                    self.arith_imm(BinaryOp::Cmp, value, 0);
                    self.branch_if(Cond::L, unfit);
                }
            }
            (NumberType::Float(from), NumberType::Int(to)) => {
                let size = FloatSize::from(from);
                let (rn, rm) = (FpReg::XMM0, FpReg::XMM1);
                let rd = rn;
                self.push(Inst::MovToFp {
                    size,
                    rd,
                    rn: value,
                });
                // A NaN is unordered with itself.
                self.push(Inst::Ucomi { size, rn, rm: rn });
                self.branch_if(Cond::P, unfit);
                let bounds = FloatBounds::new(from, to);
                let below = match bounds.least {
                    Least::Included(_) => Cond::B,
                    Least::Excluded(_) => Cond::Be,
                };
                let (Least::Included(least) | Least::Excluded(least)) = bounds.least;
                for (bound, cond) in [(bounds.end, Cond::Ae), (least, below)] {
                    self.float_imm(size, rm, bound);
                    self.push(Inst::Ucomi { size, rn, rm });
                    self.branch_if(cond, unfit);
                }
            }
            (NumberType::Float(_), NumberType::Float(_)) => {
                let bound = Self::RHS;
                self.mov(temp, value);
                self.arith(BinaryOp::Add, temp, temp);
                self.mov_imm(bound, PAST_F32.start);
                self.arith(BinaryOp::Sub, temp, bound);
                self.mov_imm(bound, PAST_F32.end - PAST_F32.start);
                self.arith(BinaryOp::Cmp, temp, bound);
                self.branch_if(Cond::B, unfit);
            }
            (NumberType::Int(_), NumberType::Float(_)) => {
                unreachable!("every integer is a float's")
            }
        }
    }

    /// The instruction takes a signed number. An unsigned one past those is halved, its last
    /// bit kept where the half is rounded by it, and its float doubled.
    fn int_to_float(&mut self, from: IntType, to: FloatType) {
        let (size, value, half) = (FloatSize::from(to), Self::LHS, Self::TEMP);
        let rd = FpReg::XMM0;
        if from.bits() == 64 && from.signedness() == Signedness::Unsigned {
            let (large, done) = (self.code.label(), self.code.label());
            self.arith_imm(BinaryOp::Cmp, value, 0);
            self.branch_if(Cond::L, large);
            self.push(Inst::IntToFloat {
                size,
                rd,
                rn: value,
            });
            self.branch(done);
            self.code.bind(large);
            self.mov(half, value);
            self.push(Inst::ShiftImm {
                op: ShiftOp::Shr,
                rd: half,
                by: 1,
            });
            self.arith_imm(BinaryOp::And, value, 1);
            self.arith(BinaryOp::Or, half, value);
            self.push(Inst::IntToFloat { size, rd, rn: half });
            self.push(Inst::Float {
                op: FloatOp::Add,
                size,
                rd,
                rn: rd,
            });
            self.code.bind(done);
        } else {
            self.push(Inst::IntToFloat {
                size,
                rd,
                rn: value,
            });
        }
        self.float_from_result(to);
    }

    /// The instruction gives a signed number. One past those is converted less `2^63`, which
    /// is its highest bit.
    fn float_to_int(&mut self, from: FloatType, to: IntType) {
        let (size, rd) = (FloatSize::from(from), Self::LHS);
        let (rn, limit) = (FpReg::XMM0, FpReg::XMM1);
        self.float_to_result(from);
        if to.bits() < 64 || to.signedness() == Signedness::Signed {
            // The integer is held extended to 64 bits, as this gives it.
            self.push(Inst::FloatToInt { size, rd, rn });
            return;
        }
        let (large, done) = (self.code.label(), self.code.label());
        self.float_imm(size, limit, FloatBounds::pow2(from, 63));
        self.push(Inst::Ucomi {
            size,
            rn,
            rm: limit,
        });
        self.branch_if(Cond::Ae, large);
        self.push(Inst::FloatToInt { size, rd, rn });
        self.branch(done);
        self.code.bind(large);
        self.push(Inst::Float {
            op: FloatOp::Sub,
            size,
            rd: rn,
            rn: limit,
        });
        self.push(Inst::FloatToInt { size, rd, rn });
        self.mov_imm(Self::TEMP, Self::SIGN);
        self.arith(BinaryOp::Xor, rd, Self::TEMP);
        self.code.bind(done);
    }

    fn float_to_float(&mut self, from: FloatType, to: FloatType) {
        self.float_to_result(from);
        self.push(Inst::FloatToFloat {
            to: FloatSize::from(to),
            rd: FpReg::XMM0,
            rn: FpReg::XMM0,
        });
        self.float_from_result(to);
    }

    fn float_from_argument(&mut self, nth: u8, ty: FloatType) {
        self.push(Inst::MovFromFp {
            size: FloatSize::from(ty),
            rd: Self::LHS,
            rn: FpReg::xmm(nth),
        });
    }

    fn float_to_argument(&mut self, nth: u8, ty: FloatType) {
        self.push(Inst::MovToFp {
            size: FloatSize::from(ty),
            rd: FpReg::xmm(nth),
            rn: Self::LHS,
        });
    }

    /// In `xmm0`, as the first argument is.
    fn float_from_result(&mut self, ty: FloatType) {
        self.float_from_argument(0, ty);
    }

    fn float_to_result(&mut self, ty: FloatType) {
        self.float_to_argument(0, ty);
    }

    fn call(&mut self, target: SymbolRef) {
        self.push_linked(Inst::Call { offset: 0 }, target);
    }

    fn call_import(&mut self, import: ImportId) {
        self.push_linked(Inst::CallRip, SymbolRef::Import(import));
    }

    fn slot(&mut self, offset: u64) {
        let slot = Mem {
            base: Self::TABLE,
            offset,
        };
        self.load(Width::W, Extension::Sign, Self::TO, slot);
        self.arith(BinaryOp::Add, Self::TO, Self::TABLE);
    }

    fn call_slot(&mut self, offset: u64) {
        self.slot(offset);
        self.push(Inst::CallReg { rn: Self::TO });
    }

    fn syscall(&mut self) {
        self.push(Inst::Syscall);
    }

    /// The new thread shares every register with the one that started it but the stack pointer, which
    /// is at a multiple of 16, as before any call.
    fn run_thread(&mut self, run: SymbolRef) {
        let started = self.code.label();
        self.arith_imm(BinaryOp::Cmp, Self::RESULTS[0], 0);
        self.branch_if(Cond::Ne, started);
        // No caller's frame is above it.
        self.mov_imm(Reg::RBP, 0);
        let word = Mem {
            base: Reg::RSP,
            offset: 0,
        };
        self.load(Width::X, Extension::Zero, Self::HYPE.integers[0], word);
        self.call(run);
        linux::exit_thread(self);
        self.code.bind(started);
    }

    /// A plain load: the store is the one that waits, as compilers
    /// [map them](https://www.cl.cam.ac.uk/~pes20/cpp/cpp0xmappings.html).
    fn atomic_load(&mut self) {
        let mem = Mem {
            base: Self::TO,
            offset: 0,
        };
        self.load(Width::X, Extension::Zero, Self::LHS, mem);
    }

    fn atomic_store(&mut self) {
        self.atomic_swap();
    }

    fn atomic_swap(&mut self) {
        self.push(Inst::Xchg {
            rn: Self::LHS,
            at: Address {
                base: Self::TO,
                offset: 0,
            },
        });
    }

    fn atomic_compare_swap(&mut self) {
        const { assert!(Self::LHS.number() == Reg::RAX.number()) };
        self.push(Inst::LockCmpxchg {
            rn: Self::RHS,
            at: Address {
                base: Self::TO,
                offset: 0,
            },
        });
    }

    fn write_start(&mut self, symbols: &mut Symbols, system: System, start: Start) {
        Runtime::new(self, symbols, system).start(start);
    }

    /// A frame and a call, where a jump would do: each function of an executable for Windows
    /// starts with a frame's two instructions.
    fn write_heap(&mut self, state: SymbolRef, runtime: SymbolRef, arg_count: u8) {
        self.enter(0);
        for nth in (0..usize::from(arg_count)).rev() {
            self.mov(Self::HYPE.integers[nth + 1], Self::HYPE.integers[nth]);
        }
        self.address_of(Self::HYPE.integers[0], state);
        self.call(runtime);
        self.leave();
    }

    fn write_panic(&mut self, symbols: &mut Symbols, system: System, lock: Option<SymbolRef>) {
        Runtime::new(self, symbols, system).panic(lock);
    }

    fn write_thread_entry(&mut self, symbols: &mut Symbols, system: System, run: SymbolRef) {
        Runtime::new(self, symbols, system).thread_entry(run);
    }
}

impl Assembler {
    /// How far apart the stack's pages are touched as a frame grows: a page, so no step is
    /// over the pages that guard the stack's end.
    const PROBE_STEP: u32 = 4096;
    /// The most bytes of a struct copied by an instruction for each 8 of them; a longer one
    /// is copied by a loop.
    const COPY_UNROLLED_MAX: u64 = 64;
    /// A distance between values, an offset past an instruction's reach, and what an operation
    /// needs on its way.
    const TEMP: Reg = Reg::R15;
    /// The highest bit of a register: the sign of an integer and of an `f64`.
    const SIGN: u64 = 1 << 63;

    /// Moves the stack pointer down by `size`, with a write to every page on the way where
    /// that is more than one.
    fn grow(&mut self, size: u32) {
        let sub = |asm: &mut Self, size: u32| {
            let size = i32::try_from(size).expect("a frame is below 16 MiB");
            asm.arith_imm(BinaryOp::Sub, Reg::RSP, size);
        };
        if size == 0 {
            return;
        }
        if size + Frame::RECORD_SIZE <= Self::PROBE_STEP {
            // The frame pointer saved is a write at the top of this page's worth.
            sub(self, size);
            return;
        }
        // What is written says nothing.
        let counter = Self::TO;
        let touch = Inst::Store {
            width: Width::X,
            rn: counter,
            to: Address {
                base: Reg::RSP,
                offset: 0,
            },
        };
        let (steps, rest) = (size / Self::PROBE_STEP, size % Self::PROBE_STEP);
        if steps > 0 {
            self.mov_imm(counter, u64::from(steps));
            let step = self.code.label();
            self.code.bind(step);
            sub(self, Self::PROBE_STEP);
            self.push(touch);
            self.arith_imm(BinaryOp::Sub, counter, 1);
            self.branch_if(Cond::Ne, step);
        }
        if rest > 0 {
            sub(self, rest);
            self.push(touch);
        }
    }

    /// An address as a load or a store takes it, where its offset is in 32 bits with a sign.
    fn reached(mem: Mem<Reg>) -> Option<Address> {
        let base = mem.base;
        let offset = i32::try_from(mem.offset).ok()?;
        Some(Address { base, offset })
    }

    /// The register that holds `count * stride`.
    fn product(&mut self, count: Reg, stride: u64) -> Reg {
        let rd = Self::TEMP;
        self.mov_imm(rd, stride);
        self.push(Inst::Imul { rd, rn: count });
        rd
    }

    /// `LHS` is 1 where a condition holds and 0 where not.
    fn set(&mut self, cond: Cond) {
        let rd = Self::LHS;
        self.push(Inst::Set { cond, rd });
        self.push(Inst::Load {
            width: Width::B,
            extension: Extension::Zero,
            rd,
            from: Operand::Reg(rd),
        });
    }

    /// `rd` is the low bits of `rn` as an integer of the type `ty` holds them.
    fn extend_to(&mut self, rd: Reg, rn: Reg, ty: IntType) {
        let extension = Extension::from(ty);
        let width = match ty.bits() {
            8 => Width::B,
            16 => Width::H,
            32 => Width::W,
            64 => Width::X,
            bits => {
                // To the top of the register, and back.
                if rd != rn {
                    self.mov(rd, rn);
                }
                let back = match extension {
                    Extension::Zero => ShiftOp::Shr,
                    Extension::Sign => ShiftOp::Sar,
                };
                for op in [ShiftOp::Shl, back] {
                    let by = 64 - bits;
                    self.push(Inst::ShiftImm { op, rd, by });
                }
                return;
            }
        };
        self.push(Inst::Load {
            width,
            extension,
            rd,
            from: Operand::Reg(rn),
        });
    }

    /// A floating-point register holds the float of these bits. `TEMP` is lost.
    fn float_imm(&mut self, size: FloatSize, rd: FpReg, bits: u64) {
        self.mov_imm(Self::TEMP, bits);
        self.push(Inst::MovToFp {
            size,
            rd,
            rn: Self::TEMP,
        });
    }

    /// Branches to the code that panics where a condition holds.
    fn check(&mut self, cond: Cond, kind: PanicKind, site: &mut Site<'_>) {
        let label = site.label(&mut self.code, kind);
        self.branch_if(cond, label);
    }

    /// Panics unless `rax` is a value of an integer type narrower than a register: unless
    /// extending its low bits as the type says gives it back.
    fn check_fits(&mut self, ty: IntType, site: &mut Site<'_>) {
        self.extend_to(Self::TEMP, Self::LHS, ty);
        self.arith(BinaryOp::Cmp, Self::TEMP, Self::LHS);
        self.check(Cond::Ne, PanicKind::Overflow, site);
    }

    /// An integer is held extended to 64 bits as its type says, so an operation on 64 bits
    /// gives the exact result of a narrower type, which is then held to the type's range.
    fn binary_int(&mut self, op: BinOp, ty: IntType, mut site: Site<'_>) {
        let (lhs, rhs) = (Self::LHS, Self::RHS);
        let is_signed = ty.signedness() == Signedness::Signed;
        let is_full = ty.bits() == 64;
        let by_sign = |signed: Cond, unsigned: Cond| if is_signed { signed } else { unsigned };
        match op {
            BinOp::Add | BinOp::Sub => {
                let op = match op {
                    BinOp::Add => BinaryOp::Add,
                    _ => BinaryOp::Sub,
                };
                self.arith(op, lhs, rhs);
                if is_full {
                    // The overflow of a signed one, and of an unsigned one the carry of a sum
                    // and the borrow of a difference.
                    let cond = by_sign(Cond::O, Cond::B);
                    self.check(cond, PanicKind::Overflow, &mut site);
                } else {
                    self.check_fits(ty, &mut site);
                }
            }
            BinOp::Mul => {
                if is_signed {
                    self.push(Inst::Imul { rd: lhs, rn: rhs });
                    self.check(Cond::O, PanicKind::Overflow, &mut site);
                } else {
                    let op = UnaryOp::Mul;
                    self.push(Inst::Unary { op, rd: rhs });
                    self.check(Cond::B, PanicKind::Overflow, &mut site);
                }
                if !is_full {
                    self.check_fits(ty, &mut site);
                }
            }
            BinOp::Div | BinOp::Rem => self.divide(op, ty, &mut site),
            BinOp::Shl | BinOp::Shr => {
                // A count below zero is, read without its sign, past every width.
                self.arith_imm(BinaryOp::Cmp, rhs, i32::from(ty.bits()));
                self.check(Cond::Ae, PanicKind::Overflow, &mut site);
                self.mov(Reg::RCX, rhs);
                let op = match op {
                    BinOp::Shl => ShiftOp::Shl,
                    _ if is_signed => ShiftOp::Sar,
                    _ => ShiftOp::Shr,
                };
                self.push(Inst::Shift { op, rd: lhs });
                if op == ShiftOp::Shl && !is_full {
                    // The bits shifted out of the type are dropped.
                    self.extend(ty, lhs);
                }
            }
            BinOp::AddWrapping | BinOp::SubWrapping | BinOp::MulWrapping => {
                // The low 64 bits of the result are the 64 bits' own, then the type's.
                match op {
                    BinOp::AddWrapping => self.arith(BinaryOp::Add, lhs, rhs),
                    BinOp::SubWrapping => self.arith(BinaryOp::Sub, lhs, rhs),
                    _ => self.push(Inst::Imul { rd: lhs, rn: rhs }),
                }
                if !is_full {
                    self.extend(ty, lhs);
                }
            }
            BinOp::BitAnd => self.arith(BinaryOp::And, lhs, rhs),
            BinOp::BitXor => self.arith(BinaryOp::Xor, lhs, rhs),
            BinOp::BitOr => self.arith(BinaryOp::Or, lhs, rhs),
            BinOp::Eq | BinOp::Ne | BinOp::Lt | BinOp::Le | BinOp::Gt | BinOp::Ge => {
                let cond = match op {
                    BinOp::Eq => Cond::E,
                    BinOp::Ne => Cond::Ne,
                    BinOp::Lt => by_sign(Cond::L, Cond::B),
                    BinOp::Le => by_sign(Cond::Le, Cond::Be),
                    BinOp::Gt => by_sign(Cond::G, Cond::A),
                    _ => by_sign(Cond::Ge, Cond::Ae),
                };
                self.arith(BinaryOp::Cmp, lhs, rhs);
                self.set(cond);
            }
        }
    }

    /// `rax = rax / r10`, or what remains. The instruction traps where the quotient is past 64
    /// bits, as the least value's by -1 is, so by -1 nothing is divided: the quotient is the
    /// negated value, and nothing remains.
    fn divide(&mut self, op: BinOp, ty: IntType, site: &mut Site<'_>) {
        let (lhs, rhs, high) = (Self::LHS, Self::RHS, Reg::RDX);
        let (is_rem, is_full) = (op == BinOp::Rem, ty.bits() == 64);
        self.arith_imm(BinaryOp::Cmp, rhs, 0);
        self.check(Cond::E, PanicKind::DivisionByZero, site);
        if ty.signedness() == Signedness::Unsigned {
            self.mov_imm(high, 0);
            let op = UnaryOp::Div;
            self.push(Inst::Unary { op, rd: rhs });
            if is_rem {
                self.mov(lhs, high);
            }
            return;
        }
        let (by_other, done) = (self.code.label(), self.code.label());
        self.arith_imm(BinaryOp::Cmp, rhs, -1);
        self.branch_if(Cond::Ne, by_other);
        if is_rem {
            self.mov_imm(lhs, 0);
        } else {
            let op = UnaryOp::Neg;
            self.push(Inst::Unary { op, rd: lhs });
            if is_full {
                self.check(Cond::O, PanicKind::Overflow, site);
            } else {
                self.check_fits(ty, site);
            }
        }
        self.branch(done);
        self.code.bind(by_other);
        self.push(Inst::Cqo);
        let op = UnaryOp::Idiv;
        self.push(Inst::Unary { op, rd: rhs });
        if is_rem {
            self.mov(lhs, high);
        }
        self.code.bind(done);
    }

    /// A float is held as its bits, and computed with in `xmm0` and `xmm1`.
    fn binary_float(&mut self, op: BinOp, ty: FloatType) {
        let size = FloatSize::from(ty);
        let (lhs, rhs) = (FpReg::XMM0, FpReg::XMM1);
        for (rd, rn) in [(lhs, Self::LHS), (rhs, Self::RHS)] {
            self.push(Inst::MovToFp { size, rd, rn });
        }
        let op = match op {
            BinOp::Add => FloatOp::Add,
            BinOp::Sub => FloatOp::Sub,
            BinOp::Mul => FloatOp::Mul,
            BinOp::Div => FloatOp::Div,
            BinOp::Eq | BinOp::Ne => {
                // A NaN sets the flag of two equal floats, and the parity flag with it.
                let (cond, nan, join) = match op {
                    BinOp::Eq => (Cond::E, Cond::Np, BinaryOp::And),
                    _ => (Cond::Ne, Cond::P, BinaryOp::Or),
                };
                self.push(Inst::Ucomi {
                    size,
                    rn: lhs,
                    rm: rhs,
                });
                let rd = Self::TEMP;
                self.push(Inst::Set { cond: nan, rd });
                self.push(Inst::Set {
                    cond,
                    rd: Self::LHS,
                });
                self.arith(join, Self::LHS, rd);
                self.push(Inst::Load {
                    width: Width::B,
                    extension: Extension::Zero,
                    rd: Self::LHS,
                    from: Operand::Reg(Self::LHS),
                });
                return;
            }
            BinOp::Lt | BinOp::Le | BinOp::Gt | BinOp::Ge => {
                // Above, and above or equal, are false of a comparison with a NaN, where below
                // is true: so a float below another is asked as the other above it.
                let (rn, rm, cond) = match op {
                    BinOp::Lt => (rhs, lhs, Cond::A),
                    BinOp::Le => (rhs, lhs, Cond::Ae),
                    BinOp::Gt => (lhs, rhs, Cond::A),
                    _ => (lhs, rhs, Cond::Ae),
                };
                self.push(Inst::Ucomi { size, rn, rm });
                self.set(cond);
                return;
            }
            BinOp::Rem
            | BinOp::Shl
            | BinOp::Shr
            | BinOp::BitAnd
            | BinOp::BitXor
            | BinOp::BitOr
            | BinOp::AddWrapping
            | BinOp::SubWrapping
            | BinOp::MulWrapping => unreachable!("{op:?} takes no float"),
        };
        self.push(Inst::Float {
            op,
            size,
            rd: lhs,
            rn: rhs,
        });
        self.push(Inst::MovFromFp {
            size,
            rd: Self::LHS,
            rn: lhs,
        });
    }
}

#[cfg(test)]
mod tests {
    use alloc::vec::Vec;

    use link::{DatumId, FunctionId};

    use super::*;
    use crate::x86_64::assembler::bytes;

    const fn sub(rd: Reg, imm: i32) -> Inst {
        let op = BinaryOp::Sub;
        Inst::Imm { op, rd, imm }
    }

    #[test]
    fn a_frame_past_a_page_touches_every_page() {
        let entered = |size| {
            let mut asm = Assembler::default();
            asm.enter(size);
            asm.write_branches().unwrap();
            Vec::from(asm.code.bytes())
        };
        let saved = [
            Inst::Push { rn: Reg::RBP },
            Inst::Mov {
                rd: Reg::RBP,
                rn: Reg::RSP,
            },
        ];
        let frame = |insts: &[Inst]| bytes(&[&saved[..], insts].concat());
        let touch = Inst::Store {
            width: Width::X,
            rn: Reg::RBX,
            to: Address {
                base: Reg::RSP,
                offset: 0,
            },
        };
        let steps = |count| Inst::MovImm {
            rd: Reg::RBX,
            imm: count,
        };
        // Back over the 7 bytes that move the stack pointer, the 4 of the write, the 4 that
        // count and the 6 of the branch.
        let again = Inst::Jcc {
            cond: Cond::Ne,
            offset: -21,
        };
        assert_eq!(entered(0), frame(&[]));
        // With the 16 bytes above it, a page.
        assert_eq!(entered(4080), frame(&[sub(Reg::RSP, 4080)]));
        let page = [sub(Reg::RSP, 4096), touch, sub(Reg::RBX, 1), again];
        assert_eq!(entered(4096), frame(&[&[steps(1)][..], &page].concat()));
        let rest = [sub(Reg::RSP, 16), touch];
        let expected = frame(&[&[steps(2)][..], &page, &rest].concat());
        assert_eq!(entered(8208), expected);
    }

    #[test]
    fn a_heap_function_is_given_its_state_before_its_arguments() {
        let mut asm = Assembler::default();
        let state = SymbolRef::Datum(DatumId::new(2));
        let runtime = SymbolRef::Function(FunctionId::new(3));
        asm.write_heap(state, runtime, 2);
        asm.finish().unwrap();
        let mov = |rd, rn| Inst::Mov { rd, rn };
        let expected = [
            Inst::Push { rn: Reg::RBP },
            mov(Reg::RBP, Reg::RSP),
            mov(Reg::RDX, Reg::RSI),
            mov(Reg::RSI, Reg::RDI),
            Inst::LeaRip { rd: Reg::RDI },
            Inst::Call { offset: 0 },
            Inst::Lea {
                rd: Reg::RSP,
                of: Address {
                    base: Reg::RBP,
                    offset: 0,
                },
            },
            Inst::Pop { rd: Reg::RBP },
            Inst::Ret,
            Inst::Int3,
        ];
        assert_eq!(asm.code.bytes(), bytes(&expected));
        let targets: Vec<_> = asm.code.links().iter().map(|link| link.target).collect();
        assert_eq!(targets, [state, runtime]);
    }

    #[test]
    fn an_address_past_32_bits_is_added_through_a_register() {
        let far = |offset| Mem {
            base: Reg::R12,
            offset,
        };
        let near = |base| Address { base, offset: 0 };
        let written = |write: &dyn Fn(&mut Assembler)| {
            let mut asm = Assembler::default();
            write(&mut asm);
            Vec::from(asm.code.bytes())
        };
        let last = Address {
            base: Reg::R12,
            offset: i32::MAX,
        };
        assert_eq!(
            written(&|asm| asm.address(Reg::RAX, far(0x7fff_ffff))),
            bytes(&[Inst::Lea {
                rd: Reg::RAX,
                of: last,
            }])
        );
        // `r15` is the sum.
        let sum = |rd| {
            [
                Inst::MovImm {
                    rd: Reg::R15,
                    imm: 0x8000_0000,
                },
                Inst::Binary {
                    op: BinaryOp::Add,
                    rd: Reg::R15,
                    rn: Reg::R12,
                },
                Inst::Mov { rd, rn: Reg::R15 },
            ]
        };
        let load = Inst::Load {
            width: Width::B,
            extension: Extension::Sign,
            rd: Reg::RCX,
            from: Operand::Mem(near(Reg::RCX)),
        };
        assert_eq!(
            written(&|asm| asm.load(Width::B, Extension::Sign, Reg::RCX, far(0x8000_0000))),
            bytes(&[&sum(Reg::RCX)[..], &[load]].concat())
        );
        let store = Inst::Store {
            width: Width::H,
            rn: Reg::RCX,
            to: near(Reg::RBX),
        };
        assert_eq!(
            written(&|asm| asm.store(Width::H, Reg::RCX, far(0x8000_0000))),
            bytes(&[&sum(Reg::RBX)[..], &[store]].concat())
        );
    }
}
