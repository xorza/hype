use alloc::format;
use alloc::string::String;
use alloc::vec::Vec;

use collections::{Id, index};
use source::{Diagnostic, FileId, Location, Note};
use syntax::{Mutability, Node, NodeId, NodeList};

use crate::program::Program;
use crate::program::def::DefId;
use crate::program::error::{note, text_at, told};
use crate::program::package::Symbol;
use crate::program::result_source::ResultSource;
use crate::program::ty::{TyId, TyKind};

/// What is wrong with a reference: what it is lent from, and until when.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum BorrowError {
    /// A use of a place that a loan of it still in use forbids: any while it is lent as
    /// `&mut`, and one that changes, moves or lends it as `&mut` while it is lent as `&`.
    /// `at` is what uses it.
    LentConflict {
        at: Location,
        access: Access,
        lent: Lent,
    },
    /// A place that ends while a reference to it may still be used.
    EndedWhileLent {
        lent: Lent,
        ended: Ended,
        outlived: Outlived,
        /// Its type, where it is a constant that would last if that were `Copy`.
        uncopied: Option<TyId>,
    },
    /// A reference from the parameter `stored` stored in what the parameter `owner` reaches,
    /// which no signature can show: the caller would have to keep `stored` as long as
    /// `owner`. `at` is what stores it.
    OutlivesOwner {
        at: Location,
        stored: Symbol,
        owner: Symbol,
        by: StoredBy,
    },
    /// A result, of the type at `ret`, that may borrow from each of `sources`, several of the
    /// parameters `params` written in `file`, with no `from` to say which.
    SeveralSources {
        file: FileId,
        params: NodeList,
        ret: NodeId,
        sources: Id<[ResultSource]>,
    },
    /// `from` after a result's type, or a parameter's name it leaves out of a `fn` type.
    From { why: FromWhy, at: Location },
    /// A result that refers to what the parameter `from` refers to, which the function's
    /// result does not depend on by `rule`. `at` is what gives the result.
    ResultSource {
        at: Location,
        from: Symbol,
        rule: ResultRule,
        /// Whether `from` after the result's type may name it.
        can_name: bool,
    },
    /// A reference from the parameter `from` given for a type that an `impl` gives with one to
    /// the program's constant data. `at` is what gives it.
    NotConstant { at: Location, from: Symbol },
    /// `function`, whose result refers to what it is lent, given at `at` as a `fn` whose result
    /// is a type parameter's: it holds none of the call's arguments.
    FnGivesArgument { function: DefId, at: Location },
}

