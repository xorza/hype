use alloc::format;
use alloc::string::String;
use alloc::vec;
use alloc::vec::Vec;

use collections::index;
use source::{Diagnostic, Location, Note};
use syntax::Safety;

use crate::program::Program;
use crate::program::def::DefId;
use crate::program::error::{FieldsOwner, note, text_at, told};
use crate::program::lang::LangItem;
use crate::program::package::Symbol;
use crate::program::solve::UnmetWhy;
use crate::program::trait_ref::TraitRef;
use crate::program::ty::{TyId, TyKind};
use crate::program::types::NODES_MAX;

/// What is wrong with a trait, or with an `impl` block.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum TraitError {
    /// A method two traits give a type, `first` and `second`, neither its own. `at` is its
    /// name.
    MethodAmbiguous {
        at: Location,
        first: Location,
        second: Location,
    },
    /// A call that a method of the type itself, declared at `own`, fits as a trait's does, the
    /// trait `given_by`'s.
    MethodOwnAndTrait {
        at: Location,
        of: FieldsOwner,
        own: Location,
        given_by: DefId,
    },
    /// An associated type of an impl of a trait that states no type. `at` is its name.
    AssocTypeUnset { at: Location },
    /// An associated type of an impl, at `at`, with a bound or a marker, which are the trait's to
    /// state.
    AssocBoundInImpl { at: Location },
    /// An associated type of a trait, at `at`, that states a type, which each impl does.
    AssocTypeSet { at: Location },
    /// An associated type, at `at`, that an impl gives `ty`, of no size of its own, where the trait
    /// declares it, at `declared`, with no `@unsized`.
    AssocUnsized {
        ty: TyId,
        at: Location,
        declared: Location,
    },
    /// An impl of `IntoIterator`, whose trait is at `at`, that fits a type with the impl of
    /// `Iterator` at `iterator_at`.
    IteratorConverted { at: Location, iterator_at: Location },
    /// An impl for a must-close type, `ty`, of a trait not marked `@must_close`, whose default
    /// bodies may drop it. `at` is the trait written.
    ImplMustClose {
        ty: TyId,
        at: Location,
        trait_at: Location,
    },
    /// An impl for a type of no size of its own, `ty`, of a trait not marked `@unsized`, whose
    /// default bodies may hold one. `at` is the trait written.
    ImplUnsized {
        ty: TyId,
        at: Location,
        trait_at: Location,
    },
    /// An associated type an impl states as a must-close type, `ty`, which a body generic
    /// over the trait may drop. `at` is its name.
    AssocMustClose { ty: TyId, at: Location },
    /// A trait its own bounds lead back to. `at` is its name.
    TraitCycle { at: Location },
    /// An impl of a trait written in neither the trait's module nor that of a struct or an
    /// enum its header names before any bare parameter. `at` is the trait written.
    ImplOrphan { at: Location, trait_at: Location },
    /// A parameter of an impl of a trait that its header does not name, so no use of the
    /// trait tells its argument. `at` is the parameter.
    ImplParamUnused { at: Location },
    /// An impl of a trait whose header some type fits as well as an earlier one's, `first`.
    /// `at` is the trait written.
    ImplOverlap { at: Location, first: Location },
    /// An impl of the trait of an operator that fits a number or a `bool`, which has it from
    /// the compiler. `at` is the trait written.
    ImplOfBuiltin { at: Location },
    /// An impl of a trait, or a block of functions, for a tuple with fields. `at` is the tuple.
    ImplOfTuple { at: Location },
    /// An item of an impl of a trait that the trait does not declare. `at` is its name.
    ImplItemNotInTrait { at: Location, trait_def: DefId },
    /// An item a trait declares with no default, `declared`, missing from an impl of it,
    /// `at`.
    ImplItemMissing { at: Location, declared: DefId },
    /// A function of an impl of a trait whose parameters, own parameters, bounds or result
    /// are not the trait's, with the impl's arguments put in. `at` is its name.
    ImplSignature { at: Location, declared: DefId },
    /// An impl of `Copy` for a type that is no struct and no enum, `ty`, whose copying the
    /// language decides. `at` is the trait written.
    CopyOfBuiltin { ty: TyId, at: Location },
    /// An impl of `Copy` for a must-close type, `ty`. `at` is the trait written.
    CopyOfMustClose { ty: TyId, at: Location },
    /// An impl of `Copy` for a type with a field, `field_at`, of a type that is not copied,
    /// `ty`. `at` is the trait written.
    CopyField {
        ty: TyId,
        at: Location,
        field_at: Location,
    },
    /// A name after a type, `T.Item`, that the traits of two of the type's bounds each declare as
    /// an associated type. `at` is the name.
    AssocOfTwo {
        ty: TyId,
        first: TraitRef,
        second: TraitRef,
        at: Location,
    },
    /// A name after a type, `T.Output`, that no trait of the type's bounds declares as an
    /// associated type. `at` is the name.
    NoAssocType { ty: TyId, at: Location },
    /// A trait a type does not have, `goal`, at `at`: what a bound written at `bound_at` asks
    /// for, where one does, through the steps at `unmet_chains[chain_start..chain_end]`, the
    /// outermost first.
    Unmet {
        goal: TraitRef,
        at: Location,
        bound_at: Option<Location>,
        chain_start: u32,
        chain_end: u32,
        why: UnmetWhy,
    },
    /// An `unsafe impl` of no `unsafe trait`. `at` is its trait, or the block of one of none.
    ImplUnsafe { at: Location },
    /// An impl of an `unsafe trait`, `trait_def`, that is no `unsafe impl`. `at` is its trait.
    ImplSafe { trait_def: DefId, at: Location },
    /// An `unsafe impl` of `Send` or `Sync` for a type, `ty`, that is no struct and no enum.
    ThreadImplOfBuiltin { ty: TyId, at: Location },
    /// A trait after a `+` at the end of a `fn` or a `dyn` type that is neither `Send` nor `Sync`.
    NoThreadMark { at: Location },
    /// An `impl` block with no trait for a struct of another module. `at` is the type
    /// written, and `declared` the struct.
    ImplElsewhere { at: Location, declared: Location },
    /// An `impl` block with no trait for a type of the language: a number, `bool`, `()`,
    /// `Never` or a reference. `at` is the type written.
    ImplBuiltin { ty: TyId, at: Location },
    /// An external function in an `impl` block. `at` is its name.
    ExternInImpl { at: Location },
    /// An impl of `Copy` for `ty`, a struct or an enum with a destructor. `at` is the header.
    CopyOfDestroyed { ty: TyId, at: Location },
    /// An impl of `Destroy` for `ty`, no struct or enum. `at` is the header.
    DestroyOfBuiltin { ty: TyId, at: Location },
    /// An impl of `Destroy` for `ty`, a must-close type. `at` is the header.
    DestroyOfMustClose { ty: TyId, at: Location },
    /// A `dyn` of the trait `dyn_def`, whose function `function`, or one of a trait it
    /// builds on, a table cannot hold, as `why` says.
    NotDynCompatible {
        dyn_def: DefId,
        function: DefId,
        why: DynWhy,
        at: Location,
    },
    /// A struct with a `comptime if` or a `comptime for`, `at`, among its members, and no
    /// generic parameter for one to ask of.
    DerivedOfNothing { at: Location },
    /// A field, named at `at`, by something else than a name or the `name` of a field or a
    /// variant.
    DerivedName { at: Location },
    /// A field of the name another has, `first`, where a member gives it the name.
    DerivedTwice {
        name: Symbol,
        at: Location,
        first: Location,
    },
    /// A function of an impl of a trait written `fn` where the trait's is an `unsafe fn`, or
    /// the other way. `at` is its name.
    ImplSafety {
        declared: Safety,
        at: Location,
        declared_at: Location,
    },
}

