//! The bytes of a value that is written as a constant.

use alloc::vec;
use alloc::vec::Vec;
use core::ops::Range;

use crate::hir::{Borrow, Expr, ExprId, Hir};
use crate::program::Program;
use crate::program::comptime_value::{Constant, GlobalData, GlobalId, GlobalLink, LinkTarget};
use crate::program::ty::TyKind;
use crate::value::Value;
use crate::value::layout::Layout;
use crate::value::scalar::{Repr, Scalar};

/// Writes an expression that is a constant in place: a literal, the name of a `comptime`
/// binding, a struct, a tuple, an array or a variant of constants, or a `&` to one of a type that
/// is `Copy`. An operator and a call are none, so nothing is computed, and nothing can fail,
/// where a reference is taken.
#[derive(Debug)]
pub(crate) struct ConstantWriter<'a> {
    program: &'a mut Program,
    hir: &'a Hir,
    /// The bounds the body holds to.
    env: Range<u32>,
    value: Constant,
}

/// An expression that is no constant.
#[derive(Debug)]
struct NotConstant;

impl<'a> ConstantWriter<'a> {
    /// The data `expr` is, where it is a constant of a type that names no type parameter: a
    /// binding's own, or new. `env` is the bounds the body of `hir` holds to.
    pub(crate) fn write(
        program: &'a mut Program,
        hir: &'a Hir,
        env: Range<u32>,
        expr: ExprId,
    ) -> Option<GlobalId> {
        if let Expr::Global(global) = hir.exprs[expr] {
            return Some(global);
        }
        let ty = hir.tys[expr];
        let may_be = matches!(
            hir.exprs[expr],
            Expr::Literal(_)
                | Expr::Struct { .. }
                | Expr::Variant { .. }
                | Expr::Array { .. }
                | Expr::Ref { .. }
                | Expr::Unsize(_)
        );
        if !may_be || !program.is_concrete(ty) {
            return None;
        }
        program.fill(ty);
        let size = usize::try_from(program.layout(ty)?.size).ok()?;
        let mut writer = Self {
            program,
            hir,
            env,
            value: Constant {
                bytes: vec![0; size],
                links: Vec::new(),
            },
        };
        writer.expr(expr, 0).ok()?;
        let Self {
            program, mut value, ..
        } = writer;
        // A struct's fields are written in the order they are set in.
        value.links.sort_unstable_by_key(|link| link.at);
        Some(program.push_global(None, ty, &value))
    }

    /// Writes `expr` `at` bytes into the value.
    fn expr(&mut self, expr: ExprId, at: u64) -> Result<(), NotConstant> {
        let program = &*self.program;
        let hir = self.hir;
        let ty = hir.tys[expr];
        match hir.exprs[expr] {
            Expr::Literal(value) => match program.types.values[value] {
                Value::Param { .. } => return Err(NotConstant),
                Value::Str(text) => {
                    let len = program.text_len(text);
                    self.reference(at, LinkTarget::Text(text));
                    self.len(at, len);
                }
                value => self.put(at, value.scalar().size(), value.bits()),
            },
            Expr::Global(global) => {
                let GlobalData { bytes, links, .. } = program.global(global);
                let start = usize::try_from(at).expect("inside the value's bytes");
                self.value.bytes[start..start + bytes.len()].copy_from_slice(bytes);
                let links = links.iter().map(|link| GlobalLink {
                    at: at + link.at,
                    ..*link
                });
                self.value.links.extend(links);
            }
            Expr::Ref {
                borrow: Borrow::Shared,
                place,
            } => {
                let global = self.referent(place)?;
                self.reference(at, LinkTarget::Global(global));
            }
            // An array as a slice of it: a `dyn` and a `fn` have a table, which is no data.
            Expr::Unsize(array) => {
                let TyKind::Ref { pointee, .. } = program.types[hir.tys[array]] else {
                    return Err(NotConstant);
                };
                let TyKind::Array { .. } = program.types[pointee] else {
                    return Err(NotConstant);
                };
                let len = program.array_len(pointee);
                let len = len.expect("an array states its number of values");
                self.expr(array, at)?;
                self.len(at, len);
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

    /// The data `place` is, which a reference to it refers to.
    fn referent(&mut self, place: ExprId) -> Result<GlobalId, NotConstant> {
        let env = self.env.clone();
        if !self.program.is_copy(self.hir.tys[place], env.clone()) {
            return Err(NotConstant);
        }
        ConstantWriter::write(self.program, self.hir, env, place).ok_or(NotConstant)
    }

    /// Writes a reference to the start of `target`.
    fn reference(&mut self, at: u64, target: LinkTarget) {
        self.value.links.push(GlobalLink {
            at,
            target,
            offset: 0,
        });
    }

    /// Writes the second word of the reference `at`, the number of values it refers to.
    fn len(&mut self, at: u64, len: u64) {
        self.put(at + Repr::PAIR_SECOND, Layout::POINTER.size, len);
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
            self.value.bytes[usize::try_from(at).expect("inside the value's bytes")] = byte;
        }
    }
}