impl BorrowError {
    pub(super) fn diagnostic(&self, program: &Program) -> Diagnostic {
        let mut notes = Vec::new();
        let (message, location) = match *self {
            Self::LentConflict { at, access, lent } => {
                notes = note("lent here", lent.at);
                let does = match access {
                    Access::Read => "reads it",
                    Access::Assign => "assigns to it",
                    Access::Lend => "lends it",
                    Access::LendMut => "lends it as `&mut`",
                    Access::Move => "moves it",
                    Access::Destroy => "runs a destructor, which may change it",
                };
                let message = format!(
                    "{} is lent{}, and the loan is still used: this {does}",
                    lent_place(program, lent),
                    lent_as(lent),
                );
                (message, at)
            }
            Self::EndedWhileLent {
                lent,
                ended,
                outlived,
                uncopied,
            } => {
                let place = lent_place(program, lent);
                let message = match outlived {
                    Outlived::Use => format!("{place} ends while a reference to it is still used"),
                    Outlived::Result => {
                        format!("the result refers to {place}, which ends with the call")
                    }
                    Outlived::Constant => format!(
                        "{place} ends, and a reference to it is given for a type that an `impl` \
                         gives as one to constant data"
                    ),
                };
                notes = match ended {
                    Ended::Scope { at } => note("it ends here", at),
                    Ended::Statement { at, is_text: true } => note(
                        "a text with `${…}` ends with its statement: `String.from` keeps it",
                        at,
                    ),
                    Ended::Statement { at, is_text: false } => {
                        note("a value in no place ends with its statement", at)
                    }
                };
                if let Some(ty) = uncopied {
                    let message = if matches!(program.types[ty], TyKind::Closure(_)) {
                        String::from(
                            "a closure lives as long as the program where it captures nothing and \
                             its function has no type parameter: another is bound first, as \
                             `let f = |x: i32| x + n`, and is lent as `&f` or given as `f.move()`",
                        )
                    } else {
                        format!(
                            "a constant lives as long as the program where its type is `Copy`, \
                             and {} is not",
                            program.ty_phrase(ty)
                        )
                    };
                    notes.push(Note {
                        message,
                        location: None,
                    });
                }
                (message, lent.at)
            }
            Self::OutlivesOwner {
                at,
                stored,
                owner,
                by,
            } => {
                let (kind, body) = match by {
                    StoredBy::Function => ("signature", "function"),
                    StoredBy::Closure => ("`fn` type", "closure"),
                };
                (
                    format!(
                        "a reference from `{}` is stored in what `{}` reaches, which no {kind} \
                         can show: the {body} returns a new value instead",
                        &program.symbols[stored], &program.symbols[owner]
                    ),
                    at,
                )
            }
            Self::SeveralSources {
                file,
                params,
                ret,
                sources,
            } => {
                let ast = &program.asts[file];
                let written = ast.list(params);
                let sources = &program.result_sources[sources];
                let mut names = String::new();
                for (place, source) in sources.iter().enumerate() {
                    let param = written[index::to_usize(source.param())];
                    let at = match ast.node(param) {
                        Node::Param { name, .. } => program.token_location(file, name),
                        // One of a `fn` type, which has no name yet.
                        _ => program.node_location(file, param),
                    };
                    names += match sources.len() - place {
                        _ if place == 0 => "",
                        1 => " or ",
                        _ => ", ",
                    };
                    names = names + "`" + text_at(program, at) + "`";
                    notes.extend(note("one that it may borrow from", at));
                }
                (
                    format!("the result may borrow from {names}: `from` after its type says which"),
                    program.node_location(file, ret),
                )
            }
            Self::From { why, at } => (
                match why {
                    FromWhy::NoParam(name) => {
                        format!("the function has no parameter `{}`", &program.symbols[name])
                    }
                    FromWhy::NoResult => String::from(
                        "the type of the result writes no reference, so it borrows from nothing",
                    ),
                    FromWhy::NoReference(ty) => format!(
                        "`{}` holds no reference for the result to borrow from",
                        program.ty_name(ty)
                    ),
                    FromWhy::Implementation => String::from(
                        "an operation's result borrows nothing from the implementation, which the \
                         next operation may change",
                    ),
                    FromWhy::Effect(effect) => format!(
                        "nothing refers to the implementation of `{}`, which its next operation may \
                         change",
                        program.name(effect)
                    ),
                    FromWhy::InnerEffect(effect) => format!(
                        "`inner` names what a parameter refers to, and `{}` is an effect",
                        program.name(effect)
                    ),
                    FromWhy::InnerByValue(name) => format!(
                        "`{}` is given by value, and lends what it refers to with no `inner`",
                        &program.symbols[name]
                    ),
                    FromWhy::StaticBeside => String::from(
                        "`static` stands alone: a result that borrows from a parameter may refer to \
                         the program's constant data as well",
                    ),
                    FromWhy::Known => String::from(
                        "a result with no `from` borrows from the same, so none is written",
                    ),
                    FromWhy::Unnamed => String::from(
                        "a parameter of a `fn` type has a name only for `from` to name it",
                    ),
                },
                at,
            ),
            Self::ResultSource {
                at,
                from,
                rule,
                can_name,
            } => {
                let rule = match rule {
                    ResultRule::Params => {
                        "a function's result depends on its one parameter that holds a reference"
                    }
                    ResultRule::SelfBorrow => "a method's result depends on `self` alone",
                    ResultRule::From => "a result with a `from` depends on what that names alone",
                    ResultRule::Static => "`from static` says that it refers to nothing lent",
                    ResultRule::Closure => {
                        "a closure's result depends on what its `fn` type says alone"
                    }
                    ResultRule::SelfInner => {
                        "the result of a method that takes `self` by value depends on what that \
                         refers to alone"
                    }
                    ResultRule::Assoc => {
                        "a trait's associated type depends on what `self` and the trait's \
                         arguments refer to alone"
                    }
                    ResultRule::Param => {
                        "what a result holds of a type parameter comes from the values given of \
                         that type alone"
                    }
                    ResultRule::Unseen => {
                        "the trait's signature, which a caller goes by, does not show that"
                    }
                    ResultRule::Operation => {
                        "an operation's result depends on its one other parameter that holds a \
                         reference"
                    }
                    ResultRule::Given => {
                        "what a closure gives for a type parameter depends on what it captures \
                         by reference alone"
                    }
                    ResultRule::Constant => {
                        "a result with no parameter that holds a reference refers to the program's \
                         constant data alone"
                    }
                };
                (
                    format!(
                        "the result refers to `{}`, and {rule}{}",
                        &program.symbols[from],
                        if can_name {
                            ", unless `from` after its type names others"
                        } else {
                            ""
                        }
                    ),
                    at,
                )
            }
            Self::NotConstant { at, from } => (
                format!(
                    "a reference from `{}` is given for a type that an `impl` gives as one to \
                     constant data",
                    &program.symbols[from],
                ),
                at,
            ),
            Self::FnGivesArgument { function, at } => (
                format!(
                    "the result of `{}` refers to what it is given, and what a `fn` gives for a \
                     type parameter holds none of its own arguments",
                    &program.symbols[program.defs[function].name],
                ),
                at,
            ),
        };
        told(message, location, notes)
    }
}

