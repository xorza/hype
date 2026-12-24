use alloc::format;
use alloc::string::String;
use alloc::vec::Vec;

use source::{Diagnostic, Location};

use crate::program::Program;
use crate::program::def::DefKind;
use crate::program::entry::Entry;
use crate::program::error::{note, text_at, told};
use crate::program::intrinsic::Intrinsic;
use crate::program::lang::LangItem;

/// What is wrong with a declaration of `core` that the language names.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum LangError {
    /// `@lang(name)` with a name no lang item has. `at` is the name.
    LangUnknown { at: Location },
    /// `@lang(name)` on an item of another kind than the lang item `item`. `at` is the name.
    LangKind { item: LangItem, at: Location },
    /// `@lang(name)` on an item that is not named as the lang item `item`. `at` is the item's
    /// name.
    LangName { item: LangItem, at: Location },
    /// The lang item `item` declared a second time, at `at`, after `first`.
    LangTwice {
        item: LangItem,
        at: Location,
        first: Location,
    },
    /// The lang item `item`, declared at `at`, of another shape than the compiler's.
    LangShape { item: LangItem, at: Location },
    /// The lang item `item`, which what is written at `at` takes as `by` says, and no
    /// package of the program declares.
    LangMissing {
        item: LangItem,
        by: LangUse,
        at: Location,
    },
    /// `@lang` with something else than one name, or a second on one item, or bare on an item
    /// that is no `impl` block. `at` is the marker.
    LangForm { at: Location },
    /// An `@lang` block for a struct or an enum, whose functions its own block holds. `at` is
    /// the type.
    LangImplOfType { at: Location },
    /// An `@lang` block for a type of the language with other parameters than its own, in their
    /// order, or for one that has no functions. `at` is the type.
    LangImplForm { at: Location },
    /// `@intrinsic` on a function the compiler does not supply. `at` is its name.
    UnknownIntrinsic { at: Location },
    /// `@intrinsic` on a function the compiler supplies, of another shape than the one it
    /// takes. `at` is its name.
    IntrinsicShape { intrinsic: Intrinsic, at: Location },
    /// A function marked `@intrinsic` with a body. `at` is the body.
    IntrinsicBody { at: Location },
}

impl LangError {
    pub(super) fn diagnostic(&self, program: &Program) -> Diagnostic {
        let mut notes = Vec::new();
        let (message, location) = match *self {
            Self::LangUnknown { at } => {
                (format!("`{}` names no lang item", text_at(program, at)), at)
            }
            Self::LangKind { item, at } => (
                format!(
                    "`@lang({})` marks {}",
                    item.marker(),
                    match item.kind() {
                        DefKind::Enum => "an enum",
                        DefKind::Struct => "a struct",
                        DefKind::Trait => "a trait",
                        DefKind::Fn => "a function",
                        kind => unreachable!("no lang item is a {kind:?}"),
                    }
                ),
                at,
            ),
            Self::LangName { item, at } => (
                format!(
                    "the item `@lang({})` marks is named `{}`",
                    item.marker(),
                    item.name()
                ),
                at,
            ),
            Self::LangTwice { item, at, first } => {
                notes = note("declared here", first);
                (format!("`{}` is already declared", item.name()), at)
            }
            Self::LangShape { item, at } => (
                format!(
                    "`@lang({})` marks an item of another shape: {}",
                    item.marker(),
                    item.shape()
                ),
                at,
            ),
            Self::LangMissing { item, by, at } => {
                let what = match by {
                    LangUse::Operator => "this operator calls the trait",
                    LangUse::Pattern => "a text is matched by the trait",
                    LangUse::Name => "this names the item",
                    LangUse::Checked => "`checked_from` gives the item",
                    LangUse::Range => "this range is the item",
                    LangUse::Box => "the value of a `Box` is changed by the item",
                    LangUse::Literal => "a literal with a substitution is the item",
                    LangUse::Show => "a number is shown by the item",
                    LangUse::Parse => "a number is read by the item",
                    LangUse::EntryError(Entry::Main) => {
                        "the error `main` returns is printed by the item"
                    }
                    LangUse::EntryError(Entry::Test) => {
                        "the error a test returns is printed by the item"
                    }
                    LangUse::Test => "a run of the tests calls the item",
                };
                (
                    format!(
                        "{what} marked `@lang({})`, which no package of the program declares",
                        item.marker()
                    ),
                    at,
                )
            }
            Self::LangForm { at } => (
                String::from(
                    "an item takes one `@lang(name)`, and an `impl` block of a built-in type \
                     `@lang` alone, or `@lang(integer)`",
                ),
                at,
            ),
            Self::LangImplOfType { at } => (
                String::from(
                    "`@lang` marks a block of a built-in type: the functions of a struct, an enum \
                     or an effect are in a block with no marker",
                ),
                at,
            ),
            Self::LangImplForm { at } => (
                String::from(
                    "a block marked `@lang` is of a float, `bool`, `char`, `Str`, `[T]`, \
                     `Array[T, N]`, `*T` or `*mut T`, with the type's own parameters alone, and one \
                     marked `@lang(integer)` of its one parameter",
                ),
                at,
            ),
            Self::UnknownIntrinsic { at } => (
                format!(
                    "the compiler supplies no function `{}` here: `@intrinsic` marks one it does",
                    text_at(program, at)
                ),
                at,
            ),
            Self::IntrinsicShape { intrinsic, at } => (
                format!(
                    "the compiler supplies `{}` as `{}`",
                    text_at(program, at),
                    intrinsic.form()
                ),
                at,
            ),
            Self::IntrinsicBody { at } => (
                String::from(
                    "a function marked `@intrinsic` has no body: the compiler supplies it",
                ),
                at,
            ),
        };
        told(message, location, notes)
    }
}

/// How what is written takes a lang item.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum LangUse {
    /// An operator, as `+` and `?`, calls the trait's function.
    Operator,
    /// A string literal pattern is compared by the trait's function.
    Pattern,
    /// A name, as `Option` and `Some`, names it.
    Name,
    /// `T.checked_from(x)` gives an `Option`.
    Checked,
    /// `a..b` is a `Range`, and `a..=b` a `RangeInclusive`.
    Range,
    /// The value of a `Box` is changed by it.
    Box,
    /// A literal with substitutions is a `Fmt`.
    Literal,
    /// A number is shown by it.
    Show,
    /// A number is read by it.
    Parse,
    /// The error a `main` or a test returns is printed by it.
    EntryError(Entry),
    /// A run of tests asks it which one to run.
    Test,
}
