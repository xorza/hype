/// Why text cannot be a [`SourceFile`](crate::source_file::SourceFile).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SourceError {
    /// An offset into a file is 32 bits, so a file holds less than 4 GiB.
    TooLarge { bytes: u64 },
}
