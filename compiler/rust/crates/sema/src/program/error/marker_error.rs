use alloc::format;
use alloc::string::String;
use alloc::vec::Vec;

use source::{Diagnostic, Location};

use crate::program::Program;
use crate::program::error::{note, text_at, told};
use crate::program::ty::TyId;

/// What is wrong with a marker.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum MarkerError {
    /// `@layout` naming another layout than `c`, or none.
    LayoutMarker { at: Location },
    /// `@layout(c)` on an enum.
    LayoutOfEnum { at: Location },
    /// A marker in lower case that the compiler does not know where it is written.
    MarkerUnknown { at: Location },
    /// `@exact` on a parameter whose fields make it so.
    ExactAlready { at: Location },
    /// `@exact` on anything but a type parameter of a struct or an enum.
    ExactPlace { at: Location },
    /// `@inline` or `@cold` on anything but a function with a body.
    HintPlace { at: Location },
    /// A marker on a test.
    TestMarker { at: Location },
    /// A test in an item of its module.
    TestPlace { at: Location },
    /// `@deprecated` without one text that says what to use.
    DeprecatedForm { at: Location },
    /// `@deprecated` on what has no name of its own.
    DeprecatedPlace { at: Location },
    /// A marker that is no value of a struct. `at` is what it is.
    MarkerForm { at: Location },
    /// Two markers of the type `ty` on one field, variant, type or function.
    MarkerTwice {
        ty: TyId,
        at: Location,
        first: Location,
    },
    /// The marker of the type `ty` asked of a field or a type that has none.
    NoMarker { ty: TyId, at: Location },
    /// `@non_exhaustive` on what is no `export enum`.
    NonExhaustiveMarker { at: Location },
    /// A marker of the program's own, or one of the compiler's that never stands there, on what
    /// takes none.
    MarkerPlace { at: Location },
}

impl MarkerError {
    pub(super) fn diagnostic(&self, program: &Program) -> Diagnostic {
        let mut notes = Vec::new();
        let (message, location) = match *self {
            Self::LayoutMarker { at } => (
                String::from("the one layout a marker names is C's: `@layout(c)`"),
                at,
            ),
            Self::LayoutOfEnum { at } => (
                String::from("an enum's layout is the compiler's: `@layout(c)` marks a struct"),
                at,
            ),
            Self::MarkerUnknown { at } => (
                format!(
                    "the compiler has no marker `{}` here, and one of the program's own is a \
                     struct, named with a capital",
                    text_at(program, at)
                ),
                at,
            ),
            Self::ExactAlready { at } => (
                String::from(
                    "the parameter is exact with no `@exact`: a field has it behind a `&mut` or a \
                     `*mut`, in a `fn` that takes it or in a `dyn`, or no field uses it",
                ),
                at,
            ),
            Self::ExactPlace { at } => (
                String::from("`@exact` stands on a type parameter of a struct or an enum"),
                at,
            ),
            Self::HintPlace { at } => (
                format!(
                    "`{}` hints how fast a function should be, and stands on one with a body",
                    text_at(program, at)
                ),
                at,
            ),
            Self::TestMarker { at } => (
                String::from("a test takes no marker but `@cases(100)`, how many times it runs"),
                at,
            ),
            Self::TestPlace { at } => (
                String::from("a test stands in a module, and in no other item"),
                at,
            ),
            Self::DeprecatedForm { at } => (
                String::from(
                    "`@deprecated` takes one text, which says what to use and has no `${}`: \
                     `@deprecated(\"use `push`\")`",
                ),
                at,
            ),
            Self::DeprecatedPlace { at } => (
                String::from(
                    "`@deprecated` stands on what the package names: a function, a type, a trait, \
                     an effect, a `comptime` binding of a module, a field or a variant",
                ),
                at,
            ),
            Self::MarkerForm { at } => (
                String::from("a marker is a value of a struct: `@Range(min: 0, max: 100)`"),
                at,
            ),
            Self::MarkerTwice { ty, at, first } => {
                notes = note("the first is here", first);
                (
                    format!("two markers of the type `{}`", program.ty_name(ty)),
                    at,
                )
            }
            Self::NoMarker { ty, at } => (
                format!(
                    "there is no marker of the type `{}` here: `has` asks whether there is",
                    program.ty_name(ty)
                ),
                at,
            ),
            Self::NonExhaustiveMarker { at } => (
                String::from(
                    "`@non_exhaustive` marks an `export enum`, whose variants other packages match",
                ),
                at,
            ),
            Self::MarkerPlace { at } => (
                String::from(
                    "no such marker stands here: a program's own is of a field, a variant, a type or \
                     a function",
                ),
                at,
            ),
        };
        told(message, location, notes)
    }
}
