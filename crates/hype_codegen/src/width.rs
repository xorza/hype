/// How many bytes of memory a load reads or a store writes: 1, 2, 4 or 8.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Width {
    B,
    H,
    W,
    X,
}

impl Width {
    /// The width of a value stored in `size` bytes.
    pub(crate) fn of(size: u64) -> Self {
        match size {
            1 => Self::B,
            2 => Self::H,
            4 => Self::W,
            8 => Self::X,
            _ => unreachable!("a register holds 1, 2, 4 or 8 bytes, not {size}"),
        }
    }

    pub(crate) const fn bytes(self) -> u32 {
        match self {
            Self::B => 1,
            Self::H => 2,
            Self::W => 4,
            Self::X => 8,
        }
    }
}
