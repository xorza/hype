use alloc::format;
use alloc::string::String;
use alloc::vec::Vec;

use collections::index;
use source::{Diagnostic, Location, Note};

use crate::program::Program;
use crate::program::def::DefId;
use crate::program::error::{FieldsOwner, note, text_at, told};
use crate::program::package::Symbol;
use crate::program::ty::TyId;

/// What is wrong with a pattern, or with the patterns of a `match`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum PatternError {
    /// A pattern that binds, at `at`, the name of a value known as the program is compiled, which
    /// is declared at `declared`.
    ConstantInPattern { at: Location, declared: Location },
    /// A name of an arm, `name`, whose value the arm's guard takes.
    GuardTakes { name: Symbol, at: Location },
    /// A name of an arm, `name`, that the arm's guard changes, or changes something through.
    GuardChanges { name: Symbol, at: Location },
    /// `mut` on a name a pattern binds as a reference, of the type `ty`.
    MutOfReference { ty: TyId, at: Location },
    /// A `..` where a value or a type is written.
    RestOutsidePattern { at: Location },
    /// A `..` before other fields of its pattern.
    RestNotLast { at: Location },
    /// A pattern with no `..` of the struct `def` of another package, which may give it a field.
    /// `at` is the pattern.
    NoRest { def: DefId, at: Location },
    /// A variant or a struct written as its form is not: a variant with fields or a struct
    /// without `()`, or a variant with none with `()`. `at` is what is written.
    VariantForm { of: FieldsOwner, at: Location },
    /// `at` is the variant's name.
    NoVariant { def: DefId, at: Location },
    /// A part of a place that a pattern binds, of a type that is not copied: the place stays
    /// where it is, and is given to the pattern with `.move()`. `at` is the binding.
    MoveInPattern { ty: TyId, at: Location },
    /// A `match` that leaves values out: `missing` is one, as a pattern is written.
    NonExhaustive {
        missing: Symbol,
        /// The enum it is of, where that is one whose variants may grow.
        grows: Option<Location>,
        at: Location,
    },
    /// An arm of `found` patterns, where `expected` values are matched.
    ArmPatterns {
        expected: u32,
        found: u32,
        at: Location,
    },
    /// `.Circle`, matched against a value of `ty`, which is no enum.
    VariantOfNoEnum { ty: TyId, at: Location },
    /// `.Circle` where no pattern stands.
    VariantOutOfPattern { at: Location },
    /// A pattern of a `let`, a `for` or a parameter that may not match: `missing` is a value it
    /// does not.
    Refutable {
        missing: Symbol,
        /// The enum it is of, where that is one whose variants may grow.
        grows: Option<Location>,
        at: Location,
    },
    /// The pattern of an `is` that every value matches.
    AlwaysMatches { at: Location },
    /// A name an `is` binds where nothing stands that could read it.
    BoundUnread { at: Location },
    /// An arm, or a side of `|`, that no value reaches: `covered` is where every value it
    /// matches is matched before it.
    Unreachable { at: Location, covered: Location },
    /// A side of `|` that binds a name the first side does not, or does not bind one it does,
    /// or binds it as another `mut`. `at` is the side, or the binding.
    OrBinding {
        name: Symbol,
        differs: OrDiffers,
        at: Location,
    },
    /// A `match` or a `let` whose patterns are too many to check: `|` inside `|` multiplies
    /// the cases each arm has.
    PatternTooComplex { at: Location },
    /// A tuple pattern against a value of `ty`, which is no tuple.
    TuplePattern { ty: TyId, at: Location },
}

