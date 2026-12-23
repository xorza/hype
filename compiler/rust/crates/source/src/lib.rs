//! Source text and positions in it, and the [`Diagnostic`] a stage's error becomes for a reader.
//! Nothing here opens a file: the driver reads each one and hands over its text.

#![no_std]

extern crate alloc;
#[cfg(test)]
extern crate std;

mod diagnostic;
mod error;
pub mod hidden_char;
mod source_file;
mod span;
mod width;

pub use crate::diagnostic::{Diagnostic, Note, Place, Severity};
pub use crate::error::SourceError;
pub use crate::source_file::{FileId, LineCol, Position, SourceFile};
pub use crate::span::{Location, Span};
pub use crate::width::Width;
