//! The `Result`s a body names and never reads: an error in one is lost with no word.

use collections::{BitSet, index};

use crate::check::Checker;
use crate::hir::{Binding, BindingId, Expr, Hir, Role};
use crate::program::lang::LangItem;
use crate::program::ty::TyKind;
use crate::program::warning::{Warning, WarningKind};

impl Checker<'_> {
    /// Warns of each. A parameter is none, as its function's caller names what it gives. What is assigned to
    /// is not read by that.
    pub(super) fn warn_unread_results(&mut self, hir: &Hir) {
        let result = self.names.program.lang.get(LangItem::Result);
        let mut unread = BitSet::new(hir.bindings.len());
        for id in hir.bindings.ids().skip(index::to_usize(hir.param_count)) {
            let Binding { name, ty, role, .. } = hir.bindings[id];
            let token = self.body.binding_tokens[index::to_usize(id.index())];
            if let TyKind::Adt { def, .. } = self.names.program.types[ty]
                && Some(def) == result
                && role == Role::Named
                && self.names.symbol(token) == name
            {
                unread.insert(id);
            }
        }
        if unread.iter().next().is_none() {
            return;
        }
        for closure in &hir.closures {
            for param in closure.params.clone() {
                unread.remove(BindingId::new(param));
            }
        }
        let mut assigned = BitSet::new(hir.exprs.len());
        for expr in &hir.exprs {
            if let Expr::Assign {
                op: None, place, ..
            } = *expr
            {
                assigned.insert(place);
            }
        }
        for id in hir.exprs.ids() {
            if let Expr::Binding(binding) = hir.exprs[id]
                && !assigned.contains(id)
            {
                unread.remove(binding);
            }
        }
        for binding in unread.iter() {
            let token = self.body.binding_tokens[index::to_usize(binding.index())];
            let name = self.names.symbol(token);
            let (kind, at) = (
                WarningKind::UnreadResult { name },
                self.names.at_token(token),
            );
            self.names.program.warn(Warning { kind, at });
        }
    }
}
