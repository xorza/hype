use alloc::string::String;
use alloc::vec::Vec;

use hyperion_source::{Diagnostic, FileId, Location, Span};

/// One thing wrong with the program that its syntax trees do not already say.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SemaError {
    Manifest { file: FileId, error: ManifestError },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ManifestError {
    /// A key no manifest has. `at` is the key.
    UnknownKey { at: Span },
    /// A key set a second time. `at` is the second.
    DuplicateKey { at: Span },
    /// A value of another form than its key takes. `at` is the value.
    Expected { value: ManifestValue, at: Span },
}

/// The form of a manifest key's value.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ManifestValue {
    Bool,
}

impl SemaError {
    /// The error as a reader sees it.
    pub fn diagnostic(&self) -> Diagnostic {
        let Self::Manifest { file, error } = *self;
        let (message, span) = match error {
            ManifestError::UnknownKey { at } => ("a manifest has no key of this name", at),
            ManifestError::DuplicateKey { at } => ("this key is set twice", at),
            ManifestError::Expected {
                value: ManifestValue::Bool,
                at,
            } => ("expected `true` or `false`", at),
        };
        Diagnostic {
            message: String::from(message),
            location: Location { file, span },
            notes: Vec::new(),
        }
    }
}
