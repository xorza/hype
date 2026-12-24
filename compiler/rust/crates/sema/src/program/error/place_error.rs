use alloc::format;
use alloc::string::String;
use alloc::vec::Vec;

use source::{Diagnostic, Location};

use crate::program::Program;
use crate::program::error::{note, text_at, told};
use crate::program::package::Symbol;
use crate::program::ty::{TyId, TyKind};

/// What is wrong with what a body does to a place: a change, a move, or a value that is not closed.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum PlaceError {
    /// A part moved out of a value of `ty`, which has a destructor, or ended by itself. `at`
    /// is the place.
    MoveOutOfDestroyed { ty: TyId, at: Location },
    /// An assignment to what is not declared `mut`. `at` is what is assigned to.
    NotMutable {
        name: Symbol,
        at: Location,
        declared: Location,
    },
    /// An assignment to what is no binding and no field of one.
    NotAPlace { at: Location },
    /// What is reached through a `&` or a `*T`, assigned to or lent as `&mut`.
    BehindShared { through: Through, at: Location },
    /// A place given away by its bare name, of a type that is not copied.
    NotCopyable { ty: TyId, at: Location },
    /// What is reached through a reference or a pointer, given away or taken, of a type
    /// that is not copied.
    MoveOutOfReference { through: Through, at: Location },
    /// What is reached through a reference, ended by `.move()` or `.drop()`, whatever its type.
    EndBehindReference { through: Through, at: Location },
    /// A value of an array or a slice, of a type that is not copied, moved out of it.
    MoveOutOfIndex { at: Location },
    /// A value of an array or a slice ended by `.move()` or `.drop()`, whatever its type.
    EndOfIndex { at: Location },
    /// A slice given as a value, which a reference alone reaches.
    SliceValue { at: Location },
    /// A `dyn`, of the type `ty`, given as a value, which a reference alone reaches.
    DynValue { ty: TyId, at: Location },
    /// What a closure captures, moved out of it where its function does not own it, as
    /// `why` says.
    MoveOutOfCapture {
        name: Symbol,
        why: CaptureWhy,
        at: Location,
    },
    /// A binding a closure captures, `name`, changed by a closure taken as `&fn`, which
    /// changes nothing it holds.
    ClosureChanges { name: Symbol, at: Location },
    /// A closure that changes what it captured, taken at `at` as one that does not.
    ClosureLentChanges { at: Location },
    /// A closure that gives away what it captured, lent at `at`.
    ClosureLentOnce { at: Location },
    /// A must-close value, of the type `ty`, that a closure takes for its own at `at`, which it
    /// would leave open where it is never called.
    CaptureMustClose { ty: TyId, at: Location },
    /// `.move()` of a value in no place: `at` is the value.
    MoveOfValue { at: Location },
    /// A place read, lent, moved or assigned a part of where it may hold no value: `moved` is
    /// what was moved out of it, where that is written. The two are one place where a turn of
    /// a loop moves what an earlier turn moved.
    UseAfterMove { at: Location, moved: Location },
    /// An assignment to what a reference or a pointer refers to, of `ty`, a type of no size of
    /// its own.
    UnsizedAssigned { ty: TyId, at: Location },
    /// `.drop()` of a must-close value, which ends only by being taken apart.
    DropMustClose { ty: TyId, at: Location },
    /// `&f` of a `fn` held by value. `at` is the reference.
    LendsOwnedFn { at: Location },
    /// `*x` of an `&Str`. `at` is all of it.
    StrValue { at: Location },
    /// `x.move` with no call. `at` is all of it.
    MoveUncalled { at: Location },
    /// A must-close value that may end where it is not closed: `name` is the binding it is
    /// or is a part of, where it is one, and `at` where it ends.
    NotClosed { name: Option<Symbol>, at: Location },
}

