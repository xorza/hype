use alloc::vec::Vec;

use collections::Id;
use source::Span;
use syntax::{Node, NodeId, UnaryOp};

use crate::entries::Reader;
use crate::error::{Form, ManifestError};

/// An option as a package declares it, with its default, or as what is built sets it: `audio: false`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PackageOption {
    pub name: Id<str>,
    /// Where the name is written.
    pub at: Span,
    /// The field, a `Labeled`, whose value is `true`, `false` or a number.
    pub field: NodeId,
}

impl PackageOption {
    /// Reads `options`, `value`: a named tuple, a field an option, each name once. The first that is
    /// wrong is what is reported.
    pub(crate) fn read_all(reader: &mut Reader<'_>, value: NodeId) -> Vec<Self> {
        let ast = reader.ast;
        let mut options: Vec<Self> = Vec::new();
        let fields = match ast.node(value) {
            Node::Tuple { fields } => ast.list(fields),
            // No option.
            Node::Unit => &[],
            _ => {
                reader.expected(Form::Options, value);
                return options;
            }
        };
        for &field in fields {
            let Node::Labeled { name, value } = ast.node(field) else {
                reader.expected(Form::Options, field);
                break;
            };
            let at = ast.tokens().span(reader.text, name);
            let written = ast.tokens().text(reader.text, name);
            let name = reader.symbols.intern(written);
            if options.iter().any(|option| option.name == name) {
                reader.error(ManifestError::DuplicateOption { at });
                break;
            }
            let number = match ast.node(value) {
                Node::Unary {
                    op: UnaryOp::Neg,
                    operand,
                } => operand,
                _ => value,
            };
            let is_number = matches!(ast.node(number), Node::Int | Node::Float);
            if !is_number && !matches!(ast.node(value), Node::True | Node::False) {
                reader.expected(Form::OptionValue, value);
                break;
            }
            options.push(Self { name, at, field });
        }
        options
    }
}
