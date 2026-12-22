use hype_syntax::{IntType, Signedness};

/// What fills the bits above a value narrower than its register.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Extension {
    Zero,
    Sign,
}

impl From<IntType> for Extension {
    fn from(ty: IntType) -> Self {
        match ty.signedness() {
            Signedness::Signed => Self::Sign,
            Signedness::Unsigned => Self::Zero,
        }
    }
}