impl PatternError {
    pub(super) fn diagnostic(&self, program: &Program) -> Diagnostic {
        let mut notes = Vec::new();
        let (message, location) = match *self {
            Self::ConstantInPattern { at, declared } => {
                notes = note("declared here", declared);
                (
                    format!(
                        "`{0}` is a constant, and a name in a pattern is a new one: compare with \
                         it, as `n if n == {0}` does, or give what is bound another name",
                        text_at(program, at)
                    ),
                    at,
                )
            }
            Self::GuardTakes { name, at } => (
                format!(
                    "a guard reads what its arm binds, and `{0}` is taken here: it is the arm's once \
                     the guard holds",
                    &program.symbols[name]
                ),
                at,
            ),
            Self::GuardChanges { name, at } => (
                format!(
                    "a guard reads what its arm binds, and `{}` is changed here",
                    &program.symbols[name]
                ),
                at,
            ),
            Self::MutOfReference { ty, at } => (
                format!(
                    "the pattern binds this name as a `{}` to a part of what it matches, and takes \
                     no `mut` there",
                    program.ty_name(ty)
                ),
                at,
            ),
            Self::RestOutsidePattern { at } => (
                String::from("`..` stands for the fields a pattern leaves out, and this is none"),
                at,
            ),
            Self::RestNotLast { at } => (
                String::from("`..` stands last, after the fields the pattern names"),
                at,
            ),
            Self::NoRest { def, at } => (
                format!(
                    "`{}` is of another package, which may give it a field: its pattern ends in `..`",
                    program.item_name(def)
                ),
                at,
            ),
            Self::VariantForm { of, at } => {
                let form = match of {
                    FieldsOwner::Ty(_) | FieldsOwner::Def(_) => {
                        "is a struct, written with its fields in `()`"
                    }
                    FieldsOwner::Variant { def, variant } => {
                        if program.variants(def)[index::to_usize(variant)]
                            .fields
                            .is_empty()
                        {
                            "has no fields, and is written with no `()`"
                        } else {
                            "has fields, which a value of it sets, as a struct's"
                        }
                    }
                };
                (format!("{} {form}", of.phrase(program)), at)
            }
            Self::NoVariant { def, at } => (
                format!(
                    "`{}` has no variant `{}`",
                    program.item_name(def),
                    text_at(program, at)
                ),
                at,
            ),
            Self::MoveInPattern { ty, at } => (
                format!(
                    "{} is not copyable, and is taken out only of a value given with `.move()`",
                    program.ty_phrase(ty)
                ),
                at,
            ),
            Self::NonExhaustive { missing, grows, at } => {
                notes = grown(grows);
                (
                    format!(
                        "this `match` does not cover `{}`",
                        &program.symbols[missing]
                    ),
                    at,
                )
            }
            Self::ArmPatterns {
                expected,
                found,
                at,
            } => (
                format!(
                    "an arm has a pattern for each value matched: {expected}, and this one has \
                     {found}"
                ),
                at,
            ),
            Self::VariantOfNoEnum { ty, at } => (
                format!(
                    "this names a variant of what is matched, which is {}, and no enum",
                    program.ty_phrase(ty)
                ),
                at,
            ),
            Self::VariantOutOfPattern { at } => (
                format!(
                    "`{}` leaves out the enum, as a pattern alone may: a value is written with it, as \
                     `Shape.Circle`",
                    text_at(program, at)
                ),
                at,
            ),
            Self::Refutable { missing, grows, at } => {
                notes = grown(grows);
                let message = format!(
                    "a pattern of a `let`, a `for` or a parameter matches every value, and this one does not match `{}`",
                    &program.symbols[missing]
                );
                (message, at)
            }
            Self::AlwaysMatches { at } => (
                String::from("every value matches this pattern, so `is` tests nothing"),
                at,
            ),
            Self::BoundUnread { at } => (
                format!(
                    "nothing can read `{}` here: what `is` binds holds after `&&`, and in what an \
                     `if` or a `while` guards",
                    text_at(program, at)
                ),
                at,
            ),
            Self::Unreachable { at, covered } => {
                notes = note("every value it matches is matched here", covered);
                (String::from("no value reaches this pattern"), at)
            }
            Self::OrBinding { name, differs, at } => {
                let name = &program.symbols[name];
                let message = match differs {
                    OrDiffers::Missing => {
                        format!("the first side of `|` binds `{name}`, and this one does not")
                    }
                    OrDiffers::Extra => {
                        format!("this side of `|` binds `{name}`, and the first does not")
                    }
                    OrDiffers::Mutability => {
                        format!("the sides of `|` bind `{name}` as `mut` and not")
                    }
                };
                (message, at)
            }
            Self::PatternTooComplex { at } => (
                String::from("these patterns have too many cases to check"),
                at,
            ),
            Self::TuplePattern { ty, at } => (
                format!(
                    "{} is no tuple, and this pattern matches one",
                    program.ty_phrase(ty)
                ),
                at,
            ),
        };
        told(message, location, notes)
    }
}

/// How a side of `|` differs from the first in a name it binds.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum OrDiffers {
    /// The first side binds it, and this one does not.
    Missing,
    /// This side binds it, and the first does not.
    Extra,
    /// The two sides bind it as `mut` and not.
    Mutability,
}

/// The note of the enum whose variants may grow, which is what a pattern leaves out.
fn grown(grows: Option<Location>) -> Vec<Note> {
    grows.map_or_else(Vec::new, |at| {
        note(
            "this enum is `@non_exhaustive`: another package covers the variants it may gain by `_`",
            at,
        )
    })
}
