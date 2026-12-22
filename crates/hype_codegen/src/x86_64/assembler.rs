use alloc::vec::Vec;

use hype_link::{RelocationKind, SymbolRef};

use crate::code::{Code, Label};
use crate::macro_assembler::TooLarge;
use crate::x86_64::inst::{BinaryOp, Cond, Inst};
use crate::x86_64::reg::Reg;

/// The instructions of one function, and the branches in them that wait for their labels.
#[derive(Debug, Default)]
pub(crate) struct Assembler {
    pub(super) code: Code,
    pub(super) branches: Vec<Branch>,
}

/// A branch written before its label's place is known.
#[derive(Debug, Clone, Copy)]
pub(super) struct Branch {
    /// Where its distance is, in bytes: the last four of the instruction.
    at: u32,
    to: Label,
}

impl Assembler {
    /// The bytes of a distance, which end its instruction.
    const DISTANCE_LEN: u32 = 4;

    pub(crate) fn push(&mut self, inst: Inst) {
        self.code.push(inst.encode().as_slice());
    }

    /// Writes an instruction that ends with the distance to something of the program.
    pub(super) fn push_linked(&mut self, inst: Inst, target: SymbolRef) {
        self.push(inst);
        let at = self.code.here() - Self::DISTANCE_LEN;
        self.code.link(at, RelocationKind::Rel32, target);
    }

    /// `jmp` to a label.
    pub(super) fn jmp(&mut self, to: Label) {
        self.push_branch(Inst::Jmp { offset: 0 }, to);
    }

    /// `jcc` to a label.
    pub(crate) fn branch_if(&mut self, cond: Cond, to: Label) {
        self.push_branch(Inst::Jcc { cond, offset: 0 }, to);
    }

    fn push_branch(&mut self, inst: Inst, to: Label) {
        self.push(inst);
        let at = self.code.here() - Self::DISTANCE_LEN;
        self.branches.push(Branch { at, to });
    }

    /// `rd = rd op rn`.
    pub(super) fn arith(&mut self, op: BinaryOp, rd: Reg, rn: Reg) {
        self.push(Inst::Binary { op, rd, rn });
    }

    /// `rd = rd op imm`.
    pub(super) fn arith_imm(&mut self, op: BinaryOp, rd: Reg, imm: i32) {
        self.push(Inst::Imm { op, rd, imm });
    }

    /// Writes every branch's distance, now that every label has its place.
    pub(super) fn write_branches(&mut self) -> Result<(), TooLarge> {
        for &Branch { at, to } in &self.branches {
            let to = i64::from(self.code.place(to));
            let distance = to - i64::from(at + Self::DISTANCE_LEN);
            let distance = i32::try_from(distance).map_err(|_| TooLarge)?;
            self.code.replace(at, &distance.to_le_bytes());
        }
        Ok(())
    }
}

/// The bytes of instructions, one after another.
#[cfg(test)]
pub(super) fn bytes(insts: &[Inst]) -> Vec<u8> {
    let mut bytes = Vec::new();
    for inst in insts {
        bytes.extend_from_slice(inst.encode().as_slice());
    }
    bytes
}

#[cfg(test)]
mod tests {
    use hype_link::FunctionId;

    use super::*;
    use crate::code::Link;

    #[test]
    fn a_branch_holds_the_distance_from_the_next_instruction() {
        let mut asm = Assembler::default();
        let (back, ahead) = (asm.code.label(), asm.code.label());
        asm.code.bind(back);
        asm.jmp(ahead);
        asm.branch_if(Cond::Ne, back);
        asm.branch_if(Cond::E, ahead);
        asm.push(Inst::Ret);
        asm.code.bind(ahead);
        assert_eq!(asm.write_branches(), Ok(()));
        // `jmp` has five bytes and a `jcc` six, so the `ret` is at 17 and `ahead` at 18: 13
        // past the first, and one past the third. The second ends at 11, so `back` is 11
        // before it.
        let expected = [
            Inst::Jmp { offset: 13 },
            Inst::Jcc {
                cond: Cond::Ne,
                offset: -11,
            },
            Inst::Jcc {
                cond: Cond::E,
                offset: 1,
            },
            Inst::Ret,
        ];
        assert_eq!(asm.code.bytes(), bytes(&expected));
    }

    #[test]
    fn what_the_linker_fills_in_ends_its_instruction() {
        let mut asm = Assembler::default();
        let target = SymbolRef::Function(FunctionId::new(3));
        asm.push(Inst::Ret);
        asm.push_linked(Inst::Call { offset: 0 }, target);
        asm.push_linked(Inst::LeaRip { rd: Reg::RAX }, target);
        // One byte, then five with the distance from the second, then seven with it from the
        // fourth.
        let link = |at| Link {
            at,
            kind: RelocationKind::Rel32,
            target,
        };
        assert_eq!(asm.code.links(), [link(2), link(9)]);
    }
}
