//! The program being compiled. `Program` owns every file, tree and table of it, and each
//! cross-reference is an id into one of its tables.

#![no_std]

extern crate alloc;
#[cfg(test)]
extern crate std;

mod error;
mod manifest;
mod module;
mod package;
mod program;
mod reported;

pub use crate::error::{ManifestError, ManifestValue, SemaError};
pub use crate::manifest::{Manifest, UnsafeCode};
pub use crate::module::{Module, ModuleId};
pub use crate::package::{Package, PackageId, PathId, Symbol};
pub use crate::program::Program;
pub use crate::reported::Reported;
