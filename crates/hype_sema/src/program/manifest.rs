use alloc::vec::Vec;

use hype_source::FileId;
use hype_syntax::{Ast, Node};

use crate::program::error::{ManifestError, ManifestValue, SemaError};
use crate::program::reported::Reported;

/// What a `package.hype` states, read from its tree once.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Manifest {
    unsafe_code: UnsafeCode,
}

/// Whether a package may hold `unsafe` blocks and `extern` functions.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum UnsafeCode {
    /// What a manifest without the `unsafe` key states.
    #[default]
    Refused,
    Allowed,
}

impl Manifest {
    /// Reads the tree of a manifest, `text` the text it was parsed from. Every line that is
    /// wrong is reported, and a manifest with one, or with a syntax error, is no manifest.
    pub(crate) fn read(
        ast: &Ast,
        text: &str,
        file: FileId,
        errors: &mut Vec<SemaError>,
    ) -> Result<Self, Reported> {
        let Node::Manifest { entries } = ast.node(ast.root()) else {
            unreachable!("the tree is `Ast::parse_manifest`'s");
        };
        let mut unsafe_code = None;
        let mut is_wrong = !ast.errors().is_empty();
        for &entry in ast.list(entries) {
            // A line the parser reported is an `Error` node.
            let Node::Entry { key, value } = ast.node(entry) else {
                continue;
            };
            let key_at = ast.tokens().span(text, key);
            let error = match ast.tokens().text(text, key) {
                "unsafe" if unsafe_code.is_some() => ManifestError::DuplicateKey { at: key_at },
                "unsafe" => match ast.node(value) {
                    Node::True => {
                        unsafe_code = Some(UnsafeCode::Allowed);
                        continue;
                    }
                    Node::False => {
                        unsafe_code = Some(UnsafeCode::Refused);
                        continue;
                    }
                    Node::Error => continue,
                    _ => ManifestError::Expected {
                        value: ManifestValue::Bool,
                        at: ast.span(text, value),
                    },
                },
                _ => ManifestError::UnknownKey { at: key_at },
            };
            errors.push(SemaError::Manifest { file, error });
            is_wrong = true;
        }
        if is_wrong {
            return Err(Reported(()));
        }
        Ok(Self {
            unsafe_code: unsafe_code.unwrap_or_default(),
        })
    }

    pub const fn unsafe_code(&self) -> UnsafeCode {
        self.unsafe_code
    }
}
