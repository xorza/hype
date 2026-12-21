use alloc::vec::Vec;

use hyperion_collections::index;
use hyperion_link::{ImportId, RelocationKind, SymbolRef};

use crate::aarch64::inst::{BinaryOp, Cond, ImmOp, Inst, LoadKind};
use crate::aarch64::reg::Reg;

/// The code of one function as it is written: its bytes, the places in it a branch aims at,
/// and the places that wait for an address of the program. Cleared and filled again for the
/// next function, so a function costs no allocation once one as large was written.
#[derive(Debug, Default)]
pub(crate) struct Assembler {
    code: Vec<u8>,
    /// Where each label is, in bytes from the function's start, once it is bound.
    labels: Vec<Option<u32>>,
    branches: Vec<Branch>,
    links: Vec<Link>,
}

/// A place in a function a branch aims at, bound to it before the function ends.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Label(u32);

/// A branch written before its label's place is known.
#[derive(Debug, Clone, Copy)]
struct Branch {
    /// Where the instruction is, in bytes.
    at: u32,
    /// `None` is a `b`.
    cond: Option<Cond>,
    to: Label,
}

/// An instruction that holds an address of the program, which the linker fills in.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Link {
    /// Where the instruction is, in bytes from the function's start.
    pub(crate) at: u32,
    pub(crate) kind: RelocationKind,
    pub(crate) target: SymbolRef,
}

/// A function whose branches do not reach: more than 1 MiB of code.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct TooLarge;

impl Assembler {
    pub(crate) fn clear(&mut self) {
        self.code.clear();
        self.labels.clear();
        self.branches.clear();
        self.links.clear();
    }

    /// The bytes written so far.
    pub(crate) fn code(&self) -> &[u8] {
        &self.code
    }

    pub(crate) fn links(&self) -> &[Link] {
        &self.links
    }

    fn here(&self) -> u32 {
        index::from_usize(self.code.len())
    }

    pub(crate) fn push(&mut self, inst: Inst) {
        self.code.extend_from_slice(&inst.encode());
    }

    /// A label with no place yet.
    pub(crate) fn label(&mut self) -> Label {
        let label = Label(index::from_usize(self.labels.len()));
        self.labels.push(None);
        label
    }

    /// The label is the next instruction written.
    pub(crate) fn bind(&mut self, label: Label) {
        let here = self.here();
        let place = &mut self.labels[index::to_usize(label.0)];
        assert!(place.is_none(), "a label has one place");
        *place = Some(here);
    }

    /// `b` to a label.
    pub(crate) fn branch(&mut self, to: Label) {
        self.branch_at(None, to);
    }

    /// `b.cond` to a label.
    pub(crate) fn branch_if(&mut self, cond: Cond, to: Label) {
        self.branch_at(Some(cond), to);
    }

    fn branch_at(&mut self, cond: Option<Cond>, to: Label) {
        let at = self.here();
        self.branches.push(Branch { at, cond, to });
        // The instruction is written by `finish`, when every label has its place.
        self.code.extend_from_slice(&[0; 4]);
    }

    /// `bl` to a function of the program.
    pub(crate) fn call(&mut self, target: SymbolRef) {
        self.link(RelocationKind::Call26, target);
        self.push(Inst::Bl { offset: 0 });
    }

    /// `b` to a function of the program, which returns to this one's caller or not at all.
    pub(crate) fn jump(&mut self, target: SymbolRef) {
        self.link(RelocationKind::Call26, target);
        self.push(Inst::B { offset: 0 });
    }

    /// A call of a function of the system's library, through the eight bytes the loader
    /// wrote its address to. `x16` is lost, as to a linker's own code for such a call.
    pub(crate) fn call_import(&mut self, import: ImportId) {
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

    /// `rd` is the address of something of the program: `adrp` and `add`.
    pub(crate) fn address_of(&mut self, rd: Reg, target: SymbolRef) {
        self.link(RelocationKind::AdrPage21, target);
        self.push(Inst::Adrp { rd });
        self.link(RelocationKind::AddLo12, target);
        self.push(Inst::Imm {
            op: ImmOp::Add,
            rd,
            rn: rd,
            imm: 0,
        });
    }

    fn link(&mut self, kind: RelocationKind, target: SymbolRef) {
        let at = self.here();
        self.links.push(Link { at, kind, target });
    }

    /// `rd` is a number: `movz` of its lowest 16-bit word that is not zero, and a `movk` for
    /// each other one.
    pub(crate) fn mov_imm(&mut self, rd: Reg, value: u64) {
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
    pub(crate) fn binary(&mut self, op: BinaryOp, rd: Reg, rn: Reg, rm: Reg) {
        self.push(Inst::Binary { op, rd, rn, rm });
    }

    /// Writes every branch, now that every label has its place.
    pub(crate) fn finish(&mut self) -> Result<(), TooLarge> {
        for &Branch { at, cond, to } in &self.branches {
            let to = self.labels[index::to_usize(to.0)].expect("a label is bound");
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
            let at = index::to_usize(at);
            self.code[at..at + 4].copy_from_slice(&inst.encode());
        }
        Ok(())
    }
}

#[cfg(test)]
impl Assembler {
    /// The instructions written, each as its word.
    pub(crate) fn words(&self) -> Vec<u32> {
        let (words, rest) = self.code.as_chunks::<4>();
        assert_eq!(rest, [0_u8; 0]);
        words.iter().map(|&word| u32::from_le_bytes(word)).collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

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
        let (back, ahead) = (asm.label(), asm.label());
        asm.bind(back);
        asm.branch(ahead);
        asm.branch_if(Cond::Ne, back);
        asm.branch_if(Cond::Eq, ahead);
        asm.bind(ahead);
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
        let only = asm.label();
        asm.bind(only);
        asm.branch(only);
        assert_eq!(asm.finish(), Ok(()));
        assert_eq!(asm.words(), [word(Inst::B { offset: 0 })]);
    }

    /// A function of one conditional branch over `gap` instructions, ahead or back.
    fn conditional(gap: usize, is_ahead: bool) -> Result<(), TooLarge> {
        let mut asm = Assembler::default();
        let to = asm.label();
        if is_ahead {
            asm.branch_if(Cond::Eq, to);
        } else {
            asm.bind(to);
        }
        asm.code.resize(asm.code.len() + 4 * gap, 0);
        if is_ahead {
            asm.bind(to);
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
        use hyperion_link::{DatumId, FunctionId};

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
            asm.links(),
            [
                link(4, RelocationKind::Call26, function),
                link(8, RelocationKind::AdrPage21, datum),
                link(12, RelocationKind::AddLo12, datum),
                link(16, RelocationKind::Call26, function),
            ]
        );
    }
}
