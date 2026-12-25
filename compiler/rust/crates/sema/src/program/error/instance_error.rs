use alloc::format;
use alloc::string::String;
use alloc::vec::Vec;

use source::{Diagnostic, Location};

use crate::program::Program;
use crate::program::def::DefId;
use crate::program::entry::Entry;
use crate::program::error::{text_at, told};
use crate::program::instance::InstanceId;
use crate::program::ty::TyId;
use crate::program::types::NODES_MAX;

/// What is wrong with the program as it is built from its `main`: its entry, its instances and their sizes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum InstanceError {
    /// The fields of `ty`, which a member's condition needs to say which they are. `at` is the
    /// struct's name.
    ShapeCycle { ty: TyId, at: Location },
    /// A field, at `at`, by which a value of the type `ty` holds one of its own, or others without
    /// an end: what an impl gives for the associated type it names.
    HoldsItself { ty: TyId, at: Location },
    /// A struct with more bytes than a value has. `at` is its name.
    TooLarge { at: Location },
    /// A value of a type no struct holds, of a function at `at`, that is too large to lay
    /// out: an array of more bytes than a value has.
    ValueTooLarge { ty: TyId, at: Location },
    /// A `main` or a test that takes or returns something no run starts or ends with. `at` is
    /// its name.
    EntrySignature { entry: Entry, at: Location },
    /// A `main` or a test whose error, of the type `ty`, has no text. `at` is its name.
    EntryErrorHidden {
        entry: Entry,
        ty: TyId,
        at: Location,
    },
    /// A `main` or a test whose error, of the type `ty`, is must-close. `at` is its name.
    EntryErrorKept {
        entry: Entry,
        ty: TyId,
        at: Location,
    },
    /// A manifest names its package's executable, and the package has no `fn main`. `at` is the name.
    ExecutableOfNothing { at: Location },
    /// A `fn main` with generic parameters. `at` is its name.
    GenericMain { at: Location },
    /// An instance of a generic function made `INSTANCE_DEPTH_MAX` deep inside others, at
    /// the call that makes it.
    InstanceTooDeep { instance: InstanceId },
    /// An instance of a generic function whose arguments have more than [`NODES_MAX`] nodes, which
    /// the body of `caller` makes at `at`.
    InstanceTooLarge {
        def: DefId,
        caller: InstanceId,
        at: Location,
    },
    /// The call that makes one instance more than a program may have.
    TooManyInstances {
        at: Location,
        /// The most instances the program may have.
        max: usize,
    },
}

impl InstanceError {
    pub(super) fn diagnostic(&self, program: &Program) -> Diagnostic {
        let mut notes = Vec::new();
        let (message, location) = match *self {
            Self::ShapeCycle { ty, at } => (
                format!(
                    "which fields `{}` has hangs on its own fields",
                    program.ty_name(ty)
                ),
                at,
            ),
            Self::HoldsItself { ty, at } => (
                format!(
                    "this field makes `{}` hold itself, by what an `impl` gives for its associated \
                     type",
                    program.ty_name(ty)
                ),
                at,
            ),
            Self::TooLarge { at } => (
                format!(
                    "`{}` is too large: a value has less than 2^63 bytes",
                    text_at(program, at)
                ),
                at,
            ),
            Self::ValueTooLarge { ty, at } => (
                format!(
                    "this function holds a value of {}, which is too large: a value has less \
                     than 2^63 bytes",
                    program.ty_phrase(ty)
                ),
                at,
            ),
            Self::EntrySignature { entry, at } => (
                String::from(match entry {
                    Entry::Main => {
                        "`main` takes the heap, `heap: Heap`, or nothing, and returns nothing, a `u8` \
                         or a `Result` of either"
                    }
                    Entry::Test => {
                        "a test takes the heap, `heap: Heap`, and values made by chance where \
                         `@cases(100)` stands above it, and returns nothing or a `Result` of nothing"
                    }
                }),
                at,
            ),
            Self::EntryErrorHidden { entry, ty, at } => (
                format!(
                    "the error {entry} returns is printed, and {} has no impl of `Show`",
                    program.ty_phrase(ty)
                ),
                at,
            ),
            Self::EntryErrorKept { entry, ty, at } => (
                format!(
                    "the error {entry} returns is dropped once it is printed, and {} is must-close",
                    program.ty_phrase(ty)
                ),
                at,
            ),
            Self::ExecutableOfNothing { at } => (
                String::from(
                    "this names the executable of a program, and the package has no `fn main`",
                ),
                at,
            ),
            Self::GenericMain { at } => (String::from("`main` takes no generic parameters"), at),
            Self::InstanceTooDeep { instance } => {
                program.note_callers(instance, &mut notes);
                let caller = program.callers.get(&instance);
                let at = caller.expect("an instance too deep is called").at;
                let message = format!(
                    "this call makes an instance of `{}` deeper than the {} instances a program \
                     may make inside one another",
                    program.item_name(program.instances[instance].def),
                    Program::INSTANCE_DEPTH_MAX,
                );
                (message, at)
            }
            Self::InstanceTooLarge { def, caller, at } => {
                program.note_callers(caller, &mut notes);
                let message = format!(
                    "this call makes an instance of `{}` whose arguments are written with more \
                     than {NODES_MAX} types",
                    program.item_name(def),
                );
                (message, at)
            }
            Self::TooManyInstances { at, max } => (
                format!(
                    "this call makes an instance of a generic function past the {max} a program \
                     may have",
                ),
                at,
            ),
        };
        told(message, location, notes)
    }
}
