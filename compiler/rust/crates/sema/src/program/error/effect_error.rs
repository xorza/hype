use alloc::format;
use alloc::string::String;
use alloc::vec::Vec;

use source::{Diagnostic, Location};

use crate::program::Program;
use crate::program::def::DefId;
use crate::program::entry::Entry;
use crate::program::error::{note, told};
use crate::program::package::Symbol;

/// What is wrong with an effect, an implementation of one, or a `uses`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum EffectError {
    /// The default of an effect that is not there in each build the effect is. `at` is its marker.
    WhenOfDefault { at: Location },
    /// An effect of a `uses` list passed in no way its place takes, as `why` says.
    EffectForm { why: EffectFormWhy, at: Location },
    /// An effect a `uses` list names twice. `at` is the second.
    EffectTwice { at: Location },
    /// A function of an effect that every implementation cannot be called with, or one of an
    /// implementation that declares an effect.
    OperationForm { why: OperationWhy, at: Location },
    /// What an `impl` block of an effect cannot have.
    EffectBlock { why: EffectBlockWhy, at: Location },
    /// `@default` on something else than an impl of an effect for a struct with no fields.
    DefaultForm { at: Location },
    /// A second impl of an effect marked `@default`.
    DefaultTwice { at: Location, first: Location },
    /// `dyn` of an effect that is no type of a value, or its name written as a reference to one.
    EffectDyn {
        effect: DefId,
        why: EffectDynWhy,
        at: Location,
    },
    /// A call at `at` of `callee`, which uses `effect`, in code of `user` that does not.
    EffectUndeclared {
        effect: DefId,
        callee: EffectCallee,
        user: EffectUser,
        at: Location,
    },
    /// A `main` or a test uses an effect no impl of which is marked `@default`. `at` is its
    /// name.
    EntryEffect {
        entry: Entry,
        effect: DefId,
        at: Location,
    },
    /// A `main` or a test uses an effect as a `dyn`. `at` is its name.
    EntryDyn {
        entry: Entry,
        effect: DefId,
        at: Location,
    },
    /// An argument of an operation of `effect`, called at `at`, that may call the operation's
    /// own implementation as it runs.
    OperationReached {
        effect: DefId,
        held: EffectHeld,
        at: Location,
    },
    /// An implementation of `effect`, given to a `with` at `at`, that may call another
    /// effect's as an operation of it runs.
    ImplementationReaches {
        effect: DefId,
        held: EffectHeld,
        at: Location,
    },
    /// A call at `at` that may ask an implementation of `effect` of whoever calls `user`, which does not
    /// declare the effect: through what its parameter `name` holds, or through a value of a type
    /// parameter's type.
    AskedOutside {
        effect: DefId,
        name: Option<Symbol>,
        user: DefId,
        at: Location,
    },
    /// A call at `at` in a closure that may ask an implementation of `effect` through its parameter
    /// `name`, which whoever calls the closure gives: its `fn` type does not declare the effect.
    AskedOfCaller {
        effect: DefId,
        name: Symbol,
        at: Location,
    },
}

