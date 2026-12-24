use link::{ImportId, RelocationKind, SymbolRef};
use sema::{BinOp, ConvertTy, PanicKind, Scalar, Step, UnOp};
use syntax::{FloatType, IntType, NumberType, Signedness};

use crate::aarch64::assembler::Assembler;
use crate::aarch64::inst::{
    BinaryOp, Cond, FloatOp, FloatSize, FloatUnaryOp, ImmOp, Inst, LoadKind, MulAddOp,
};
use crate::aarch64::reg::{FpReg, Reg};
use crate::aarch64::runtime::{Runtime, linux};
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

const _: () = assert!(Frame::SIZE_MAX + Frame::RECORD_SIZE < Inst::IMM_END);

/// Every operation is in `x9` and `x10`, or in `v0` and `v1` for a float. `x16` holds the
/// address written to and `x17` the address read from.
impl MacroAssembler for Assembler {
    type Reg = Reg;

    const LHS: Reg = Reg::X9;
    const RHS: Reg = Reg::X10;
    const TABLE: Reg = Self::TEMP;
    const TO: Reg = Reg::X16;
    const FROM: Reg = Reg::X17;
    const INDEX: Reg = Reg::X12;
    const LEN: Reg = Reg::X13;
    const SP: Reg = Reg::SP;
    const FP: Reg = Reg::FP;

    /// AAPCS64's for scalars.
    const HYPE: Convention<Reg> = Convention {
        integers: &[
            Reg::X0,
            Reg::X1,
            Reg::X2,
            Reg::x(3),
            Reg::x(4),
            Reg::x(5),
            Reg::x(6),
            Reg::x(7),
        ],
        float_count: 8,
        registers: Registers::ByKind,
        stack: StackSlots::Words,
        shadow_size: 0,
    };
    const RESULTS: [Reg; 2] = [Reg::X0, Reg::X1];
    const RESULT_ADDRESS: Reg = Reg::X8;
    /// As the kernel takes them on aarch64
    /// ([syscall(2)](https://man7.org/linux/man-pages/man2/syscall.2.html)).
    const SYSCALL_NUMBER: Reg = Reg::X8;
    const SYSCALL_WORDS: [Reg; 6] = [Reg::X0, Reg::X1, Reg::X2, Reg::x(3), Reg::x(4), Reg::x(5)];

