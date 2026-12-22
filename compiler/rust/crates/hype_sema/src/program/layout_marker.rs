use hype_syntax::{Ast, Node, NodeId};

/// What a marker of an item is, where it names a layout: `@layout(c)`, the one there is.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum LayoutMarker {
    /// `@layout(c)`: the fields lie in the order written, as C lays them out.
    C,
    /// `@layout` with anything else than `c`, or with nothing.
    Malformed,
    /// Any other marker.
    Other,
}

impl LayoutMarker {
    /// What the marker `attribute`, an `Attribute` node of `ast`, is: `text` is the file's.
    pub(crate) fn read(ast: &Ast, text: &str, attribute: NodeId) -> Self {
        let Node::Attribute { value } = ast.node(attribute) else {
            unreachable!("a marker's node is its attribute");
        };
        let is_named = |node, name| {
            let token = ast.token_range(node).0;
            ast.node(node) == Node::Name && ast.tokens().text(text, token) == name
        };
        match ast.node(value) {
            Node::Name if is_named(value, "layout") => Self::Malformed,
            Node::Call { callee, args } if is_named(callee, "layout") => match *ast.list(args) {
                [name] if is_named(name, "c") => Self::C,
                _ => Self::Malformed,
            },
            _ => Self::Other,
        }
    }
}
