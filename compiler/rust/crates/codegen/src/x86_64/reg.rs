/// A general-purpose register, by the number an instruction names it with. Each has one part
/// in the code, stated beside it; a function of Hype keeps `rsp` and `rbp` alone.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Reg(u8);

/// A floating-point register, `xmm0` to `xmm15`, read as an `f32` or an `f64`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct FpReg(u8);

impl Reg {
    /// The result, which a product and a quotient are made in, and the first operand.
    pub(crate) const RAX: Self = Self(0);
    /// The fourth argument, and the count of a shift.
    pub(crate) const RCX: Self = Self(1);
    /// The third argument, and the high half of a product or a remainder.
    pub(crate) const RDX: Self = Self(2);
    pub(crate) const RBX: Self = Self(3);
    pub(crate) const RSP: Self = Self(4);
    pub(crate) const RBP: Self = Self(5);
    /// The second argument, then the first.
    pub(crate) const RSI: Self = Self(6);
    pub(crate) const RDI: Self = Self(7);
    pub(crate) const R8: Self = Self(8);
    pub(crate) const R9: Self = Self(9);
    pub(crate) const R10: Self = Self(10);
    pub(crate) const R11: Self = Self(11);
    pub(crate) const R12: Self = Self(12);
    pub(crate) const R13: Self = Self(13);
    pub(crate) const R14: Self = Self(14);
    pub(crate) const R15: Self = Self(15);

    pub(crate) const fn number(self) -> u8 {
        self.0
    }
}

impl FpReg {
    pub(crate) const XMM0: Self = Self(0);
    pub(crate) const XMM1: Self = Self(1);
    pub(crate) const XMM2: Self = Self(2);

    /// `xmm0` to `xmm15`.
    pub(crate) const fn xmm(number: u8) -> Self {
        assert!(number <= 15, "xmm0 to xmm15");
        Self(number)
    }

    pub(crate) const fn number(self) -> u8 {
        self.0
    }
}
