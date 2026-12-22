use alloc::vec::Vec;

use hype_sema::PanicKind;
use hype_syntax::NodeId;

use crate::code::{Code, Label};

/// The checks of a function, each with the code past its last block that panics for it.
#[derive(Debug, Default)]
pub(crate) struct Checks {
    list: Vec<Check>,
}

/// A check that failed.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Check {
    pub(crate) kind: PanicKind,
    /// The operation that is checked.
    pub(crate) node: NodeId,
    pub(crate) label: Label,
}

/// The checks as one operation adds to them.
#[derive(Debug)]
pub(crate) struct Site<'a> {
    checks: &'a mut Checks,
    node: NodeId,
}

impl Checks {
    pub(crate) fn clear(&mut self) {
        self.list.clear();
    }

    pub(crate) fn list(&self) -> &[Check] {
        &self.list
    }

    pub(crate) const fn at(&mut self, node: NodeId) -> Site<'_> {
        Site { checks: self, node }
    }
}

impl Site<'_> {
    /// Where the operation branches to panic. An operation with two checks of one kind, as a
    /// product has, takes one label after the other, and they share the code.
    pub(crate) fn label(&mut self, code: &mut Code, kind: PanicKind) -> Label {
        let list = &mut self.checks.list;
        match list.last() {
            Some(check) if check.kind == kind && check.node == self.node => check.label,
            _ => {
                let label = code.label();
                let node = self.node;
                list.push(Check { kind, node, label });
                label
            }
        }
    }
}