    fn external(system: System) -> Option<Convention<Reg>> {
        match system {
            System::Linux => None,
            // Each argument on the stack at its own size, aligned to it, as [Apple's arm64
            // rules](https://developer.apple.com/documentation/xcode/writing-arm64-code-for-apple-platforms#Pass-arguments-to-functions-correctly)
            // pack them.
            System::Macos => Some(Convention {
                stack: StackSlots::Packed,
                ..Self::HYPE
            }),
            System::Windows => unreachable!("no code is written for Windows on aarch64"),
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

    fn finish(&mut self) -> Result<(), TooLarge> {
        self.write_branches()
    }

    fn enter(&mut self, size: u32) {
        self.push(Inst::StpPre {
            rt: Reg::FP,
            rt2: Reg::LR,
            base: Reg::SP,
            offset: -16,
        });
        self.offset(ImmOp::Add, Reg::FP, Reg::SP, 0);
        self.grow(size);
    }

    fn leave(&mut self) {
        self.offset(ImmOp::Add, Reg::SP, Reg::FP, 0);
        self.push(Inst::LdpPost {
            rt: Reg::FP,
            rt2: Reg::LR,
            base: Reg::SP,
            offset: 16,
        });
        self.push(Inst::Ret);
    }

    fn branch(&mut self, to: Label) {
        self.branch_at(None, to);
    }

    fn branch_if_equal(&mut self, value: u64, to: Label) {
        match u32::try_from(value) {
            Ok(value) if value < 1 << 12 => self.push(Inst::cmp_imm(Self::LHS, value)),
            _ => {
                self.mov_imm(Self::RHS, value);
                self.push(Inst::cmp(Self::LHS, Self::RHS));
            }
        }
        self.branch_if(Cond::Eq, to);
    }

    fn branch_if_zero(&mut self, to: Label) {
        self.push(Inst::cmp_imm(Self::LHS, 0));
        self.branch_if(Cond::Eq, to);
    }

    /// Where the instruction does not reach the address, the register loaded holds it first.
    fn load(&mut self, width: Width, extension: Extension, rd: Reg, mem: Mem<Reg>) {
        let (base, offset) = if let Some(offset) = Self::scaled(mem, width) {
            (mem.base, offset)
        } else {
            self.address(rd, mem);
            (rd, 0)
        };
        self.push(Inst::Load {
            kind: LoadKind::new(width, extension),
            rt: rd,
            base,
            offset,
        });
    }

    fn store(&mut self, width: Width, value: Reg, mem: Mem<Reg>) {
        let (base, offset) = if let Some(offset) = Self::scaled(mem, width) {
            (mem.base, offset)
        } else {
            assert_ne!(value, Self::TO, "the address would replace the value");
            self.address(Self::TO, mem);
            (Self::TO, 0)
        };
        self.push(Inst::Store {
            width,
            rt: value,
            base,
            offset,
        });
    }

    /// An offset past what an `add` reaches is of a value the frame does not hold, so above
    /// another register than the stack pointer, and goes through `x11`.
    fn address(&mut self, rd: Reg, mem: Mem<Reg>) {
        let Mem { base, offset } = mem;
        match u32::try_from(offset)
            .ok()
            .filter(|&offset| offset < Inst::IMM_END)
        {
            Some(0) if base == rd => {}
            Some(offset) => self.offset(ImmOp::Add, rd, base, offset),
            None => {
                assert_ne!(base, Reg::SP, "a frame is inside an `add`'s reach");
                self.mov_imm(Self::TEMP, offset);
                self.arith(BinaryOp::Add, rd, base, Self::TEMP);
            }
        }
    }

    /// `adrp` and `add`.
    fn address_of(&mut self, rd: Reg, target: SymbolRef) {
        self.push_linked(Inst::Adrp { rd }, RelocationKind::AdrPage21, target);
        self.push_linked(
            Inst::Imm {
                op: ImmOp::Add,
                rd,
                rn: rd,
                imm: 0,
            },
            RelocationKind::AddLo12,
            target,
        );
    }

    fn copy(&mut self, size: u64) {
        let (to, from, data) = (Self::TO, Self::FROM, Self::RHS);
        let chunk = |asm: &mut Self, width: Width, offset: u32| {
            let (kind, rt) = (LoadKind::new(width, Extension::Zero), data);
            let base = from;
            asm.push(Inst::Load {
                kind,
                rt,
                base,
                offset,
            });
            let base = to;
            asm.push(Inst::Store {
                width,
                rt,
                base,
                offset,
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
            let (counter, step) = (Self::LHS, self.code.label());
            self.mov_imm(counter, words);
            self.code.bind(step);
            chunk(self, Width::X, 0);
            for (op, rd) in [(ImmOp::Add, from), (ImmOp::Add, to), (ImmOp::Subs, counter)] {
                let (rn, imm) = (rd, if rd == counter { 1 } else { 8 });
                self.push(Inst::Imm { op, rd, rn, imm });
            }
            self.branch_if(Cond::Ne, step);
        }
        for width in [Width::W, Width::H, Width::B] {
            if rest & u64::from(width.bytes()) != 0 {
                chunk(self, width, offset);
                offset += width.bytes();
            }
        }
    }

    fn mov(&mut self, rd: Reg, rn: Reg) {
        self.offset(ImmOp::Add, rd, rn, 0);
    }

    /// `movz` of its lowest 16-bit word that is not zero, and a `movk` for each other one.
    fn mov_imm(&mut self, rd: Reg, value: u64) {
        let mut is_first = true;
        for word in 0..4_u8 {
            // Truncated to the word, as meant.
            let imm = (value >> (16 * word)) as u16;
            if imm == 0 {
                continue;
            }
            self.push(if is_first {
                Inst::MovZ { rd, imm, word }
            } else {
                Inst::MovK { rd, imm, word }
            });
            is_first = false;
        }
        if is_first {
            self.push(Inst::MovZ {
                rd,
                imm: 0,
                word: 0,
            });
        }
    }

    fn sub(&mut self, rd: Reg, rn: Reg) {
        self.arith(BinaryOp::Sub, rd, rd, rn);
    }

    fn step(&mut self, step: Step, address: Reg, count: Reg, stride: u64) {
        self.mov_imm(Self::STRIDE, stride);
        self.push(Inst::MulAdd {
            op: match step {
                Step::Forward => MulAddOp::Madd,
                Step::Back => MulAddOp::Msub,
            },
            rd: address,
            rn: count,
            rm: Self::STRIDE,
            ra: address,
        });
    }

    fn multiple(&mut self, count: Reg, size: u64) {
        self.mov_imm(Self::STRIDE, size);
        self.mov_imm(Self::LHS, 0);
        self.push(Inst::MulAdd {
            op: MulAddOp::Madd,
            rd: Self::LHS,
            rn: count,
            rm: Self::STRIDE,
            ra: Self::LHS,
        });
    }

    fn distance(&mut self, stride: u64) {
        self.sub(Self::LHS, Self::RHS);
        self.mov_imm(Self::STRIDE, stride);
        self.arith(BinaryOp::Sdiv, Self::LHS, Self::LHS, Self::STRIDE);
    }

    fn binary(&mut self, op: BinOp, scalar: Scalar, site: Site<'_>) {
        match scalar {
            Scalar::Int(ty) => self.binary_int(op, ty, site),
            Scalar::Char => self.binary_int(op, Scalar::CHAR_NUMBER, site),
            Scalar::Float(ty) => self.binary_float(op, ty),
            Scalar::Bool => {
                let cond = match op {
                    BinOp::Eq => Cond::Eq,
                    BinOp::Ne => Cond::Ne,
                    _ => unreachable!("{op:?} takes no `bool`"),
                };
                self.push(Inst::cmp(Self::LHS, Self::RHS));
                self.push(Inst::Cset {
                    rd: Self::LHS,
                    cond,
                });
            }
            Scalar::Pointer | Scalar::Unit => unreachable!("no operator takes {scalar:?}"),
        }
    }

    fn unary(&mut self, op: UnOp, scalar: Scalar, mut site: Site<'_>) {
        let value = Self::LHS;
        match (op, scalar) {
            (UnOp::Neg, Scalar::Int(ty)) => {
                let is_full = ty.bits() == 64;
                let op = if is_full {
                    BinaryOp::Subs
                } else {
                    BinaryOp::Sub
                };
                self.arith(op, value, Reg::ZR, value);
                if is_full {
                    // As a difference from zero: a signed one overflows, an unsigned one
                    // borrows.
                    let cond = Self::by_sign(ty, Cond::Vs, Cond::Lo);
                    self.check(cond, PanicKind::Overflow, &mut site);
                } else {
                    self.check_fits(ty, &mut site);
                }
            }
            (UnOp::Not, Scalar::Int(ty)) => {
                self.arith(BinaryOp::Orn, value, Reg::ZR, value);
                // The bits above an unsigned type's are zero again; a signed one's are still
                // its sign.
                if ty.signedness() == Signedness::Unsigned && ty.bits() < 64 {
                    self.push(Inst::extend(Extension::Zero, value, value, ty.bits()));
                }
            }
            (UnOp::Not, Scalar::Bool) => {
                self.push(Inst::cmp_imm(value, 0));
                self.push(Inst::Cset {
                    rd: value,
                    cond: Cond::Eq,
                });
            }
            (UnOp::CountOnes, Scalar::Int(_)) => {
                let size = FloatSize::D;
                let (rd, rn) = (FpReg::V0, value);
                self.push(Inst::FmovToFp { size, rd, rn });
                let rn = rd;
                self.push(Inst::Cnt { rd, rn });
                self.push(Inst::Addv { rd, rn });
                let rd = value;
                self.push(Inst::FmovFromFp { size, rd, rn });
            }
            (UnOp::LeadingZeros, Scalar::Int(ty)) => {
                let (rd, rn) = (value, value);
                self.push(Inst::Clz { rd, rn });
                self.offset(ImmOp::Sub, rd, rn, 64 - u32::from(ty.bits()));
            }
            (UnOp::TrailingZeros, Scalar::Int(ty)) => {
                // A one past the bits of the type ends the count of zero there.
                if ty.bits() < 64 {
                    self.mov_imm(Self::TEMP, 1 << ty.bits());
                    self.arith(BinaryOp::Orr, value, value, Self::TEMP);
                }
                let (rd, rn) = (value, value);
                self.push(Inst::Rbit { rd, rn });
                self.push(Inst::Clz { rd, rn });
            }
            (
                UnOp::Neg | UnOp::Sqrt | UnOp::Floor | UnOp::Ceil | UnOp::Trunc,
                Scalar::Float(ty),
            ) => {
                let op = match op {
                    UnOp::Sqrt => FloatUnaryOp::Sqrt,
                    UnOp::Floor => FloatUnaryOp::Floor,
                    UnOp::Ceil => FloatUnaryOp::Ceil,
                    UnOp::Trunc => FloatUnaryOp::Trunc,
                    _ => FloatUnaryOp::Neg,
                };
                let size = FloatSize::from(ty);
                let (rd, rn) = (FpReg::V0, value);
                self.push(Inst::FmovToFp { size, rd, rn });
                let rn = rd;
                self.push(Inst::FloatUnary { op, size, rd, rn });
                let rd = value;
                self.push(Inst::FmovFromFp { size, rd, rn });
            }
            _ => {
                unreachable!("{op:?} takes no {scalar:?}")
            }
        }
    }

    fn mul_add(&mut self, ty: FloatType) {
        let size = FloatSize::from(ty);
        let (rn, rm, ra) = (FpReg::V0, FpReg::V1, FpReg::V2);
        for (rd, rn) in [(rn, Self::LHS), (rm, Self::RHS), (ra, Self::FROM)] {
            self.push(Inst::FmovToFp { size, rd, rn });
        }
        let rd = rn;
        self.push(Inst::Fmadd {
            size,
            rd,
            rn,
            rm,
            ra,
        });
        self.push(Inst::FmovFromFp {
            size,
            rd: Self::LHS,
            rn: rd,
        });
    }

    fn extend(&mut self, ty: IntType, reg: Reg) {
        self.push(Inst::extend(Extension::from(ty), reg, reg, ty.bits()));
    }

    fn fits(&mut self, from: NumberType, to: ConvertTy, unfit: Label) {
        let (value, temp) = (Self::LHS, Self::TEMP);
        let ConvertTy::Number(to) = to else {
            // Past the last character, as a number below zero is too when read unsigned.
            self.mov_imm(temp, u64::from(char::MAX));
            self.push(Inst::cmp(value, temp));
            self.branch_if(Cond::Hi, unfit);
            // The surrogates: 0x800 numbers from 0xD800.
            self.offset(ImmOp::Sub, temp, value, 0xD800);
            self.push(Inst::cmp_imm(temp, 0x800));
            self.branch_if(Cond::Lo, unfit);
            return;
        };
        match (from, to) {
            (NumberType::Int(from), NumberType::Int(to)) => {
                let is_wide_unsigned =
                    from.bits() == 64 && from.signedness() == Signedness::Unsigned;
                if is_wide_unsigned && to.signedness() == Signedness::Signed {
                    // Past `i64`, which `to` extends like `from` alone below it.
                    self.push(Inst::cmp_imm(value, 0));
                    self.branch_if(Cond::Lt, unfit);
                }
                if to.bits() < 64 {
                    let extension = Extension::from(to);
                    self.push(Inst::extend(extension, temp, value, to.bits()));
                    self.push(Inst::cmp(temp, value));
                    self.branch_if(Cond::Ne, unfit);
                } else if from.signedness() == Signedness::Signed {
                    // To `u64`: below zero.
                    self.push(Inst::cmp_imm(value, 0));
                    self.branch_if(Cond::Lt, unfit);
                }
            }
            (NumberType::Float(from), NumberType::Int(to)) => {
                let size = FloatSize::from(from);
                let (number, bound) = (FpReg::V0, FpReg::V1);
                self.push(Inst::FmovToFp {
                    size,
                    rd: number,
                    rn: value,
                });
                // A NaN is unordered with itself.
                self.push(Inst::Fcmp {
                    size,
                    rn: number,
                    rm: number,
                });
                self.branch_if(Cond::Vs, unfit);
                let bounds = FloatBounds::new(from, to);
                let below = match bounds.least {
                    Least::Included(_) => Cond::Mi,
                    Least::Excluded(_) => Cond::Ls,
                };
                let (Least::Included(least) | Least::Excluded(least)) = bounds.least;
                for (bits, cond) in [(bounds.end, Cond::Ge), (least, below)] {
                    self.mov_imm(temp, bits);
                    self.push(Inst::FmovToFp {
                        size,
                        rd: bound,
                        rn: temp,
                    });
                    self.push(Inst::Fcmp {
                        size,
                        rn: number,
                        rm: bound,
                    });
                    self.branch_if(cond, unfit);
                }
            }
            (NumberType::Float(_), NumberType::Float(_)) => {
                let bound = Self::RHS;
                self.arith(BinaryOp::Add, temp, value, value);
                self.mov_imm(bound, PAST_F32.start);
                self.sub(temp, bound);
                self.mov_imm(bound, PAST_F32.end - PAST_F32.start);
                self.push(Inst::cmp(temp, bound));
                self.branch_if(Cond::Lo, unfit);
            }
            (NumberType::Int(_), NumberType::Float(_)) => {
                unreachable!("every integer is a float's")
            }
        }
    }

    fn int_to_float(&mut self, from: IntType, to: FloatType) {
        self.push(Inst::IntToFloat {
            extension: Extension::from(from),
            size: FloatSize::from(to),
            rd: FpReg::V0,
            rn: Self::LHS,
        });
        self.float_from_result(to);
    }

    fn float_to_int(&mut self, from: FloatType, to: IntType) {
        self.float_to_result(from);
        // The integer is held extended to 64 bits, as these give it.
        self.push(Inst::FloatToInt {
            extension: Extension::from(to),
            size: FloatSize::from(from),
            rd: Self::LHS,
            rn: FpReg::V0,
        });
    }

    fn float_to_float(&mut self, from: FloatType, to: FloatType) {
        self.float_to_result(from);
        self.push(Inst::Fcvt {
            to: FloatSize::from(to),
            rd: FpReg::V0,
            rn: FpReg::V0,
        });
        self.float_from_result(to);
    }

    fn float_from_argument(&mut self, nth: u8, ty: FloatType) {
        self.push(Inst::FmovFromFp {
            size: FloatSize::from(ty),
            rd: Self::LHS,
            rn: FpReg::v(nth),
        });
    }

    fn float_to_argument(&mut self, nth: u8, ty: FloatType) {
        self.push(Inst::FmovToFp {
            size: FloatSize::from(ty),
            rd: FpReg::v(nth),
            rn: Self::LHS,
        });
    }

    /// In `v0`, as the first argument is.
    fn float_from_result(&mut self, ty: FloatType) {
        self.float_from_argument(0, ty);
    }

    fn float_to_result(&mut self, ty: FloatType) {
        self.float_to_argument(0, ty);
    }

    fn call(&mut self, target: SymbolRef) {
        self.push_linked(Inst::Bl { offset: 0 }, RelocationKind::Call26, target);
    }

    /// `x16` is lost, as to a linker's own code for such a call.
    fn call_import(&mut self, import: ImportId) {
        let address = Reg::X16;
        self.address_of(address, SymbolRef::Import(import));
        self.push(Inst::Load {
            kind: LoadKind::X,
            rt: address,
            base: address,
            offset: 0,
        });
        self.push(Inst::Blr { rn: address });
    }

    fn slot(&mut self, offset: u64) {
        let slot = Mem {
            base: Self::TABLE,
            offset,
        };
        self.load(Width::W, Extension::Sign, Self::TO, slot);
        self.arith(BinaryOp::Add, Self::TO, Self::TABLE, Self::TO);
    }

    fn call_slot(&mut self, offset: u64) {
        self.slot(offset);
        self.push(Inst::Blr { rn: Self::TO });
    }

    fn syscall(&mut self) {
        self.push(Inst::Svc);
    }

    /// The new thread shares every register with the one that started it but the stack pointer, which
    /// is at a multiple of 16, as at any time.
    fn run_thread(&mut self, run: SymbolRef) {
        let started = self.code.label();
        self.push(Inst::cmp_imm(Self::RESULTS[0], 0));
        self.branch_if(Cond::Ne, started);
        // No caller's frame is above it.
        self.mov_imm(Reg::FP, 0);
        self.push(Inst::Load {
            kind: LoadKind::X,
            rt: Reg::X0,
            base: Reg::SP,
            offset: 0,
        });
        self.call(run);
        linux::exit_thread(self);
        self.code.bind(started);
    }

    fn atomic_load(&mut self) {
        self.push(Inst::Ldar {
            rt: Self::LHS,
            base: Self::TO,
        });
    }

    fn atomic_store(&mut self) {
        self.push(Inst::Stlr {
            rt: Self::LHS,
            base: Self::TO,
        });
    }

    fn atomic_swap(&mut self) {
        let base = Self::TO;
        self.push(Inst::Swpal {
            rs: Self::LHS,
            rt: Self::LHS,
            base,
        });
    }

    fn atomic_compare_swap(&mut self) {
        let base = Self::TO;
        self.push(Inst::Casal {
            rs: Self::LHS,
            rt: Self::RHS,
            base,
        });
    }

    fn write_start(&mut self, symbols: &mut Symbols, system: System, start: Start) {
        Runtime::new(self, symbols, system).start(start);
    }

    fn write_heap(&mut self, state: SymbolRef, runtime: SymbolRef, arg_count: u8) {
        for nth in (0..arg_count).rev() {
            self.push(Inst::mov(Reg::x(nth + 1), Reg::x(nth)));
        }
        self.address_of(Reg::X0, state);
        self.jump(runtime);
    }

    fn write_panic(&mut self, symbols: &mut Symbols, system: System, lock: Option<SymbolRef>) {
        Runtime::new(self, symbols, system).panic(lock);
    }

    fn write_thread_entry(&mut self, symbols: &mut Symbols, system: System, run: SymbolRef) {
        Runtime::new(self, symbols, system).thread_entry(run);
    }
}

impl Assembler {
    /// Goes to a function of the program, which returns to this one's caller.
    pub(super) fn jump(&mut self, target: SymbolRef) {
        self.push_linked(Inst::B { offset: 0 }, RelocationKind::Call26, target);
    }

    /// How far apart the stack's pages are touched as a frame grows: the smallest page an
    /// aarch64 kernel runs, so no step is over the pages that guard the stack's end.
    const PROBE_STEP: u32 = 4096;
    /// The most bytes of a struct copied by an instruction for each 8 of them; a longer one
    /// is copied by a loop.
    const COPY_UNROLLED_MAX: u64 = 64;
    /// An offset past an instruction's reach, and what an operation needs on its way.
    const TEMP: Reg = Reg::X11;
    /// The distance between two values.
    const STRIDE: Reg = Reg::X14;

    /// Moves the stack pointer down by `size`, and writes to every page on the way
    /// where that is more than one: the write that leaves the stack is in the pages that
    /// guard its end, and ends the program, where a step over them would write to another
    /// mapping.
    fn grow(&mut self, size: u32) {
        if size == 0 {
            return;
        }
        if size + Frame::RECORD_SIZE <= Self::PROBE_STEP {
            // The two registers saved are a write at the top of this page's worth.
            self.offset(ImmOp::Sub, Reg::SP, Reg::SP, size);
            return;
        }
        let touch = Inst::Store {
            width: Width::X,
            rt: Reg::ZR,
            base: Reg::SP,
            offset: 0,
        };
        let (steps, rest) = (size / Self::PROBE_STEP, size % Self::PROBE_STEP);
        if steps > 0 {
            let counter = Self::TO;
            self.mov_imm(counter, u64::from(steps));
            let step = self.code.label();
            self.code.bind(step);
            self.offset(ImmOp::Sub, Reg::SP, Reg::SP, Self::PROBE_STEP);
            self.push(touch);
            self.push(Inst::Imm {
                op: ImmOp::Subs,
                rd: counter,
                rn: counter,
                imm: 1,
            });
            self.branch_if(Cond::Ne, step);
        }
        if rest > 0 {
            self.offset(ImmOp::Sub, Reg::SP, Reg::SP, rest);
            self.push(touch);
        }
    }

    /// The offset of an address where a load or a store of `width` takes it as it is.
    fn scaled(mem: Mem<Reg>, width: Width) -> Option<u32> {
        let offset = u32::try_from(mem.offset).ok();
        offset.filter(|&offset| Inst::is_scaled(offset, width))
    }

    /// Branches to the code that panics where a condition holds.
    fn check(&mut self, cond: Cond, kind: PanicKind, site: &mut Site<'_>) {
        let label = site.label(&mut self.code, kind);
        self.branch_if(cond, label);
    }

    /// Panics unless `x9` is a value of an integer type narrower than a register: unless
    /// extending its low bits as the type says gives it back.
    fn check_fits(&mut self, ty: IntType, site: &mut Site<'_>) {
        let (value, extended) = (Self::LHS, Self::TEMP);
        self.push(Inst::extend(
            Extension::from(ty),
            extended,
            value,
            ty.bits(),
        ));
        self.push(Inst::cmp(extended, value));
        self.check(Cond::Ne, PanicKind::Overflow, site);
    }

    /// What an integer type's sign picks.
    fn by_sign<T>(ty: IntType, signed: T, unsigned: T) -> T {
        match ty.signedness() {
            Signedness::Signed => signed,
            Signedness::Unsigned => unsigned,
        }
    }

    /// An integer is held extended to 64 bits as its type says, so an operation on 64 bits
    /// gives the exact result of a narrower type, which is then held to the type's range.
    fn binary_int(&mut self, op: BinOp, ty: IntType, mut site: Site<'_>) {
        let (lhs, rhs, temp) = (Self::LHS, Self::RHS, Self::TEMP);
        let is_signed = ty.signedness() == Signedness::Signed;
        let is_full = ty.bits() == 64;
        let signed = |signed: Cond, unsigned: Cond| Self::by_sign(ty, signed, unsigned);
        match op {
            BinOp::Add | BinOp::Sub if is_full => {
                // The flags say whether 64 bits held the result: the overflow of a signed
                // one, the carry of an unsigned sum and the borrow of an unsigned difference.
                let (op, carry) = match op {
                    BinOp::Add => (BinaryOp::Adds, Cond::Hs),
                    _ => (BinaryOp::Subs, Cond::Lo),
                };
                self.arith(op, lhs, lhs, rhs);
                self.check(signed(Cond::Vs, carry), PanicKind::Overflow, &mut site);
            }
            BinOp::Add | BinOp::Sub => {
                let op = match op {
                    BinOp::Add => BinaryOp::Add,
                    _ => BinaryOp::Sub,
                };
                self.arith(op, lhs, lhs, rhs);
                self.check_fits(ty, &mut site);
            }
            BinOp::Mul => {
                // The product has 128 bits: the high half must be what extends the low one.
                self.push(Inst::MulAdd {
                    op: MulAddOp::Madd,
                    rd: temp,
                    rn: lhs,
                    rm: rhs,
                    ra: Reg::ZR,
                });
                if is_signed {
                    self.arith(BinaryOp::Smulh, rhs, lhs, rhs);
                    self.push(Inst::sign_of(lhs, temp));
                    self.push(Inst::cmp(rhs, lhs));
                } else {
                    self.arith(BinaryOp::Umulh, rhs, lhs, rhs);
                    self.push(Inst::cmp_imm(rhs, 0));
                }
                self.check(Cond::Ne, PanicKind::Overflow, &mut site);
                self.push(Inst::mov(lhs, temp));
                if !is_full {
                    self.check_fits(ty, &mut site);
                }
            }
            BinOp::Div | BinOp::Rem => {
                self.push(Inst::cmp_imm(rhs, 0));
                self.check(Cond::Eq, PanicKind::DivisionByZero, &mut site);
                let divide = Self::by_sign(ty, BinaryOp::Sdiv, BinaryOp::Udiv);
                if op == BinOp::Rem {
                    // The least value by -1 gives a quotient that wraps or is too wide, and
                    // the remainder 0 from either.
                    self.arith(divide, temp, lhs, rhs);
                    self.push(Inst::MulAdd {
                        op: MulAddOp::Msub,
                        rd: lhs,
                        rn: temp,
                        rm: rhs,
                        ra: lhs,
                    });
                } else if is_signed && is_full {
                    // The least value by -1 is the one quotient 64 bits do not hold:
                    // `rhs + 1` is zero, and then `lhs - 1` overflows.
                    self.push(Inst::Imm {
                        op: ImmOp::Adds,
                        rd: Reg::ZR,
                        rn: rhs,
                        imm: 1,
                    });
                    self.push(Inst::Ccmp {
                        rn: lhs,
                        imm: 1,
                        nzcv: 0,
                        cond: Cond::Eq,
                    });
                    self.check(Cond::Vs, PanicKind::Overflow, &mut site);
                    self.arith(divide, lhs, lhs, rhs);
                } else {
                    self.arith(divide, lhs, lhs, rhs);
                    if is_signed {
                        self.check_fits(ty, &mut site);
                    }
                }
            }
            BinOp::Shl | BinOp::Shr => {
                // A count below zero is, read without its sign, past every width.
                self.push(Inst::cmp_imm(rhs, u32::from(ty.bits())));
                self.check(Cond::Hs, PanicKind::Overflow, &mut site);
                if op == BinOp::Shl {
                    self.arith(BinaryOp::Lsl, lhs, lhs, rhs);
                    if !is_full {
                        // The bits shifted out of the type are dropped.
                        let extension = Extension::from(ty);
                        self.push(Inst::extend(extension, lhs, lhs, ty.bits()));
                    }
                } else {
                    let shift = Self::by_sign(ty, BinaryOp::Asr, BinaryOp::Lsr);
                    self.arith(shift, lhs, lhs, rhs);
                }
            }
            BinOp::AddWrapping | BinOp::SubWrapping | BinOp::MulWrapping => {
                // The low 64 bits of the result are the 64 bits' own, then the type's.
                match op {
                    BinOp::AddWrapping => self.arith(BinaryOp::Add, lhs, lhs, rhs),
                    BinOp::SubWrapping => self.arith(BinaryOp::Sub, lhs, lhs, rhs),
                    _ => self.push(Inst::MulAdd {
                        op: MulAddOp::Madd,
                        rd: lhs,
                        rn: lhs,
                        rm: rhs,
                        ra: Reg::ZR,
                    }),
                }
                if !is_full {
                    let extension = Extension::from(ty);
                    self.push(Inst::extend(extension, lhs, lhs, ty.bits()));
                }
            }
            BinOp::BitAnd | BinOp::BitXor | BinOp::BitOr => {
                let op = match op {
                    BinOp::BitAnd => BinaryOp::And,
                    BinOp::BitXor => BinaryOp::Eor,
                    _ => BinaryOp::Orr,
                };
                self.arith(op, lhs, lhs, rhs);
            }
            BinOp::Eq | BinOp::Ne | BinOp::Lt | BinOp::Le | BinOp::Gt | BinOp::Ge => {
                let cond = match op {
                    BinOp::Eq => Cond::Eq,
                    BinOp::Ne => Cond::Ne,
                    BinOp::Lt => signed(Cond::Lt, Cond::Lo),
                    BinOp::Le => signed(Cond::Le, Cond::Ls),
                    BinOp::Gt => signed(Cond::Gt, Cond::Hi),
                    _ => signed(Cond::Ge, Cond::Hs),
                };
                self.push(Inst::cmp(lhs, rhs));
                self.push(Inst::Cset { rd: lhs, cond });
            }
        }
    }

    /// A float is held as its bits, and computed with in `v0` and `v1`.
    fn binary_float(&mut self, op: BinOp, ty: FloatType) {
        let size = FloatSize::from(ty);
        let (rd, rn, rm) = (FpReg::V0, FpReg::V0, FpReg::V1);
        for (fp, gp) in [(rn, Self::LHS), (rm, Self::RHS)] {
            self.push(Inst::FmovToFp {
                size,
                rd: fp,
                rn: gp,
            });
        }
        let op = match op {
            BinOp::Add => FloatOp::Add,
            BinOp::Sub => FloatOp::Sub,
            BinOp::Mul => FloatOp::Mul,
            BinOp::Div => FloatOp::Div,
            BinOp::Eq | BinOp::Ne | BinOp::Lt | BinOp::Le | BinOp::Gt | BinOp::Ge => {
                // The conditions that are false of a comparison with a NaN, but `!=`.
                let cond = match op {
                    BinOp::Eq => Cond::Eq,
                    BinOp::Ne => Cond::Ne,
                    BinOp::Lt => Cond::Mi,
                    BinOp::Le => Cond::Ls,
                    BinOp::Gt => Cond::Gt,
                    _ => Cond::Ge,
                };
                self.push(Inst::Fcmp { size, rn, rm });
                self.push(Inst::Cset {
                    rd: Self::LHS,
                    cond,
                });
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
            rd,
            rn,
            rm,
        });
        self.push(Inst::FmovFromFp {
            size,
            rd: Self::LHS,
            rn: rd,
        });
    }
}
