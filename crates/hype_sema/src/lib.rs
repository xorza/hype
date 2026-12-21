//! The program being compiled. `Program` owns every file, tree and table of it, and each
//! cross-reference is an id into one of its tables.

#![no_std]

extern crate alloc;
#[cfg(test)]
extern crate std;

mod bin_op;
mod builtin;
mod check;
mod collect;
mod def;
mod error;
mod field;
mod hir;
mod int;
mod layout;
mod lazy;
mod lower;
mod machine;
mod manifest;
mod memory;
mod mir;
mod module;
mod package;
mod program;
mod reported;
mod resolve;
mod scalar;
mod signature;
mod ty;
mod un_op;
mod value;

pub use crate::bin_op::BinOp;
pub use crate::def::{Def, DefId};
pub use crate::layout::Layout;
pub use crate::machine::{ExternCall, Machine, Outcome, PanicKind, Undefined, WrongType};
pub use crate::manifest::{Manifest, UnsafeCode};
pub use crate::mir::{
    Block, BlockId, Case, CasesId, Local, LocalId, Mir, Operand, OperandsId, Place, Rvalue, Slot,
    Statement, Terminator,
};
pub use crate::module::{Module, ModuleId};
pub use crate::package::{Package, PackageId, PathId, Symbol};
pub use crate::program::{DefPath, PanicLine, Program};
pub use crate::reported::Reported;
pub use crate::scalar::{Repr, Scalar};
pub use crate::ty::{InferVar, TyId, TyKind};
pub use crate::un_op::UnOp;
pub use crate::value::{Value, ValueId};
