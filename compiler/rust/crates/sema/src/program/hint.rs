use source::FileId;
use syntax::{Node, NodeId};

use crate::program::Program;
use crate::program::error::SemaError;
use crate::program::error::marker_error::MarkerError;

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
        match self.bare_marker(file, attribute)? {
            "inline" => Some(Hint::Inline),
            "cold" => Some(Hint::Cold),
            _ => None,
        }
    }

    /// The name the marker `attribute` of `file` is, where it is a name alone.
    pub(crate) fn bare_marker(&self, file: FileId, attribute: NodeId) -> Option<&str> {
        let ast = &self.asts[file];
        let Node::Attribute { value } = ast.node(attribute) else {
            unreachable!("a marker's node is its attribute");
        };
        let text = self.files[file].text();
        (ast.node(value) == Node::Name).then(|| ast.tokens().text(text, ast.token_range(value).0))
    }

    /// The error of the marker `attribute` of `file`, one of the compiler's, on what never takes
    /// it, where the compiler knows it for something else.
    pub(crate) fn misplaced_marker(&self, file: FileId, attribute: NodeId) -> Option<SemaError> {
        let at = self.node_location(file, attribute);
        if self.is_deprecated(file, attribute) {
            return Some(SemaError::Marker(MarkerError::DeprecatedPlace { at }));
        }
        match self.bare_marker(file, attribute)? {
            "inline" | "cold" => Some(SemaError::Marker(MarkerError::HintPlace { at })),
            "exact" => Some(SemaError::Marker(MarkerError::ExactPlace { at })),
            _ => None,
        }
    }
}
