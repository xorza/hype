use alloc::vec::Vec;

use hype_link::{RelocationKind, SymbolRef};

use crate::aarch64::inst::{BinaryOp, Cond, ImmOp, Inst};
use crate::aarch64::reg::Reg;
use crate::code::{Code, Label};
use crate::macro_assembler::TooLarge;

/// The instructions of one function, and the branches in them that wait for their labels.
#[derive(Debug, Default)]
pub(crate) struct Assembler {
    pub(super) code: Code,
    pub(super) branches: Vec<Branch>,
}

/// A branch written before its label's place is known.
#[derive(Debug, Clone, Copy)]
pub(super) struct Branch {
    /// Where the instruction is, in bytes.
    at: u32,
    /// `None` is a `b`.
    cond: Option<Cond>,
    to: Label,
}

impl Assembler {
    pub(crate) fn push(&mut self, inst: Inst) {
        self.code.push(&inst.encode());
    }

    /// Writes an instruction that holds an address of the program.
    pub(super) fn push_linked(&mut self, inst: Inst, kind: RelocationKind, target: SymbolRef) {
        self.code.link(self.code.here(), kind, target);
        self.push(inst);
    }

    /// `b.cond` to a label.
    pub(crate) fn branch_if(&mut self, cond: Cond, to: Label) {
        self.branch_at(Some(cond), to);
    }

    /// A `b`, or a `b.cond`, to a label.
    pub(super) fn branch_at(&mut self, cond: Option<Cond>, to: Label) {
        let at = self.code.here();
        self.branches.push(Branch { at, cond, to });
        // The instruction is written by `finish`, when every label has its place.
        self.code.push(&[0; 4]);
    }

    /// `rd = rn + offset` or `rd = rn - offset`, for an offset below 2^24: one instruction
    /// for each half of it that is not zero, and a `mov` for none.
    pub(crate) fn offset(&mut self, op: ImmOp, rd: Reg, rn: Reg, offset: u32) {
        assert!(
            matches!(op, ImmOp::Add | ImmOp::Sub),
            "the flags are of one half"
        );
        assert!(offset < Inst::IMM_END, "an offset is inside a frame");
        let (low, high) = (offset & 0xfff, offset & !0xfff);
        let mut rn = rn;
        if high != 0 {
            let imm = high;
            self.push(Inst::Imm { op, rd, rn, imm });
            rn = rd;
        }
        if low != 0 || high == 0 {
            let imm = low;
            self.push(Inst::Imm { op, rd, rn, imm });
        }
    }

    /// `rd = rn op rm`.
    pub(crate) fn arith(&mut self, op: BinaryOp, rd: Reg, rn: Reg, rm: Reg) {
        self.push(Inst::Binary { op, rd, rn, rm });
    }

    /// Writes every branch, now that every label has its place.
    pub(super) fn write_branches(&mut self) -> Result<(), TooLarge> {
        for &Branch { at, cond, to } in &self.branches {
            let to = self.code.place(to);
            // Both are in one function's code, which is below 2^32 bytes.
            let distance = (i64::from(to) - i64::from(at)) / 4;
            let reach = match cond {
                Some(_) => Inst::COND_REACH,
                None => Inst::BRANCH_REACH,
            };
            let Some(offset) = i32::try_from(distance)
                .ok()
                .filter(|offset| (-reach..reach).contains(offset))
            else {
                return Err(TooLarge);
            };
            let inst = match cond {
                Some(cond) => Inst::BCond { cond, offset },
                None => Inst::B { offset },
            };
            self.code.replace(at, &inst.encode());
        }
        Ok(())
    }
}

#[cfg(test)]
impl Assembler {
    /// The instructions written, each as its word.
    pub(crate) fn words(&self) -> Vec<u32> {
        let (words, rest) = self.code.bytes().as_chunks::<4>();
        assert_eq!(rest, [0_u8; 0]);
        words.iter().map(|&word| u32::from_le_bytes(word)).collect()
    }
}

#[cfg(test)]
mod tests {
    use alloc::vec;

    use super::*;
    use crate::code::Link;
    use crate::macro_assembler::MacroAssembler;

    fn word(inst: Inst) -> u32 {
        u32::from_le_bytes(inst.encode())
    }

    #[test]
    fn a_number_takes_an_instruction_for_each_word_that_is_not_zero() {
        let rd = Reg::X9;
        let movz = |imm, word| Inst::MovZ { rd, imm, word };
        let movk = |imm, word| Inst::MovK { rd, imm, word };
        let cases: [(u64, &[Inst]); 6] = [
            (0, &[movz(0, 0)]),
            (0xffff, &[movz(0xffff, 0)]),
            (0x1_0000, &[movz(1, 1)]),
            (0x8000_0000_0000_0000, &[movz(0x8000, 3)]),
            (0x1234_0000_5678, &[movz(0x5678, 0), movk(0x1234, 2)]),
            (
                u64::MAX,
                &[
                    movz(0xffff, 0),
                    movk(0xffff, 1),
                    movk(0xffff, 2),
                    movk(0xffff, 3),
                ],
            ),
        ];
        for (value, insts) in cases {
            let mut asm = Assembler::default();
            asm.mov_imm(rd, value);
            let expected: Vec<u32> = insts.iter().map(|&inst| word(inst)).collect();
            assert_eq!(asm.words(), expected, "{value:#x}");
        }
    }

