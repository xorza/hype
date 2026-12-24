use alloc::format;
use alloc::string::String;
use alloc::vec::Vec;

use collections::index;
use source::{Diagnostic, Location};

use crate::program::Program;
use crate::program::audience::Audience;
use crate::program::condition::ConditionId;
use crate::program::def::{DefId, DefKind};
use crate::program::error::{note, text_at, told};
use crate::program::generic_param::GenericKind;
use crate::program::package::Symbol;
use crate::program::ty::TyId;
use crate::program::types::NODES_MAX;

/// What is wrong with a declaration, or with a name or a type as it is written.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum ResolveError {
    /// A `let` or a `mut` outside a function.
    GlobalBinding { at: Location },
    /// A declaration of a name the language declares. `at` is the name.
    ReservedName { at: Location },
    /// A second declaration of a name among those declared together: the items and the
    /// `use`s of a module, the fields of a struct, the parameters of a function. `at` is the
    /// name.
    Redeclared { at: Location, first: Location },
    /// A field of a type that names `Fmt`, written at `at`.
    FmtField { at: Location },
    /// A `use` whose path leads to no module and no item of one.
    UnresolvedPath { at: Location },
    /// A name nothing declares. `at` is the name.
    Unresolved { at: Location },
    /// A name used where it is not seen: `seen` tells who sees it. `at` is the name.
    Unseen {
        at: Location,
        declared: Location,
        seen: Audience,
    },
    /// A name used where the condition of what it names, `needed`, is not known to hold. `at` is
    /// the name.
    NotKnownThere {
        at: Location,
        declared: Location,
        needed: ConditionId,
    },
    /// A condition of an impl of a trait, or of an item of a trait or of such an impl.
    WhenOfPart { at: Location },
    /// What the language names in every build, under a condition. `at` is its name.
    WhenOfLanguage { at: Location },
    /// The field `name`, used where it is not seen at something else than its name.
    UnseenField {
        name: Symbol,
        at: Location,
        declared: Location,
        seen: Audience,
    },
    /// A type, trait or effect that `seen` sees, named in what `audience`, which is more, sees.
    /// `at` is the name.
    SeenByFewer {
        at: Location,
        declared: Location,
        seen: Audience,
        audience: Audience,
    },
    /// `pub(parent)` in a module with none above it. `at` is the `pub`.
    ParentAtTop { at: Location },
    /// `Self` outside every `impl` block.
    SelfOutsideImpl { at: Location },
    /// A parameter named `self` in an `impl` block that is no receiver: not the first, where
    /// `at` is its name, or of another type than the block's or a reference to it, where
    /// `at` is its type.
    Receiver { at: Location },
    /// A name, or what is written in its place, that is of another kind.
    Expected { what: Expected, at: Location },
    /// A field of a `@layout(c)` struct whose type C lays out otherwise, or not at all. `at`
    /// is its type.
    LayoutField { at: Location },
    /// `...` on a function of the program's own. `at` is the `...`.
    VariadicOwn { at: Location },
    /// `@inline`, `@cold` or `@deprecated` written twice on one item.
    WrittenTwice { at: Location, first: Location },
    /// An `unsafe` block or an `extern` function in a package that does not allow them.
    UnsafeRefused { at: Location },
    /// An `extern` function declared without `unsafe`. `at` is its `extern`.
    SafeExtern { at: Location },
    /// A function with no body that is not `extern`. `at` is its name.
    MissingBody { at: Location },
    /// An `extern` function with a body. `at` is the body.
    ExternBody { at: Location },
    /// A struct that holds itself by value. `at` is the field's type that closes the circle.
    Cycle { def: DefId, at: Location },
    /// A type an `extern` function does not take or return. `at` is the type.
    ExternType { at: Location },
    /// Generic arguments written for what takes none.
    NotGeneric { at: Location },
    /// Generic arguments of `def`, a struct's, an enum's or a function's, written more than
    /// it has parameters, or fewer than it has with no default: `found` of them.
    GenericArgCount {
        def: DefId,
        found: u32,
        at: Location,
    },
    /// The argument of a value parameter of the type `ty` written as something else than
    /// an integer literal of the type, a value parameter of it, or a comptime value of it.
    ValueArg { ty: TyId, at: Location },
    /// A must-close type, `ty`, as the argument of a type parameter, `param` of `def`, with
    /// no `@must_close`, which may drop it.
    MustCloseArg { ty: TyId, of: ArgOf, at: Location },
    /// An argument, `ty`, of a type parameter with no `@unsized` or of an array's values,
    /// whose values have no size the type states.
    UnsizedArg { ty: TyId, of: ArgOf, at: Location },
    /// A value of no size its type, `ty`, states, held where the type is written at `at`.
    UnsizedValue { ty: TyId, at: Location },
    /// `Array` with other than a type and a length, at `at`: `found` arguments.
    ArrayArgs { found: u32, at: Location },
    /// A type parameter's default that needs itself to be read.
    DefaultCycle { at: Location },
    /// A name for a type that the type needs, `def`, declared at `at`.
    TypeNameCycle { def: DefId, at: Location },
    /// A `comptime` binding of a body that names a type written out.
    TypeNameInBody { at: Location },
    /// A default given to a function's or an `impl` block's type parameter.
    DefaultRefused { at: Location },
    /// A parameter without a default after one with one, `default`.
    DefaultNotLast { at: Location, default: Location },
    /// A value parameter whose type is no integer type. `at` is the type.
    ValueParamType { at: Location },
    /// An expression whose type has more than [`NODES_MAX`] nodes.
    TypeTooLarge { at: Location },
    /// A field of a variant written `pub`: a variant's fields are seen where its enum is.
    PubInVariant { at: Location },
}

