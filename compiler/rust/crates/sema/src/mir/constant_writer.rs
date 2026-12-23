//! The bytes of a value that is written as a constant.

use alloc::vec;
use alloc::vec::Vec;

use crate::hir::{Expr, ExprId, Hir};
use crate::program::Program;
use crate::program::comptime_value::GlobalId;
use crate::program::ty::TyKind;
use crate::value::Value;
use crate::value::scalar::Scalar;

/// Writes an expression that is a constant in place: a literal, the name of a `comptime`
/// binding, or a struct, a tuple, an array or a variant of constants. An operator and a call are
/// none, so nothing is computed, and nothing can fail, where a reference is taken.
#[derive(Debug)]
pub(crate) struct ConstantWriter<'a> {
    program: &'a mut Program,
    hir: &'a Hir,
    /// The value's, padding as zeros.
    bytes: Vec<u8>,
}

/// An expression that is no constant.
#[derive(Debug)]
struct NotConstant;

impl<'a> ConstantWriter<'a> {
    /// The data `expr` is, where it is a constant of a type that names no type parameter: a
    /// binding's own, or new.
    pub(crate) fn write(program: &'a mut Program, hir: &'a Hir, expr: ExprId) -> Option<GlobalId> {
        if let Expr::Global(global) = hir.exprs[expr] {
            return Some(global);
        }
        let ty = hir.tys[expr];
        let is_value = matches!(
            hir.exprs[expr],
            Expr::Literal(_) | Expr::Struct { .. } | Expr::Variant { .. } | Expr::Array { .. }
        );
        if !is_value || !program.is_concrete(ty) {
            return None;
        }
        program.fill(ty);
        let size = program.layout(ty)?.size;
        let mut writer = Self {
            program,
            hir,
            bytes: vec![0; usize::try_from(size).ok()?],
        };
        writer.expr(expr, 0).ok()?;
        let Self { program, bytes, .. } = writer;
        Some(program.push_global(None, ty, &bytes))
    }

    /// Writes `expr` `at` bytes into the value.
    fn expr(&mut self, expr: ExprId, at: u64) -> Result<(), NotConstant> {
        let program = &*self.program;
        let hir = self.hir;
        let ty = hir.tys[expr];
        match hir.exprs[expr] {
            Expr::Literal(value) => match program.values[value] {
                Value::Str(_) | Value::Param { .. } => return Err(NotConstant),
                value => self.put(at, value.scalar().size(), value.bits()),
            },
            Expr::Global(global) => {
                let bytes = program.global(global).1;
                let at = usize::try_from(at).expect("inside the value's bytes");
                self.bytes[at..at + bytes.len()].copy_from_slice(bytes);
            }
            // A closure is a struct of what it captures.
            Expr::Struct { .. } if matches!(program.types[ty], TyKind::Closure(_)) => {
                return Err(NotConstant);
            }
            Expr::Struct { inits } => {
                for &init in &hir.lists[inits] {
                    let (field, value) = self.init(init);
                    let slot = self.program.field_slot(ty, field);
                    self.expr(value, at + slot.offset)?;
                }
            }
            Expr::Variant { variant, inits } => {
                let tag = Scalar::Int(program.tag(ty));
                self.put(at, tag.size(), u64::from(variant));
                for &init in &hir.lists[inits] {
                    let (field, value) = self.init(init);
                    let slot = self.program.variant_field_slot(ty, variant, field);
                    self.expr(value, at + slot.offset)?;
                }
            }
            Expr::Array { items } => {
                for (nth, &item) in (0..).zip(&hir.lists[items]) {
                    let slot = self.program.field_slot(ty, nth);
                    self.expr(item, at + slot.offset)?;
                }
            }
            _ => return Err(NotConstant),
        }
        Ok(())
    }

    fn init(&self, init: ExprId) -> (u32, ExprId) {
        let Expr::Init { field, value } = self.hir.exprs[init] else {
            unreachable!("a struct's value is set by its `Init`s");
        };
        (field, value)
    }

    /// Writes the low `size` bytes of `bits`, the low byte first.
    fn put(&mut self, at: u64, size: u64, bits: u64) {
        for (at, byte) in (at..at + size).zip(bits.to_le_bytes()) {
            self.bytes[usize::try_from(at).expect("inside the value's bytes")] = byte;
        }
    }
}
