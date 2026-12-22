use hype_source::FileId;
use hype_syntax::{Node, NodeId};

use crate::program::Program;
use crate::program::error::SemaError;

/// A marker that hints how fast a function should be, and changes nothing it does. Nothing keeps
/// it: it is held to where it stands until an optimizer reads it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Hint {
    /// `@inline`.
    Inline,
    /// `@cold`.
    Cold,
}

impl Program {
    /// The hint the marker `attribute` of `file` is, where it is one.
    pub(crate) fn hint(&self, file: FileId, attribute: NodeId) -> Option<Hint> {
        let ast = &self.asts[file];
        let Node::Attribute { value } = ast.node(attribute) else {
            unreachable!("a marker's node is its attribute");
        };
        if ast.node(value) != Node::Name {
            return None;
        }
        match ast
            .tokens()
            .text(self.files[file].text(), ast.token_range(value).0)
        {
            "inline" => Some(Hint::Inline),
            "cold" => Some(Hint::Cold),
            _ => None,
        }
    }

    /// The error of the marker `attribute` of `file`, one of the compiler's, on what never takes
    /// it, where the compiler knows it for something else.
    pub(crate) fn misplaced_marker(&self, file: FileId, attribute: NodeId) -> Option<SemaError> {
        let at = self.node_location(file, attribute);
        if self.is_deprecated(file, attribute) {
            return Some(SemaError::DeprecatedPlace { at });
        }
        self.hint(file, attribute)
            .map(|_| SemaError::HintPlace { at })
    }
}
