pub(crate) mod borrow_error;
pub(crate) mod check_error;
pub(crate) mod comptime_error;
pub(crate) mod effect_error;
pub(crate) mod instance_error;
pub(crate) mod lang_error;
pub(crate) mod marker_error;
pub(crate) mod package_error;
pub(crate) mod pattern_error;
pub(crate) mod place_error;
pub(crate) mod resolve_error;
pub(crate) mod trait_error;

use alloc::format;
use alloc::string::String;
use alloc::vec;
use alloc::vec::Vec;

use collections::index;
use source::{Diagnostic, Location, Note, Place, Severity};

use crate::program::Program;
use crate::program::def::DefId;
use crate::program::error::borrow_error::BorrowError;
use crate::program::error::check_error::CheckError;
use crate::program::error::comptime_error::ComptimeError;
use crate::program::error::effect_error::EffectError;
use crate::program::error::instance_error::InstanceError;
use crate::program::error::lang_error::LangError;
use crate::program::error::marker_error::MarkerError;
use crate::program::error::package_error::PackageError;
use crate::program::error::pattern_error::PatternError;
use crate::program::error::place_error::PlaceError;
use crate::program::error::resolve_error::ResolveError;
use crate::program::error::trait_error::TraitError;
use crate::program::ty::TyId;
use crate::program::unbuilt::Unbuilt;

/// One thing wrong with the program that its syntax trees do not already say. `at` is the
/// place a reader is shown.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum SemaError {
    Unbuilt { what: Unbuilt, at: Location },
    Package(PackageError),
    Resolve(ResolveError),
    Marker(MarkerError),
    Trait(TraitError),
    Lang(LangError),
    Effect(EffectError),
    Check(CheckError),
    Pattern(PatternError),
    Place(PlaceError),
    Borrow(BorrowError),
    Comptime(ComptimeError),
    Instance(InstanceError),
}

impl SemaError {
    /// The error as a reader sees it, in the program it was found in.
    pub(crate) fn diagnostic(&self, program: &Program) -> Diagnostic {
        match self {
            Self::Unbuilt { what, at } => told(
                format!("the compiler does not check this yet: {}", what.phrase()),
                *at,
                Vec::new(),
            ),
            Self::Package(error) => error.diagnostic(program),
            Self::Resolve(error) => error.diagnostic(program),
            Self::Marker(error) => error.diagnostic(program),
            Self::Trait(error) => error.diagnostic(program),
            Self::Lang(error) => error.diagnostic(program),
            Self::Effect(error) => error.diagnostic(program),
            Self::Check(error) => error.diagnostic(program),
            Self::Pattern(error) => error.diagnostic(program),
            Self::Place(error) => error.diagnostic(program),
            Self::Borrow(error) => error.diagnostic(program),
            Self::Comptime(error) => error.diagnostic(program),
            Self::Instance(error) => error.diagnostic(program),
        }
    }
}

const fn told(message: String, location: Location, notes: Vec<Note>) -> Diagnostic {
    Diagnostic {
        severity: Severity::Error,
        message,
        place: Place::Span(location),
        notes,
    }
}

/// What a field or a method is looked for in: a type, a struct or an enum named without
/// its arguments, or a variant of an enum.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum FieldsOwner {
    Ty(TyId),
    Def(DefId),
    Variant { def: DefId, variant: u32 },
}

impl FieldsOwner {
    /// The owner as a message names it: `Shape.Circle` for a variant.
    fn phrase(self, program: &Program) -> String {
        match self {
            Self::Ty(ty) => program.ty_phrase(ty),
            Self::Def(def) => format!("`{}`", program.item_name(def)),
            Self::Variant { def, variant } => format!(
                "`{}.{}`",
                program.item_name(def),
                &program.symbols[program.variants(def)[index::to_usize(variant)].name]
            ),
        }
    }
}

/// What the source says at a place.
fn text_at(program: &Program, at: Location) -> &str {
    let (start, end) = (at.span.start(), at.span.end());
    &program.files()[at.file].text()[index::to_usize(start)..index::to_usize(end)]
}

fn note(message: &str, location: Location) -> Vec<Note> {
    vec![Note {
        message: String::from(message),
        location: Some(location),
    }]
}