impl TraitError {
    pub(super) fn diagnostic(&self, program: &Program) -> Diagnostic {
        let mut notes = Vec::new();
        let (message, location) = match *self {
            Self::MethodAmbiguous { at, first, second } => {
                notes = vec![
                    Note {
                        message: String::from("one trait that gives it"),
                        location: Some(first),
                    },
                    Note {
                        message: String::from("another"),
                        location: Some(second),
                    },
                ];
                let message = format!(
                    "two traits give `{}`: name the one called, `Trait.{}(value)`",
                    text_at(program, at),
                    text_at(program, at)
                );
                (message, at)
            }
            Self::MethodOwnAndTrait {
                at,
                of,
                own,
                given_by,
            } => {
                let name = text_at(program, at);
                let of_trait = program.name(given_by);
                // The type of a slice, an array or a pointer has no name before a dot.
                let own_name = match of {
                    FieldsOwner::Ty(ty)
                        if matches!(
                            program.types[ty],
                            TyKind::Array { .. } | TyKind::Slice(_) | TyKind::Ptr { .. }
                        ) =>
                    {
                        String::new()
                    }
                    FieldsOwner::Ty(ty) => format!("`{}.{name}(value)` or ", program.ty_name(ty)),
                    FieldsOwner::Def(def) | FieldsOwner::Variant { def, .. } => {
                        format!("`{}.{name}(value)` or ", program.name(def))
                    }
                };
                notes = vec![
                    Note {
                        message: String::from("the type's own"),
                        location: Some(own),
                    },
                    Note {
                        message: String::from("the trait that gives another"),
                        location: Some(program.def_location(given_by)),
                    },
                ];
                let message = format!(
                    "{} has its own `{name}`, and `{of_trait}` gives it one: name the one \
                     called, {own_name}`{of_trait}.{name}(value)`",
                    of.phrase(program)
                );
                (message, at)
            }
            Self::AssocTypeUnset { at } => (
                format!(
                    "`{}` of an impl states its type: `type {} = ...`",
                    text_at(program, at),
                    text_at(program, at)
                ),
                at,
            ),
            Self::AssocBoundInImpl { at } => (
                format!(
                    "`{0}` is bounded and marked where its trait declares it, and an impl states its \
                     type alone: `type {0} = ...`",
                    text_at(program, at)
                ),
                at,
            ),
            Self::AssocTypeSet { at } => (
                format!(
                    "each impl states the type `{}` is, and the trait none",
                    text_at(program, at)
                ),
                at,
            ),
            Self::AssocUnsized { ty, at, declared } => {
                notes = note("declared here", declared);
                let message = format!(
                    "{} has no size of its own, and `{}` is no such type: one that may be is \
                     declared `@unsized type`",
                    program.ty_phrase(ty),
                    text_at(program, at)
                );
                (message, at)
            }
            Self::IteratorConverted { at, iterator_at } => {
                notes = note("it is an iterator by this", iterator_at);
                let message = format!(
                    "this impl of `{}` fits an iterator, which is made one by itself: another way \
                     through its values is a method with a name",
                    text_at(program, at)
                );
                (message, at)
            }
            Self::ImplMustClose { ty, at, trait_at } => {
                notes = note("the trait is declared here", trait_at);
                let message = format!(
                    "{} is must-close, and `{}` takes none: a trait that does is marked \
                     `@must_close`",
                    program.ty_phrase(ty),
                    text_at(program, at)
                );
                (message, at)
            }
            Self::ImplUnsized { ty, at, trait_at } => {
                notes = note("the trait is declared here", trait_at);
                let message = format!(
                    "{} has no size of its own, and `{}` takes no such type: a trait that does \
                     is marked `@unsized`",
                    program.ty_phrase(ty),
                    text_at(program, at)
                );
                (message, at)
            }
            Self::AssocMustClose { ty, at } => (
                format!(
                    "`{}` is {}, which is must-close, and a body generic over the trait may drop \
                     it",
                    text_at(program, at),
                    program.ty_phrase(ty)
                ),
                at,
            ),
            Self::TraitCycle { at } => (
                format!(
                    "`{}` is bounded by itself, through its own bounds",
                    text_at(program, at)
                ),
                at,
            ),
            Self::ImplOrphan { at, trait_at } => {
                notes = note("the trait is declared here", trait_at);
                let message = String::from(
                    "an impl of a trait is written in the module of the trait, or of a struct or \
                     an enum its header names before any bare parameter",
                );
                (message, at)
            }
            Self::ImplParamUnused { at } => (
                format!(
                    "`{}` is a parameter of the impl that its header does not name",
                    text_at(program, at)
                ),
                at,
            ),
            Self::ImplOverlap { at, first } => {
                notes = note("the other impl", first);
                let message = format!(
                    "this impl of `{}` overlaps another: some type fits both",
                    text_at(program, at)
                );
                (message, at)
            }
            Self::ImplOfBuiltin { at } => (
                format!(
                    "this impl of `{}` fits a number or a `bool`, which has the trait \
                     from the language",
                    text_at(program, at)
                ),
                at,
            ),
            Self::ImplOfTuple { at } => (
                String::from(
                    "a tuple with fields has no traits and no methods of its own: a struct does",
                ),
                at,
            ),
            Self::ImplItemNotInTrait { at, trait_def } => {
                let what = trait_word(program, trait_def);
                notes = note(
                    &format!("the {what} is declared here"),
                    program.def_location(trait_def),
                );
                (
                    format!("`{}` is no item of the {what}", text_at(program, at)),
                    at,
                )
            }
            Self::ImplItemMissing { at, declared } => {
                notes = note("declared here", program.def_location(declared));
                let lacks = format!("the impl lacks `{}`, which the", program.name(declared));
                // An operation has no default to speak of.
                let message = match program.operation_of(declared) {
                    Some(_) => format!("{lacks} effect declares"),
                    None => format!("{lacks} trait declares with no default"),
                };
                (message, at)
            }
            Self::ImplSignature { at, declared } => {
                notes = note("declared here", program.def_location(declared));
                let of = match program.operation_of(declared) {
                    Some(effect) => trait_word(program, effect),
                    None => "trait",
                };
                let message = format!(
                    "`{}` is not of the shape its {of} declares, with the impl's arguments put in",
                    text_at(program, at)
                );
                (message, at)
            }
            Self::CopyOfBuiltin { ty, at } => (
                format!(
                    "`Copy` is implemented for a struct or an enum: the language decides whether \
                     {} is copied",
                    program.ty_phrase(ty)
                ),
                at,
            ),
            Self::CopyOfMustClose { ty, at } => (
                format!(
                    "{} is must-close, and a must-close value is not copied",
                    program.ty_phrase(ty)
                ),
                at,
            ),
            Self::CopyField { ty, at, field_at } => {
                notes = note("this field", field_at);
                let message = format!(
                    "`Copy` is implemented where every field is copied, and {} is not",
                    program.ty_phrase(ty)
                );
                (message, at)
            }
            Self::AssocOfTwo {
                ty,
                first,
                second,
                at,
            } => (
                format!(
                    "two bounds of {} have an associated type `{}`, {} and {}, and nothing tells which is meant",
                    program.ty_phrase(ty),
                    text_at(program, at),
                    program.trait_name(first),
                    program.trait_name(second),
                ),
                at,
            ),
            Self::NoAssocType { ty, at } => (
                format!(
                    "{} has no associated type `{}` of its bounds",
                    program.ty_phrase(ty),
                    text_at(program, at)
                ),
                at,
            ),
            Self::Unmet {
                goal,
                at,
                bound_at,
                chain_start,
                chain_end,
                why,
            } => {
                for &step in
                    &program.unmet_chains[index::to_usize(chain_start)..index::to_usize(chain_end)]
                {
                    notes.push(program.step_note(step));
                }
                if let Some(bound_at) = bound_at {
                    notes.insert(
                        0,
                        Note {
                            message: String::from("required by this bound"),
                            location: Some(bound_at),
                        },
                    );
                }
                let self_ty = program.self_arg(goal);
                let ty = program.ty_phrase(self_ty);
                let of = program.trait_name(goal);
                let message = match why {
                    UnmetWhy::TooDeep => format!(
                        "finding whether {ty} implements {of} follows more than {} impls",
                        Program::SOLVE_DEPTH_MAX
                    ),
                    UnmetWhy::TooLarge => format!(
                        "finding whether {ty} implements {of} asks it of one written with more \
                         than {NODES_MAX} types",
                    ),
                    UnmetWhy::Uses(effect) => format!(
                        "a closure that uses `{}` does not implement {of}: an operation of the \
                         effect changes what implements it",
                        program.name(effect)
                    ),
                    UnmetWhy::Narrow => format!(
                        "{ty} implements {of} for one reference alone, and a bound that writes a \
                         reference asks it of any"
                    ),
                    UnmetWhy::Open => format!(
                        "whether {ty} implements {of} is not known here: which fields it has, its \
                         arguments say"
                    ),
                    UnmetWhy::MustClose => format!(
                        "{ty} does not implement {of}: a parameter of the impl is given a \
                         must-close type, and is not marked `@must_close`"
                    ),
                    UnmetWhy::Absent => {
                        let is_thread = program.lang.item_of(goal.def);
                        let is_thread = is_thread.and_then(LangItem::thread_trait).is_some();
                        // What such a type hides, it says itself.
                        let says = match program.types[self_ty] {
                            TyKind::Fn(_) | TyKind::Dyn(_) if is_thread => {
                                format!(", as it does not end with `+ {}`", program.name(goal.def))
                            }
                            _ => String::new(),
                        };
                        format!("{ty} does not implement {of}{says}")
                    }
                };
                (message, at)
            }
            Self::ImplUnsafe { at } => (
                String::from("an `unsafe impl` is of an `unsafe trait` alone"),
                at,
            ),
            Self::ImplSafe { trait_def, at } => (
                format!(
                    "`{}` is an `unsafe trait`, implemented by an `unsafe impl`: no check finds that \
                     what it asks holds",
                    program.name(trait_def)
                ),
                at,
            ),
            Self::ThreadImplOfBuiltin { ty, at } => (
                format!(
                    "`Send` and `Sync` are implemented for a struct or an enum: what {} holds \
                     says whether it is so",
                    program.ty_phrase(ty)
                ),
                at,
            ),
            Self::NoThreadMark { at } => (
                String::from("a `fn` or a `dyn` type ends with `+ Send` and `+ Sync` alone"),
                at,
            ),
            Self::ImplElsewhere { at, declared } => {
                notes = note("declared here", declared);
                let message = format!(
                    "the functions of a type or an effect are written in the module that declares \
                     it, and `{}` is declared in another",
                    text_at(program, at)
                );
                (message, at)
            }
            Self::ImplBuiltin { ty, at } => (
                format!(
                    "{} takes a method through a trait alone: an `impl` block with no trait is \
                     for a struct of its own module",
                    program.ty_phrase(ty)
                ),
                at,
            ),
            Self::ExternInImpl { at } => (
                String::from(
                    "an `impl` block holds no external function: the function's name is its C \
                     symbol, which its type's would not be part of",
                ),
                at,
            ),
            Self::CopyOfDestroyed { ty, at } => (
                format!(
                    "{} has a destructor, so it is not copied",
                    program.ty_phrase(ty)
                ),
                at,
            ),
            Self::DestroyOfBuiltin { ty, at } => (
                format!(
                    "a destructor is a struct's or an enum's, not {}'s",
                    program.ty_phrase(ty)
                ),
                at,
            ),
            Self::DestroyOfMustClose { ty, at } => (
                format!(
                    "{} is must-close, so it has no destructor: it is closed by a call written for it",
                    program.ty_phrase(ty)
                ),
                at,
            ),
            Self::NotDynCompatible {
                dyn_def,
                function,
                why,
                at,
            } => {
                notes = note("declared here", program.def_location(function));
                let does = match why {
                    DynWhy::Generic => "has parameters of its own",
                    DynWhy::NoSelf => "takes no `self`",
                    DynWhy::SelfType => "names `Self` past its `self`",
                    DynWhy::Effect => "uses an effect with no `dyn`, compiled for each",
                };
                let message = format!(
                    "`dyn {}` calls its trait's functions through a table, and `{}` {does}",
                    program.name(dyn_def),
                    program.def_path(function)
                );
                (message, at)
            }
            Self::DerivedOfNothing { at } => (
                String::from(
                    "`comptime` in a struct's body asks something of its generic parameters, and \
                     this one has none",
                ),
                at,
            ),
            Self::DerivedName { at } => (
                String::from(
                    "a field is named by a name, or by the `name` of a type's field or variant",
                ),
                at,
            ),
            Self::DerivedTwice { name, at, first } => {
                notes = note("declared here", first);
                (
                    format!("the field `{}` is declared twice", &program.symbols[name]),
                    at,
                )
            }
            Self::ImplSafety {
                declared,
                at,
                declared_at,
            } => {
                notes = note("declared here", declared_at);
                let message = match declared {
                    Safety::Unsafe => {
                        "the trait declares this an `unsafe fn`, and the impl \
                                       writes it `fn`"
                    }
                    Safety::Safe => {
                        "the trait declares this a `fn`, and the impl writes it \
                                     `unsafe fn`"
                    }
                };
                (String::from(message), at)
            }
        };
        told(message, location, notes)
    }
}

/// Why a table of a `dyn` cannot hold a function of its trait, as Rust's dyn compatibility
/// rules say
/// ([reference: dyn compatibility](https://doc.rust-lang.org/reference/items/traits.html#dyn-compatibility)).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum DynWhy {
    /// It has parameters of its own, a table a slot for each of their arguments.
    Generic,
    /// It takes no `self`, which a call through a `dyn` is given.
    NoSelf,
    /// It names `Self` past its `self`, which a `dyn` hides.
    SelfType,
    /// It uses an effect as no `dyn`, compiled for each implementation.
    Effect,
}

/// What a message calls the trait or the effect `def`.
fn trait_word(program: &Program, def: DefId) -> &'static str {
    if program.is_effect(def) {
        "effect"
    } else {
        "trait"
    }
}
