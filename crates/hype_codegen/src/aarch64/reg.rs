/// A general-purpose register as an instruction names one: `x0` to `x30`, the stack pointer,
/// or the register that reads as zero. The last two share the number 31, and each place in
/// an instruction takes one of them alone, so they are told apart here and checked there.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Reg(u8);

/// A floating-point register, `v0` to `v31`, read as an `f32` or an `f64`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct FpReg(u8);

impl Reg {
    /// The first argument and the result.
    pub(crate) const X0: Self = Self(0);
    pub(crate) const X1: Self = Self(1);
    pub(crate) const X2: Self = Self(2);
    /// Where a caller passes the address of a result that is returned in memory, and the
    /// number of a system call.
    pub(crate) const X8: Self = Self(8);
    /// `x9` to `x15` are a function's own between two calls.
    pub(crate) const X9: Self = Self(9);
    pub(crate) const X10: Self = Self(10);
    pub(crate) const X11: Self = Self(11);
    pub(crate) const X12: Self = Self(12);
    pub(crate) const X13: Self = Self(13);
    pub(crate) const X14: Self = Self(14);
    /// `x16` and `x17` are a function's own too, and a linker's between a call and its
    /// function.
    pub(crate) const X16: Self = Self(16);
    pub(crate) const X17: Self = Self(17);
    /// `x19` to `x28` are kept by a call.
    pub(crate) const X19: Self = Self(19);
    pub(crate) const X20: Self = Self(20);
    /// The frame pointer, `x29`.
    pub(crate) const FP: Self = Self(29);
    /// The link register, `x30`: where a call returns to.
    pub(crate) const LR: Self = Self(30);
    pub(crate) const ZR: Self = Self(31);
    pub(crate) const SP: Self = Self(32);

    /// How many arguments are passed in registers of one kind, `x0` to `x7` or `v0` to `v7`.
    pub(crate) const ARGUMENT_COUNT: u8 = 8;

    /// `x0` to `x30`.
    pub(crate) const fn x(number: u8) -> Self {
        assert!(number <= 30, "x0 to x30");
        Self(number)
    }

    /// The number in a place where 31 is the register that reads as zero.
    pub(crate) fn or_zr(self) -> u32 {
        assert_ne!(self, Self::SP, "this place takes no stack pointer");
        u32::from(self.0)
    }

    /// The number in a place where 31 is the stack pointer.
    pub(crate) fn or_sp(self) -> u32 {
        assert_ne!(self, Self::ZR, "this place takes no zero register");
        u32::from(self.0.min(31))
    }
}

impl FpReg {
    pub(crate) const V0: Self = Self(0);
    pub(crate) const V1: Self = Self(1);

    /// `v0` to `v31`.
    pub(crate) const fn v(number: u8) -> Self {
        assert!(number <= 31, "v0 to v31");
        Self(number)
    }

    pub(crate) fn number(self) -> u32 {
        u32::from(self.0)
    }
}