    #[test]
    fn an_offset_takes_an_instruction_for_each_half() {
        let (op, rd, rn) = (ImmOp::Add, Reg::X16, Reg::SP);
        let imm = |rn, imm| Inst::Imm { op, rd, rn, imm };
        let cases: [(u32, &[Inst]); 6] = [
            (0, &[imm(rn, 0)]),
            (4095, &[imm(rn, 4095)]),
            (4096, &[imm(rn, 4096)]),
            (4097, &[imm(rn, 4096), imm(rd, 1)]),
            (0xff_f000, &[imm(rn, 0xff_f000)]),
            (0xff_ffff, &[imm(rn, 0xff_f000), imm(rd, 0xfff)]),
        ];
        for (offset, insts) in cases {
            let mut asm = Assembler::default();
            asm.offset(op, rd, rn, offset);
            let expected: Vec<u32> = insts.iter().map(|&inst| word(inst)).collect();
            assert_eq!(asm.words(), expected, "{offset:#x}");
        }
    }

    #[test]
    fn a_branch_is_written_when_its_label_has_a_place() {
        let mut asm = Assembler::default();
        let (back, ahead) = (asm.code.label(), asm.code.label());
        asm.code.bind(back);
        asm.branch(ahead);
        asm.branch_if(Cond::Ne, back);
        asm.branch_if(Cond::Eq, ahead);
        asm.code.bind(ahead);
        asm.push(Inst::Ret);
        assert_eq!(asm.finish(), Ok(()));
        let expected = [
            Inst::B { offset: 3 },
            Inst::BCond {
                cond: Cond::Ne,
                offset: -1,
            },
            Inst::BCond {
                cond: Cond::Eq,
                offset: 1,
            },
            Inst::Ret,
        ];
        assert_eq!(asm.words(), expected.map(word));

        // Cleared, it is as new: the labels count from the start again.
        asm.clear();
        let only = asm.code.label();
        asm.code.bind(only);
        asm.branch(only);
        assert_eq!(asm.finish(), Ok(()));
        assert_eq!(asm.words(), [word(Inst::B { offset: 0 })]);
    }

    /// A function of one conditional branch over `gap` instructions, ahead or back.
    fn conditional(gap: usize, is_ahead: bool) -> Result<(), TooLarge> {
        let mut asm = Assembler::default();
        let to = asm.code.label();
        if is_ahead {
            asm.branch_if(Cond::Eq, to);
        } else {
            asm.code.bind(to);
        }
        asm.code.push(&vec![0; 4 * gap]);
        if is_ahead {
            asm.code.bind(to);
        } else {
            asm.branch_if(Cond::Eq, to);
        }
        asm.finish()
    }

    #[test]
    fn a_conditional_branch_reaches_1_mib_each_way() {
        // 19 bits with a sign: 2^18 - 1 instructions ahead, with the branch itself one of
        // them, and 2^18 back.
        assert_eq!(conditional((1 << 18) - 2, true), Ok(()));
        assert_eq!(conditional((1 << 18) - 1, true), Err(TooLarge));
        assert_eq!(conditional(1 << 18, false), Ok(()));
        assert_eq!(conditional((1 << 18) + 1, false), Err(TooLarge));
    }

    #[test]
    fn an_address_of_the_program_waits_for_the_linker() {
        use hype_link::{DatumId, FunctionId};

        let mut asm = Assembler::default();
        let function = SymbolRef::Function(FunctionId::new(3));
        let datum = SymbolRef::Datum(DatumId::new(5));
        asm.push(Inst::Ret);
        asm.call(function);
        asm.address_of(Reg::X0, datum);
        asm.jump(function);
        let add = Inst::Imm {
            op: ImmOp::Add,
            rd: Reg::X0,
            rn: Reg::X0,
            imm: 0,
        };
        let expected = [
            Inst::Ret,
            Inst::Bl { offset: 0 },
            Inst::Adrp { rd: Reg::X0 },
            add,
            Inst::B { offset: 0 },
        ];
        assert_eq!(asm.words(), expected.map(word));
        let link = |at, kind, target| Link { at, kind, target };
        assert_eq!(
            asm.code.links(),
            [
                link(4, RelocationKind::Call26, function),
                link(8, RelocationKind::AdrPage21, datum),
                link(12, RelocationKind::AddLo12, datum),
                link(16, RelocationKind::Call26, function),
            ]
        );
    }
}
