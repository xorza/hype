use crate::x86_64::inst::Address;
use crate::x86_64::reg::Reg;

/// The bytes of one instruction: its prefixes, its opcode, the byte that names its operands,
/// and the numbers in it.
#[derive(Debug, Clone, Copy, Default)]
pub(crate) struct Encoding {
    bytes: [u8; Self::LEN_MAX],
    len: u8,
}

impl Encoding {
    /// The most bytes a processor takes as one instruction.
    const LEN_MAX: usize = 15;

    pub(crate) fn as_slice(&self) -> &[u8] {
        &self.bytes[..usize::from(self.len)]
    }

    pub(super) const fn byte(&mut self, byte: u8) {
        self.bytes[self.len as usize] = byte;
        self.len += 1;
    }

    pub(super) fn bytes(&mut self, bytes: &[u8]) {
        for &byte in bytes {
            self.byte(byte);
        }
    }

    /// The prefix that makes the operation one of 64 bits and holds the high bit of each
    /// register's number, `reg` in the middle field of the byte that names the operands and
    /// `rm` in its low one, where it is needed. `is_byte` is of an instruction that reads or
    /// writes the low byte of a register: without the prefix, the numbers from 4 on are the
    /// second bytes of the first four registers.
    pub(super) const fn rex(&mut self, is_wide: bool, reg: u8, rm: u8, is_byte: bool) {
        let high = ((is_wide as u8) << 3) | ((reg >> 3) << 2) | (rm >> 3);
        if high != 0 || (is_byte && (reg >= 4 || rm >= 4)) {
            self.byte(0x40 | high);
        }
    }

    /// An instruction of two registers, or of one and a number that tells the operation.
    pub(super) fn reg(&mut self, is_wide: bool, opcode: &[u8], reg: u8, rm: u8) {
        self.rex(is_wide, reg, rm, false);
        self.bytes(opcode);
        self.direct(reg, rm);
    }

    /// An instruction of a register and a place in memory.
    pub(super) fn mem(&mut self, is_wide: bool, opcode: &[u8], reg: u8, at: Address) {
        self.rex(is_wide, reg, at.base.number(), false);
        self.bytes(opcode);
        self.indirect(reg, at);
    }

    /// The byte that names two registers.
    pub(super) const fn direct(&mut self, reg: u8, rm: u8) {
        self.byte(0xc0 | ((reg & 7) << 3) | (rm & 7));
    }

    /// The bytes that name a register and a place in memory, its offset in as few as hold it.
    pub(super) fn indirect(&mut self, reg: u8, at: Address) {
        let Address { base, offset } = at;
        let low = base.number() & 7;
        let short = i8::try_from(offset);
        // With no offset, `rbp`'s number and `r13`'s would name no base at all.
        let mode = match short {
            Ok(0) if low != Reg::RBP.number() => 0,
            Ok(_) => 1,
            Err(_) => 2,
        };
        self.byte((mode << 6) | ((reg & 7) << 3) | low);
        // `rsp`'s number and `r12`'s say that a byte follows: a base with no index.
        if low == Reg::RSP.number() {
            self.byte(0x24);
        }
        match (mode, short) {
            (0, _) => {}
            (_, Ok(offset)) => self.bytes(&offset.to_le_bytes()),
            (_, Err(_)) => self.bytes(&offset.to_le_bytes()),
        }
    }
}
