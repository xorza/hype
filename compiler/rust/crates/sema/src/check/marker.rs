//! The markers of a program's own: the value each is, and what a body reads of them.

use alloc::vec::Vec;

use collections::index;
use syntax::{Node, NodeId, NodeList, TokenId};

use crate::check::Checker;
use crate::check::pattern::Constructor;
use crate::hir::ExprId;
use crate::program::audience::Audience;
use crate::program::def::DefId;
use crate::program::error::SemaError;
use crate::program::error::marker_error::MarkerError;
use crate::program::impl_block::Owner;
use crate::program::package::Symbol;
use crate::program::reflected::{FieldsIn, Reflected};
use crate::program::reported::Reported;
use crate::program::ty::{TyId, TyKind};
use crate::value::Value;

/// What a body asks of a marker.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Asked {
    /// `f.has(Range)`.
    Whether,
    /// `f.attr(Range)`.
    Value,
}

impl Checker<'_> {
    /// The value of a marker, written at `value`: a struct's, and one with no fields by its name
    /// alone.
    pub(super) fn marker_value(&mut self, value: NodeId) -> ExprId {
        let (callee, args) = match self.names.node(value) {
            Node::Call { callee, args } => (callee, args),
            _ => (value, NodeList::EMPTY),
        };
        match self.constructor(callee) {
            Ok(Constructor::Struct { def, written }) => {
                self.struct_value(def, written, args, value)
            }
            Ok(Constructor::Variant { .. }) => {
                let at = self.names.at(value);
                self.names
                    .error(SemaError::Marker(MarkerError::MarkerForm { at }));
                self.error_expr(value)
            }
            Err(Reported(())) => self.error_expr(value),
        }
    }

    /// Computes every marker, read or not, and holds each item to one of a type.
    pub(super) fn markers(&mut self) {
        let program = &mut *self.names.program;
        let runs: Vec<_> = program.marker_runs.values().cloned().collect();
        for run in runs {
            let mut found: Vec<(TyId, DefId)> = Vec::new();
            for nth in run {
                let marker = program.markers[index::to_usize(nth)];
                let at = program.def_location(marker);
                // What is wrong with it is reported.
                let Ok(comptime) = program.comptime(marker, at, &[]) else {
                    continue;
                };
                let ty = comptime.ty;
                if let Some(&(_, first)) = found.iter().find(|&&(of, _)| of == ty) {
                    let first = program.def_location(first);
                    program
                        .errors
                        .push(SemaError::Marker(MarkerError::MarkerTwice {
                            ty,
                            at,
                            first,
                        }));
                }
                found.push((ty, marker));
            }
        }
    }

    /// `base.has(X)` and `base.attr(X)`, where `base` is a field or a variant of a type, or a type with no
    /// function of its own or of a bound under the name: whether it has a marker that is an
    /// `X`, and the marker.
    pub(super) fn marker_read(
        &mut self,
        base: NodeId,
        name: TokenId,
        args: NodeList,
        node: NodeId,
    ) -> Option<ExprId> {
        let asked = match self.names.token_text(name) {
            "has" => Asked::Whether,
            "attr" => Asked::Value,
            _ => return None,
        };
        if args.len() != 1 {
            return None;
        }
        let (ty, of) = match self.names.reflected(base)? {
            Ok(of @ Reflected::Type(ty)) => {
                let name = self.names.symbol(name);
                if self.has_bound_method(ty, name) || self.has_own_function(ty, name) {
                    return None;
                }
                // Of a body checked for every type, so a function of a bound's.
                if let TyKind::Param(_) = self.kind(ty) {
                    return None;
                }
                (ty, of)
            }
            Ok(of @ Reflected::Field { of: fields, .. }) => (fields.ty(), of),
            Ok(of @ Reflected::Variant { of: ty, .. }) => (ty, of),
            Ok(_) => return None,
            Err(Reported(())) => return Some(self.error_expr(node)),
        };
        let of = match self.kind(ty) {
            TyKind::Adt { def, .. } => {
                let program = &*self.names.program;
                let declared = match of {
                    Reflected::Field {
                        of: FieldsIn::Type(ty),
                        nth,
                    } => program.field(ty, nth).node,
                    Reflected::Field {
                        of: FieldsIn::Variant { of, nth: variant },
                        nth,
                    } => program.variant_fields(of, variant)[index::to_usize(nth)].node,
                    Reflected::Variant { of, nth } => {
                        program.variants_of(of)[index::to_usize(nth)].node
                    }
                    _ => program.defs[def].node,
                };
                Some((program.def_file(def), declared))
            }
            _ => None,
        };
        let run = of.and_then(|of| self.names.program.marker_runs.get(&of).cloned());
        let of = self.names.nth(args, 0);
        let ty = self.names.ty(of, Audience::Module);
        if ty == self.error {
            return Some(self.error_expr(node));
        }
        let mut found = None;
        for nth in run.unwrap_or(0..0) {
            let marker = self.names.program.markers[index::to_usize(nth)];
            let at = self.names.at(node);
            match self.names.program.comptime(marker, at, &[]) {
                Ok(comptime) if comptime.ty == ty => found = found.or(Some(marker)),
                Ok(_) => {}
                Err(Reported(())) => return Some(self.error_expr(node)),
            }
        }
        Some(match (asked, found) {
            (Asked::Whether, _) => {
                let holds = Value::Bool(found.is_some());
                self.constant(holds, self.bool, node)
            }
            (Asked::Value, Some(marker)) => self.comptime_value(marker, node),
            (Asked::Value, None) => {
                let at = self.names.at(node);
                self.names
                    .error(SemaError::Marker(MarkerError::NoMarker { ty, at }));
                self.error_expr(node)
            }
        })
    }

    /// Whether the struct or the enum `ty` has a function `name` of its own.
    fn has_own_function(&self, ty: TyId, name: Symbol) -> bool {
        let TyKind::Adt { def, .. } = self.kind(ty) else {
            return false;
        };
        let function = (Owner::Adt(def), name);
        self.names.program.methods.contains_key(&function)
    }
}