impl PlaceError {
    pub(super) fn diagnostic(&self, program: &Program) -> Diagnostic {
        let mut notes = Vec::new();
        let (message, location) = match *self {
            Self::MoveOutOfDestroyed { ty, at } => (
                format!(
                    "{} has a destructor, which runs on the whole value, so no part of it is moved out",
                    program.ty_phrase(ty)
                ),
                at,
            ),
            Self::NotMutable { name, at, declared } => {
                notes = note("declared here", declared);
                (
                    format!("`{}` is not declared `mut`", &program.symbols[name]),
                    at,
                )
            }
            Self::NotAPlace { at } => (String::from("this cannot be assigned to"), at),
            Self::BehindShared { through, at } => (
                String::from(match through {
                    Through::Reference => {
                        "this is behind a `&`, and only a `&mut` changes what it refers to"
                    }
                    Through::Pointer => {
                        "this is behind a `*T`, and only a `*mut T` changes what it points to"
                    }
                }),
                at,
            ),
            Self::NotCopyable { ty, at } if matches!(program.types[ty], TyKind::Closure(_)) => (
                String::from(
                    "a closure is not copyable: `&` lends it, and `.move()` gives it away",
                ),
                at,
            ),
            Self::NotCopyable { ty, at } => (
                format!(
                    "{} is not copyable: `.move()` gives it away",
                    program.ty_phrase(ty)
                ),
                at,
            ),
            Self::MoveOutOfReference { through, at } => (
                format!(
                    "this is behind {}, and what is not copyable is not moved out of one",
                    through.phrase()
                ),
                at,
            ),
            Self::EndBehindReference { through, at } => (
                format!(
                    "`.move()` and `.drop()` end a place, and this one is behind {}",
                    through.phrase()
                ),
                at,
            ),
            Self::MoveOutOfIndex { at } => (
                String::from(
                    "this is a value of an array, and what is not copyable is not moved out of \
                     one",
                ),
                at,
            ),
            Self::EndOfIndex { at } => (
                String::from("a value of an array is not ended by itself: the array is"),
                at,
            ),
            Self::SliceValue { at } => (
                String::from("a slice is reached through a reference alone, as `&a[i..j]`"),
                at,
            ),
            Self::DynValue { ty, at } => (
                format!(
                    "{} is reached through a reference alone, and a function that takes `self` \
                     by value is not called through one",
                    program.ty_phrase(ty)
                ),
                at,
            ),
            Self::MoveOutOfCapture { name, why, at } => {
                let name = &program.symbols[name];
                let message = match why {
                    CaptureWhy::ByReference => format!(
                        "the closure captures `{name}` by reference, and what is not copyable is \
                         not moved out of one: `move` captures it by value"
                    ),
                    CaptureWhy::CalledAgain => format!(
                        "the closure moves `{name}` out, so it is called once: it is taken as \
                         `fn`, not `&fn` or `&mut fn`"
                    ),
                };
                (message, at)
            }
            Self::ClosureChanges { name, at } => (
                format!(
                    "the closure changes `{}`, and is taken as `&fn`, which changes nothing: \
                     `&mut fn` does",
                    &program.symbols[name]
                ),
                at,
            ),
            Self::ClosureLentChanges { at } => (
                String::from(
                    "this closure changes what it captured, and is taken as one that changes \
                     nothing: `&mut` lends it, as a `&mut fn`",
                ),
                at,
            ),
            Self::ClosureLentOnce { at } => (
                String::from(
                    "this closure gives away what it captured, so it is called once: `.move()` \
                     gives it, as a `fn`",
                ),
                at,
            ),
            Self::CaptureMustClose { ty, at } => (
                format!(
                    "{} is must-close, and a closure that takes it may never be called: it is \
                         lent to the closure, or given as an argument of its call",
                    program.ty_phrase(ty)
                ),
                at,
            ),
            Self::MoveOfValue { at } => (
                String::from("this value is in no place, and is given away without `.move()`"),
                at,
            ),
            Self::UseAfterMove { at, moved } => {
                let how = if at == moved {
                    "moved here, in an earlier turn of the loop"
                } else {
                    "moved here"
                };
                notes = note(how, moved);
                let message = format!(
                    "`{}` was moved, and holds no value here",
                    text_at(program, moved)
                );
                (message, at)
            }
            Self::UnsizedAssigned { ty, at } => (
                format!(
                    "a `{}` behind a reference is not replaced: how much it takes there is not known",
                    program.ty_name(ty)
                ),
                at,
            ),
            Self::DropMustClose { ty, at } => (
                format!(
                    "{} is must-close: it ends by being closed, and `.drop()` does not close it",
                    program.ty_phrase(ty)
                ),
                at,
            ),
            Self::LendsOwnedFn { at } => (
                String::from(
                    "a `fn` held by value is called once, and is not lent: a `&fn` is called any \
                     number of times",
                ),
                at,
            ),
            Self::StrValue { at } => (
                String::from("a `Str` is reached through a reference alone, as `&text[i..j]`"),
                at,
            ),
            Self::MoveUncalled { at } => (
                format!("`move` is called: `{}()`", text_at(program, at)),
                at,
            ),
            Self::NotClosed { name, at } => {
                let what = match name {
                    Some(name) => format!("`{}`", &program.symbols[name]),
                    None => String::from("this value"),
                };
                (
                    format!("{what} is must-close, and is neither closed nor passed on here"),
                    at,
                )
            }
        };
        told(message, location, notes)
    }
}

/// What a place that is not the body's own is reached through.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Through {
    Reference,
    Pointer,
}

impl Through {
    const fn phrase(self) -> &'static str {
        match self {
            Self::Reference => "a reference",
            Self::Pointer => "a pointer",
        }
    }
}

/// Why what a closure captures is not moved out of it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum CaptureWhy {
    /// It holds a reference to the binding, written without `move`.
    ByReference,
    /// It holds the value, but is taken as `&fn` or `&mut fn`, so it may be called again.
    CalledAgain,
}
