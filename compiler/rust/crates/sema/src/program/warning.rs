//! What is told of a program and is no error: of a package being built alone, as nobody builds a
//! dependency to change it.

use alloc::format;
use alloc::string::String;
use alloc::vec::Vec;

use source::{Diagnostic, Location, Place, Severity};

use crate::program::Program;
use crate::program::package::{Role, Symbol};

#[derive(Debug, Clone, Copy)]
pub(crate) struct Warning {
    pub(crate) kind: WarningKind,
    pub(crate) at: Location,
}

#[derive(Debug, Clone, Copy)]
pub(crate) enum WarningKind {
    /// A use of what is marked `@deprecated`, by its name, and what the marker says to use.
    Deprecated { name: Symbol, text: Symbol },
    /// A call of the library's `not_implemented`.
    NotImplemented,
    /// A name of a `Result` that nothing reads.
    UnreadResult { name: Symbol },
}

impl WarningKind {
    fn message(self, program: &Program) -> String {
        match self {
            Self::Deprecated { name, text } => format!(
                "`{}` is deprecated: {}",
                &program.symbols[name], &program.symbols[text]
            ),
            Self::NotImplemented => {
                String::from("`not_implemented` is called: a run that comes here ends")
            }
            Self::UnreadResult { name } => format!(
                "nothing reads the `Result` in `{}`, so an error in it is lost: `_` in its place loses it on purpose",
                &program.symbols[name]
            ),
        }
    }
}

impl Program {
    /// Keeps `warning` where a module of a package being built holds it.
    pub(crate) fn warn(&mut self, warning: Warning) {
        let module = self.file_modules[warning.at.file].expect("what is told of is in a module");
        if self.packages[self.modules[module].package].place.role == Role::Built {
            self.warnings.push(warning);
        }
    }

    /// Each warning kept, but one inside what is deprecated itself, which goes when that does.
    pub(super) fn warning_diagnostics(&self) -> Vec<Diagnostic> {
        if self.warnings.is_empty() {
            return Vec::new();
        }
        let leaving = self.deprecated_places();
        self.warnings
            .iter()
            .filter(|warning| {
                !leaving.iter().any(|of| {
                    of.file == warning.at.file
                        && of.span.start() <= warning.at.span.start()
                        && warning.at.span.end() <= of.span.end()
                })
            })
            .map(|warning| Diagnostic {
                severity: Severity::Warning,
                message: warning.kind.message(self),
                place: Place::Span(warning.at),
                notes: Vec::new(),
            })
            .collect()
    }
}
