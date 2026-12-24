//! The markers a program declares of its own, `@Range(min: 0, max: 100)`: each a value of a
//! struct, computed as the program is compiled, which reflection reads.

use collections::index;
use syntax::{Node, NodeId};

use crate::program::def::DefId;
use crate::program::error::SemaError;
use crate::program::error::marker_error::MarkerError;
use crate::program::reported::Reported;
use crate::resolve::Resolver;

impl Resolver<'_> {
    /// Reports the marker `attribute` of what takes no marker of the program's own, and not this
    /// one of the compiler's.
    pub(super) fn refuse_marker(&mut self, attribute: NodeId) {
        let file = self.program.modules[self.module].file;
        if let Some(error) = self.program.misplaced_marker(file, attribute) {
            self.error(error);
        } else {
            let at = self.at(attribute);
            self.error(SemaError::Marker(MarkerError::MarkerPlace { at }));
        }
    }

    /// Keeps the marker `attribute` of `of`, a field, a variant, a type or a function, which is
    /// `owner` or in it: a comptime value of the module it is written in. One in lower case is the
    /// compiler's, and an error, as each it knows there is read before.
    pub(super) fn own_marker(
        &mut self,
        owner: DefId,
        of: NodeId,
        attribute: NodeId,
    ) -> Result<(), Reported> {
        let Node::Attribute { value } = self.node(attribute) else {
            unreachable!("a list of attributes holds attributes");
        };
        let callee = match self.node(value) {
            Node::Call { callee, .. } => callee,
            _ => value,
        };
        let named = match self.node(callee) {
            Node::Bracket { base, .. } => base,
            _ => callee,
        };
        let name = self.last_token(named);
        let is_own = match self.node(named) {
            Node::Name | Node::Field { .. } => self
                .token_text(name)
                .starts_with(|first: char| first.is_ascii_uppercase()),
            _ => false,
        };
        if !is_own {
            let file = self.program.modules[self.module].file;
            let error = self.program.misplaced_marker(file, attribute);
            let at = self.at(attribute);
            return Err(
                self.error(error.unwrap_or(SemaError::Marker(MarkerError::MarkerUnknown { at })))
            );
        }
        let name = self.symbol(name);
        let known = self.program.condition_of(owner);
        let marker = self.program.push_comptime(owner, name, attribute, known);
        let start = index::from_usize(self.program.markers.len());
        self.program.markers.push(marker);
        let file = self.program.def_file(owner);
        if let Some(run) = self.program.marker_runs.get_mut(&(file, of)) {
            debug_assert_eq!(run.end, start, "one item's markers are read together");
            run.end = start + 1;
        } else {
            let run = start..start + 1;
            self.program.marker_runs.insert((file, of), run);
        }
        Ok(())
    }
}
