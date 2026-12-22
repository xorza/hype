//! Machine code and data to the bytes of an executable. An [`Object`] holds what a backend
//! made, with the places still to be filled with an address, and [`Object::link`] writes one
//! file format. Nothing here knows a `Mir` or a type, or writes a file.

#![no_std]

extern crate alloc;
#[cfg(test)]
extern crate std;

mod dwarf;
mod elf;
mod error;
mod file;
mod linked;
mod macho;
mod object;
mod pdb;
mod pe;
mod relocation;
mod row;
mod sha256;

pub use crate::error::LinkError;
pub use crate::linked::Linked;
pub use crate::object::{
    Datum, DatumId, DatumKind, Function, FunctionId, Import, ImportId, Object,
};
pub use crate::relocation::{DataRelocation, Relocation, RelocationKind, SymbolRef};
pub use crate::row::{Row, Source, SourceId, SourcePlace};