/// What a body does to a place that a loan forbids.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Access {
    Read,
    Assign,
    Lend,
    LendMut,
    Move,
    Destroy,
}

/// A loan an error is about.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Lent {
    /// The place lent, as the body names it: none for a value in no place.
    pub(crate) place: Option<Location>,
    /// What lends it.
    pub(crate) at: Location,
    pub(crate) mutability: Mutability,
}

/// Where a place that a reference outlives ends.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Ended {
    /// A binding's, where its block ends, or a parameter's, where the function does: `at` is
    /// the end.
    Scope { at: Location },
    /// A value in no place's, where its statement ends: `at` is the value, and `is_text` whether it is
    /// a literal with substitutions.
    Statement { at: Location, is_text: bool },
}

/// Whose body stores a reference where it may not.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum StoredBy {
    Function,
    Closure,
}

/// What a reference to a place that ends is still used as.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Outlived {
    /// By what comes after the place's end in the body.
    Use,
    /// As the function's result, or what the result refers to.
    Result,
    /// As a reference that lasts as long as the program.
    Constant,
}

/// The rule of `DESIGN.md` that says what a function's result depends on.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum ResultRule {
    /// A function's: the one parameter that holds a reference.
    Params,
    /// A method's: `self`.
    SelfBorrow,
    /// A method's that takes `self` by value: what that refers to.
    SelfInner,
    /// What an impl gives for the associated type its trait's function gives, which a caller
    /// that knows the trait alone sees no reference in: what `self` and the trait's arguments
    /// refer to.
    Assoc,
    /// A part of a type parameter's type, in one instance or in an impl of the parameter's trait:
    /// the values given of the type.
    Param,
    /// Either of the two, of what is taken out of a value of a type parameter: nothing.
    Unseen,
    /// An operation's of an effect: the one other parameter that holds a reference.
    Operation,
    /// A closure's, where its `fn` type gives a type parameter: what it captures by reference.
    Given,
    /// What `from` after its type names.
    From,
    /// One of `from static`: nothing lent.
    Static,
    /// A closure's: what the `fn` type it is given as says.
    Closure,
    /// One with nothing to depend on: the program's constant data.
    Constant,
}

impl ResultRule {
    /// Whether `from` may name a parameter in place of what the rule says.
    pub(crate) const fn gives_way(self) -> bool {
        matches!(
            self,
            Self::Params | Self::SelfBorrow | Self::SelfInner | Self::Constant
        )
    }
}

/// Why `from` after a result's type does not say what the result borrows from.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum FromWhy {
    /// The function has no parameter of the name.
    NoParam(Symbol),
    /// The result holds no reference that its type writes.
    NoResult,
    /// The parameter, of the type, holds no reference.
    NoReference(TyId),
    /// It names the `self` of an operation, whose implementation the next operation may change.
    Implementation,
    /// It names an effect whose implementation the next operation may change.
    Effect(DefId),
    /// `inner` names an effect, which is no parameter.
    InnerEffect(DefId),
    /// `inner` names a parameter given by value, whose name alone says what it refers to.
    InnerByValue(Symbol),
    /// The rule of `DESIGN.md` says the same.
    Known,
    /// It does not name a parameter of a `fn` type that has a name.
    Unnamed,
    /// `static` stands beside a name, which lets the program's constant data back already.
    StaticBeside,
}

fn lent_place(program: &Program, lent: Lent) -> String {
    match lent.place {
        Some(place) => format!("`{}`", text_at(program, place)),
        None => String::from("this value"),
    }
}

const fn lent_as(lent: Lent) -> &'static str {
    match lent.mutability {
        Mutability::Shared => "",
        Mutability::Mutable => " as `&mut`",
    }
}