impl EffectError {
    pub(super) fn diagnostic(&self, program: &Program) -> Diagnostic {
        let mut notes = Vec::new();
        let (message, location) = match *self {
            Self::WhenOfDefault { at } => (
                String::from(
                    "the default of an effect is there wherever the effect is: its type takes no \
                     condition of its own",
                ),
                at,
            ),
            Self::EffectForm { why, at } => (
                String::from(match why {
                    EffectFormWhy::Extern => {
                        "an external function is passed no implementation, and names its effect \
                         alone, as `uses Out`"
                    }
                    EffectFormWhy::FnTy => {
                        "the effect of a `fn` type is a `dyn`, `uses dyn Out`, as its code is \
                         reached through a table"
                    }
                }),
                at,
            ),
            Self::EffectTwice { at } => (String::from("this effect is already in the list"), at),
            Self::OperationForm { why, at } => (
                String::from(match why {
                    OperationWhy::NoSelf => "an operation of an effect takes `self`",
                    OperationWhy::ByValue => {
                        "an operation of an effect takes `self` by reference, as the \
                         implementation is there for the next one"
                    }
                    OperationWhy::Generic => {
                        "an operation of an effect takes no generic parameters, as a table holds \
                         one function for it"
                    }
                    OperationWhy::SelfType => {
                        "an operation of an effect names `Self` in its `self` alone, as whoever \
                         calls it does not know the implementation"
                    }
                    OperationWhy::Body => {
                        "an operation of an effect has no body: each implementation gives its own"
                    }
                    OperationWhy::Uses => "an operation of an effect declares no effect",
                }),
                at,
            ),
            Self::EffectBlock { why, at } => (
                String::from(match why {
                    EffectBlockWhy::Generic => {
                        "an `impl` block of an effect takes no generic parameters: each of its \
                         functions has its own"
                    }
                    EffectBlockWhy::SelfName => {
                        "an `impl` block of an effect has no `Self`: a function that takes one is \
                         an operation, which the effect declares"
                    }
                }),
                at,
            ),
            Self::DefaultForm { at } => (
                String::from(
                    "`@default` marks an impl of an effect for a struct with no fields and no \
                     generic parameters, which a program starts with",
                ),
                at,
            ),
            Self::DefaultTwice { at, first } => {
                notes = note("the first is here", first);
                (
                    String::from("the effect already has a default implementation"),
                    at,
                )
            }
            Self::EffectDyn { effect, why, at } => {
                let effect = program.name(effect);
                let message = match why {
                    EffectDynWhy::Changed => format!(
                        "an operation of `{effect}` changes its implementation, so nothing refers \
                         to one beside the effect"
                    ),
                    EffectDynWhy::Behind => format!(
                        "`dyn {effect}` stands behind a `&`, as what is in force for an effect is \
                         lent"
                    ),
                    EffectDynWhy::Marked => {
                        format!("`dyn {effect}` is `Send` and `Sync` with no mark")
                    }
                };
                (message, at)
            }
            Self::EffectUndeclared {
                effect,
                callee,
                user,
                at,
            } => {
                let callee = match callee {
                    EffectCallee::Function(callee) => format!("`{}`", program.item_name(callee)),
                    EffectCallee::Fn => String::from("this `fn`"),
                    EffectCallee::Reference => String::from("a reference to its implementation"),
                };
                let effect = program.name(effect);
                let message = match user {
                    EffectUser::Function(user) => format!(
                        "`{}` does not declare `{effect}`, which {callee} uses",
                        program.item_name(user)
                    ),
                    EffectUser::Comptime => format!(
                        "{callee} uses `{effect}`, and what is computed as the program is \
                         compiled has no effects"
                    ),
                };
                (message, at)
            }
            Self::EntryEffect { entry, effect, at } => (
                format!(
                    "{entry} uses `{0}`, and no impl of `{0}` is marked `@default`, which the \
                     program would start with",
                    program.name(effect)
                ),
                at,
            ),
            Self::EntryDyn { entry, effect, at } => (
                format!(
                    "{entry} starts with one implementation of `{0}`, and uses it as \
                     `impl {0}`",
                    program.name(effect)
                ),
                at,
            ),
            Self::OperationReached { effect, held, at } => {
                let effect = program.name(effect);
                let what = match held {
                    EffectHeld::Used => format!("what is passed here uses `{effect}`"),
                    EffectHeld::Unknown(name) => format!(
                        "what `{}` holds may be a closure that uses `{effect}`",
                        &program.symbols[name]
                    ),
                    EffectHeld::Param => {
                        format!("a value of a type parameter may be a closure that uses `{effect}`")
                    }
                };
                (
                    format!(
                        "{what}, and an operation of `{effect}` changes its implementation as \
                         it runs"
                    ),
                    at,
                )
            }
            Self::ImplementationReaches { effect, held, at } => {
                let effect = program.name(effect);
                let what = match held {
                    EffectHeld::Used => String::from("this holds what uses an effect"),
                    EffectHeld::Unknown(name) => {
                        format!("what `{}` holds may use an effect", &program.symbols[name])
                    }
                    EffectHeld::Param => {
                        String::from("a value of a type parameter may use an effect")
                    }
                };
                (
                    format!("{what}, and an implementation of `{effect}` uses none"),
                    at,
                )
            }
            Self::AskedOutside {
                effect,
                name,
                user,
                at,
            } => {
                let effect = program.name(effect);
                let what = match name {
                    Some(name) => format!("what `{}` holds", &program.symbols[name]),
                    None => String::from("a value of a type parameter"),
                };
                (
                    format!(
                        "`{}` does not declare `{effect}`, and {what} may ask its caller's, which no \
                         `with` replaces",
                        program.item_name(user)
                    ),
                    at,
                )
            }
            Self::AskedOfCaller { effect, name, at } => {
                let effect = program.name(effect);
                let name = &program.symbols[name];
                (
                    format!(
                        "the `fn` type of this closure does not declare `dyn {effect}`, and what \
                         `{name}` holds may ask its caller's"
                    ),
                    at,
                )
            }
        };
        told(message, location, notes)
    }
}

/// Why an effect is not written as a `uses` list of its kind has it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum EffectFormWhy {
    /// An external function's is a `dyn`, and it is passed none.
    Extern,
    /// A `fn` type's is no `dyn`.
    FnTy,
}

/// Why `dyn` of an effect is no type.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum EffectDynWhy {
    /// An operation of the effect changes its implementation.
    Changed,
    /// It stands behind no `&`.
    Behind,
    /// It has a mark, `+ Send`, which it is without one.
    Marked,
}

/// Why a function of an effect is no operation.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum OperationWhy {
    /// It takes no `self`.
    NoSelf,
    /// It takes `self` by value, which would end the implementation.
    ByValue,
    /// It has generic parameters of its own.
    Generic,
    /// It names `Self` past its `self`.
    SelfType,
    /// It has a body.
    Body,
    /// It declares an effect.
    Uses,
}

/// What an `impl` block of an effect cannot have.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum EffectBlockWhy {
    /// Generic parameters of its own.
    Generic,
    /// A `Self`.
    SelfName,
}

/// What code that uses an effect it does not declare is of.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum EffectUser {
    Function(DefId),
    /// A comptime value.
    Comptime,
}

/// What a call that uses an effect calls.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum EffectCallee {
    Function(DefId),
    /// A `fn`, whose type names the effect.
    Fn,
    /// The effect's name where a value is: a reference to what is in force.
    Reference,
}

/// What an operation, or an implementation, holds of an effect's implementation.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum EffectHeld {
    /// A closure that uses it.
    Used,
    /// What the parameter or the captures of this name refer to, which may hold a closure
    /// that uses it.
    Unknown(Symbol),
    /// A value of a type parameter, which may be such a closure.
    Param,
}
