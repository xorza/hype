use alloc::vec::Vec;

/// A program as the files its target runs and debugs it by.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Linked {
    pub executable: Vec<u8>,
    /// For Windows, whose debuggers read debug info from a file beside the executable, which
    /// states its name and an id the two share.
    pub pdb: Option<Vec<u8>>,
}
