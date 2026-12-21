use alloc::string::String;
use alloc::vec::Vec;
use core::ops::Range;

use hyperion_collections::{Id, Table, index};

use crate::elf;
use crate::error::LinkError;
use crate::relocation::Relocation;
use crate::target::{Arch, Os, Target};

pub type FunctionId = Id<Function>;
pub type DatumId = Id<Datum>;

/// What a backend made of a program: all its code in one buffer and all its data in another,
/// a function or a datum a run of one, and the places the linker fills with an address.
#[derive(Debug, Default)]
pub struct Object {
    pub(crate) code: Vec<u8>,
    /// The first is where the program starts.
    pub(crate) functions: Table<Function>,
    pub(crate) data: Vec<u8>,
    pub(crate) datums: Table<Datum>,
    pub(crate) relocations: Vec<Relocation>,
    /// The names of the functions, one after another.
    pub(crate) names: String,
}

/// A run of an object's code, which a symbol of the executable names.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Function {
    pub(crate) code: Range<u32>,
    pub(crate) name: Range<u32>,
}

/// A run of an object's data.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Datum {
    pub(crate) bytes: Range<u32>,
    pub(crate) align: u32,
    pub(crate) kind: DatumKind,
}

/// Whether the loader maps a datum so the program can write to it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DatumKind {
    ReadOnly,
    Writable,
}

impl Object {
    /// The largest alignment of a datum: a segment's, which the smallest is laid out to.
    pub const ALIGN_MAX: u32 = elf::SEGMENT_ALIGN;

    /// Adds a function after the others; the first added is where the program starts. A
    /// relocation may name one before it is added, by the id it will have: they count from 0
    /// in the order added.
    pub fn add_function(&mut self, name: &str, code: &[u8]) -> FunctionId {
        let code = Self::append(&mut self.code, code);
        let start = index::from_usize(self.names.len());
        self.names.push_str(name);
        let name = start..index::from_usize(self.names.len());
        self.functions.push(Function { code, name })
    }

    /// Adds a datum, which starts at a multiple of `align`, a power of two no larger than
    /// [`ALIGN_MAX`](Self::ALIGN_MAX).
    pub fn add_datum(&mut self, bytes: &[u8], align: u32, kind: DatumKind) -> DatumId {
        assert!(align.is_power_of_two(), "an alignment is a power of two");
        assert!(
            align <= Self::ALIGN_MAX,
            "a datum aligns to a segment at most"
        );
        let bytes = Self::append(&mut self.data, bytes);
        self.datums.push(Datum { bytes, align, kind })
    }

    /// Adds a place the linker fills in. Its offset is in the object's code, so of an
    /// instruction of a function at [`code_len`](Self::code_len) when the function is added.
    pub fn add_relocation(&mut self, relocation: Relocation) {
        self.relocations.push(relocation);
    }

    /// How many bytes of code the functions added so far have: where the next one starts.
    pub fn code_len(&self) -> u32 {
        index::from_usize(self.code.len())
    }

    fn append(buffer: &mut Vec<u8>, bytes: &[u8]) -> Range<u32> {
        let start = index::from_usize(buffer.len());
        buffer.extend_from_slice(bytes);
        start..index::from_usize(buffer.len())
    }

    /// The bytes of an executable for `target`, which starts at the first function.
    pub fn link(&self, target: Target) -> Result<Vec<u8>, LinkError> {
        assert!(!self.functions.is_empty(), "a program starts at a function");
        match target {
            Target {
                arch: Arch::Aarch64,
                os: Os::Linux,
            } => elf::link(self),
            _ => Err(LinkError::Unsupported(target)),
        }
    }
}
