use alloc::string::String;
use core::fmt::Write as _;
use core::ops::Range;

use collections::{Id, index};

use crate::program::Program;
use crate::program::def::DefId;
use crate::program::ty::TyId;
use crate::value::ValueId;

pub type GlobalId = Id<Global>;

/// What a `comptime` binding, the condition of a `comptime if`, or a `comptime match`, which
/// picks an arm, computes, of the type `ty`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Comptime {
    pub(crate) ty: TyId,
    pub(crate) value: ComptimeValue,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum ComptimeValue {
    /// A number, a `bool`, `()` or a string literal's `&Str`: a value a type can name.
    Value(ValueId),
    /// A struct, a tuple, an enum or an array.
    Global(GlobalId),
}

/// A value the program holds as data for as long as it runs: what a `comptime` binding computed,
/// or a constant a reference is taken to where it is written. It holds no reference, so its bytes
/// are all there is of it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Global {
    /// The binding, where it is one's.
    pub(crate) def: Option<DefId>,
    pub(crate) ty: TyId,
    /// Its run of the program's `global_bytes`, padding as zeros.
    pub(crate) bytes: Range<u32>,
}

impl Program {
    pub(crate) fn push_global(&mut self, def: Option<DefId>, ty: TyId, bytes: &[u8]) -> GlobalId {
        let start = index::from_usize(self.global_bytes.len());
        self.global_bytes.extend_from_slice(bytes);
        let end = index::from_usize(self.global_bytes.len());
        self.globals.push(Global {
            def,
            ty,
            bytes: start..end,
        })
    }

    /// The value's type and its bytes.
    pub fn global(&self, global: GlobalId) -> (TyId, &[u8]) {
        let Global { ty, ref bytes, .. } = self.globals[global];
        let bytes = index::to_usize(bytes.start)..index::to_usize(bytes.end);
        (ty, &self.global_bytes[bytes])
    }

    /// Appends a binding's data as its path, and a constant's as its type and its bytes.
    pub(crate) fn dump_global(&self, global: GlobalId, out: &mut String) {
        let written = "a `String` takes every write";
        if let Some(def) = self.globals[global].def {
            write!(out, "{}", self.def_path(def)).expect(written);
            return;
        }
        let (ty, bytes) = self.global(global);
        write!(out, "{} \"", self.ty_name(ty)).expect(written);
        for byte in bytes {
            write!(out, "{byte:02x}").expect(written);
        }
        out.push('"');
    }
}