impl ResolveError {
    pub(super) fn diagnostic(&self, program: &Program) -> Diagnostic {
        let mut notes = Vec::new();
        let (message, location) = match *self {
            Self::GlobalBinding { at } => (
                String::from(
                    "a binding outside a function is `comptime`: a program has no global state",
                ),
                at,
            ),
            Self::ReservedName { at } => (
                format!(
                    "`{}` is the language's name, and a program cannot declare it",
                    text_at(program, at)
                ),
                at,
            ),
            Self::Redeclared { at, first } => {
                notes = note("declared here", first);
                (
                    format!("`{}` is already declared", text_at(program, at)),
                    at,
                )
            }
            Self::FmtField { at } => (
                String::from(
                    "a `Fmt` refers to the values of its literal and is held in no field: a \
                     `String` keeps the text",
                ),
                at,
            ),
            Self::UnresolvedPath { at } => (String::from("no module or item is at this path"), at),
            Self::Unresolved { at } => (format!("`{}` is not declared", text_at(program, at)), at),
            Self::Unseen { at, declared, seen } => {
                notes = note("declared here", declared);
                let message = format!("`{}` {}", text_at(program, at), private_to(program, seen));
                (message, at)
            }
            Self::NotKnownThere {
                at,
                declared,
                needed,
            } => {
                notes = note("declared here", declared);
                let needed = program.conditions.text(needed);
                (
                    format!(
                        "`{}` is there only where `{needed}` holds, which is not known here",
                        text_at(program, at)
                    ),
                    at,
                )
            }
            Self::WhenOfPart { at } => (
                String::from(
                    "an impl of a trait is there where the trait and the type are, and an item of a \
                     trait where the trait is: none takes a condition",
                ),
                at,
            ),
            Self::WhenOfLanguage { at } => (
                format!(
                    "`{}` is there in every build, as the language names it, and takes no \
                     condition",
                    text_at(program, at)
                ),
                at,
            ),
            Self::UnseenField {
                name,
                at,
                declared,
                seen,
            } => {
                notes = note("declared here", declared);
                let private = private_to(program, seen);
                (
                    format!("the field `{}` {private}", &program.symbols[name]),
                    at,
                )
            }
            Self::SeenByFewer {
                at,
                declared,
                seen,
                audience,
            } => {
                notes = note("declared here", declared);
                let message = format!(
                    "`{}` {}, and {} names it",
                    text_at(program, at),
                    private_to(program, seen),
                    match audience {
                        Audience::Module => unreachable!("a module's own names whatever it sees"),
                        Audience::Under(_) => "what is `pub(parent)`",
                        Audience::Package => "what is `pub`",
                        Audience::Everyone => "what is `export`",
                    }
                );
                (message, at)
            }
            Self::ParentAtTop { at } => (
                String::from("no module is above this one, so `pub(parent)` is `pub`: write that"),
                at,
            ),
            Self::SelfOutsideImpl { at } => (
                String::from("`Self` is the type of an `impl` block, and this is in none"),
                at,
            ),
            Self::Receiver { at } => (
                String::from(
                    "`self` is a method's first parameter, and a `Self`, a `&Self` or a \
                     `&mut Self`",
                ),
                at,
            ),
            Self::Expected { what, at } => {
                let what = match what {
                    Expected::Type => "a type",
                    Expected::Value => "a value",
                    Expected::Function => "a function",
                    Expected::Trait => "a trait",
                    Expected::Effect => "an effect",
                    Expected::TraitOrEffect => "a trait or an effect",
                };
                (format!("expected {what}"), at)
            }
            Self::LayoutField { at } => (
                String::from(
                    "a field of a `@layout(c)` struct is a number, `bool`, a raw pointer to a type with a size, an array of them or a `@layout(c)` struct",
                ),
                at,
            ),
            Self::VariadicOwn { at } => (
                String::from("only an `extern` function takes more arguments, past `...`"),
                at,
            ),
            Self::WrittenTwice { at, first } => {
                notes = note("the first is here", first);
                (format!("`{}` is written twice", text_at(program, at)), at)
            }
            Self::UnsafeRefused { at } => (
                String::from(
                    "this package does not allow unsafe code: its manifest has no `unsafe = true`",
                ),
                at,
            ),
            Self::SafeExtern { at } => (
                String::from("an external function is written `unsafe extern fn`"),
                at,
            ),
            Self::MissingBody { at } => (String::from("this function has no body"), at),
            Self::ExternBody { at } => (String::from("an `extern` function has no body"), at),
            Self::Cycle { def, at } => (
                format!(
                    "this field makes `{}` hold itself",
                    &program.symbols[program.defs[def].name]
                ),
                at,
            ),
            Self::ExternType { at } => (
                String::from(
                    "an `extern` function takes and returns only numbers, `bool` and raw pointers",
                ),
                at,
            ),
            Self::NotGeneric { at } => (String::from("this takes no generic arguments"), at),
            Self::GenericArgCount { def, found, at } => {
                // A trait's `Self`, and an effect's, is no argument written.
                let first = u32::from(matches!(
                    program.defs[def].kind,
                    DefKind::Trait | DefKind::Effect
                ));
                let params =
                    &program.generic_params[index::to_usize(program.generics[def].start + first)
                        ..index::to_usize(
                            program.generics[def].start + program.written_generic_count(def),
                        )];
                let most = params.len();
                let least = params
                    .iter()
                    .take_while(|param| {
                        !matches!(
                            param.kind,
                            GenericKind::Ty {
                                default: Some(_),
                                ..
                            }
                        )
                    })
                    .count();
                let takes = match (least, most) {
                    (1, 1) => String::from("1 generic argument"),
                    (least, most) if least == most => format!("{most} generic arguments"),
                    (least, most) => format!("{least} to {most} generic arguments"),
                };
                let written = match found {
                    1 => String::from("1 is written"),
                    found => format!("{found} are written"),
                };
                let name = program.item_name(def);
                (format!("`{name}` takes {takes}, and {written}"), at)
            }
            Self::ValueArg { ty, at } => (
                format!(
                    "expected a `{}`: an integer literal, a value parameter of the type, or a \
                     comptime value of it",
                    program.ty_name(ty)
                ),
                at,
            ),
            Self::MustCloseArg {
                ty,
                of: ArgOf::Param { def, name },
                at,
            } => (
                format!(
                    "{} is must-close, and `{}` of `{}` takes no must-close type: a parameter \
                     marked `@must_close` does",
                    program.ty_phrase(ty),
                    &program.symbols[name],
                    program.item_name(def),
                ),
                at,
            ),
            Self::MustCloseArg {
                ty,
                of: ArgOf::Element,
                at,
            } => (
                format!(
                    "{} is must-close, and an array holds no must-close values: no pattern \
                     takes one apart",
                    program.ty_phrase(ty),
                ),
                at,
            ),
            Self::UnsizedArg {
                ty,
                of: ArgOf::Param { def, name },
                at,
            } => (
                format!(
                    "{} has no size of its own, and `{}` of `{}` takes no such type: a \
                     parameter marked `@unsized` does",
                    program.ty_phrase(ty),
                    &program.symbols[name],
                    program.item_name(def),
                ),
                at,
            ),
            Self::UnsizedArg {
                ty,
                of: ArgOf::Element,
                at,
            } => (
                format!(
                    "{} has no size of its own, and an array's values each have one: it holds \
                     references to such values",
                    program.ty_phrase(ty),
                ),
                at,
            ),
            Self::UnsizedValue { ty, at } => (
                format!(
                    "{} has no size of its own, so it is held behind a reference or a pointer",
                    program.ty_phrase(ty),
                ),
                at,
            ),
            Self::ArrayArgs { found, at } => (
                format!(
                    "`Array` takes the type of its values and their number, as `Array[u8, 64]`, \
                     and {found} {} written",
                    if found == 1 { "is" } else { "are" }
                ),
                at,
            ),
            Self::DefaultCycle { at } => (String::from("this default needs itself"), at),
            Self::TypeNameCycle { def, at } => (
                format!("the type `{}` names needs itself", program.name(def)),
                at,
            ),
            Self::TypeNameInBody { at } => (
                String::from("a name for a type is declared in a module, outside its functions"),
                at,
            ),
            Self::DefaultRefused { at } => (
                String::from(
                    "only a struct's or an enum's type parameter takes a default: a function's \
                     argument left out is inferred",
                ),
                at,
            ),
            Self::DefaultNotLast { at, default } => {
                notes = note("a default is given here", default);
                (
                    String::from("a parameter after one with a default has one too"),
                    at,
                )
            }
            Self::ValueParamType { at } => {
                (String::from("a value parameter is of an integer type"), at)
            }
            Self::TypeTooLarge { at } => (
                format!("the type of this is written with more than {NODES_MAX} types"),
                at,
            ),
            Self::PubInVariant { at } => (
                String::from("a variant's fields are seen wherever its enum is, and take no `pub`"),
                at,
            ),
        };
        told(message, location, notes)
    }
}

/// What takes a type argument held to whether it may be must-close.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum ArgOf {
    /// The type parameter `name` of `def`.
    Param { def: DefId, name: Symbol },
    /// An array, the type of its values.
    Element,
}

/// A kind of thing a place takes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Expected {
    Type,
    Value,
    Function,
    Trait,
    Effect,
    TraitOrEffect,
}

/// What keeps something from where it is named, that `seen` sees.
fn private_to(program: &Program, seen: Audience) -> String {
    match seen {
        Audience::Module => String::from("is private to its module"),
        Audience::Under(path) => {
            let names: Vec<_> = program.paths[path]
                .iter()
                .map(|&name| &program.symbols[name])
                .collect();
            format!(
                "is private to `{}` and the modules under it",
                names.join(".")
            )
        }
        Audience::Package => String::from("is private to its package"),
        Audience::Everyone => unreachable!("every module sees what is `export`"),
    }
}
