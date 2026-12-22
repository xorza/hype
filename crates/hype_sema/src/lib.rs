//! The program being compiled. `Program` owns every file, tree and table of it, and each
//! cross-reference is an id into one of its tables.
//!
//! Its modules stand in the order `value`, `program`, `hir`, `mir`, `borrowck`, `machine`,
//! `resolve`, `check`, and each uses only the ones before it. `Program` is the one exception:
//! every pass works on it, it keeps each body's `Mir`, and `Program::check` starts the passes.
//! The test `tests/modules.rs` holds the code to this.

#![no_std]

extern crate alloc;
#[cfg(test)]
extern crate std;

mod borrowck;
mod check;
mod hir;
mod machine;
mod mir;
mod program;
mod resolve;
mod value;

pub use crate::hir::Borrow;
pub use crate::machine::{
    ExternArg, ExternCall, ExternPointer, ExternResult, Machine, Outcome, WrongType,
};
pub use crate::mir::{
    Block, BlockId, Callee, Case, CasesId, Local, LocalId, Measure, Mir, Operand, OperandsId,
    Place, Projection, Rvalue, Slot, Statement, Step, Terminator,
};
pub use crate::program::Program;
pub use crate::program::comptime::{Global, GlobalId};
pub use crate::program::def::{Def, DefId};
pub use crate::program::entry::Tests;
pub use crate::program::instance::{Instance, InstanceId};
pub use crate::program::intrinsic::Intrinsic;
pub use crate::program::manifest::{Dependency, Manifest, UnsafeCode};
pub use crate::program::module::{Module, ModuleId};
pub use crate::program::names::{DefPath, InstancePath, PanicLine, RunFile, RunPlace};
pub use crate::program::package::{Package, PackageId, PathId, Symbol};
pub use crate::program::package_name::PackageName;
pub use crate::program::reported::Reported;
pub use crate::program::second_word::SecondWord;
pub use crate::program::signature::Arity;
pub use crate::program::ty::{
    Arg, ArgsId, AssocTy, ClosureTy, DynTy, FnTy, InferVar, ParamTy, TupleField, TyId, TyKind,
};
pub use crate::program::vtable::{VTable, VTableId};
pub use crate::value::bin_op::BinOp;
pub use crate::value::conversion::{Conversion, ConvertTy};
pub use crate::value::layout::Layout;
pub use crate::value::panic_kind::PanicKind;
pub use crate::value::scalar::{Repr, Scalar};
pub use crate::value::un_op::UnOp;
pub use crate::value::undefined::Undefined;
pub use crate::value::{Value, ValueId};
