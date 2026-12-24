use alloc::format;
use alloc::string::String;
use alloc::vec::Vec;

use source::{Diagnostic, Location};
use syntax::Node;

use crate::machine::Machine;
use crate::program::Program;
use crate::program::def::DefId;
use crate::program::error::{note, text_at, told};
use crate::program::package::Symbol;
use crate::program::reflected::FieldsIn;
use crate::program::ty::TyId;
use crate::value::undefined::Undefined;

/// What is wrong with what is computed, or unrolled, as the program is compiled.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum ComptimeError {
    /// The `comptime` binding named at `at`, or a part of it, assigned to or lent as `&mut`.
    ComptimeChanged { at: Location },
    /// A `break` or a `continue` in a `comptime for`, and in no loop inside it.
    LeaveUnrolled { at: Location },
    /// A `comptime for` over something else than the fields or the variants of a type.
    ComptimeFor { at: Location },
    /// A `comptime for` whose turns are more, with those of the body's loops before it, than
    /// a body is unrolled to.
    TooManyTurns { max: u32, at: Location },
    /// The pattern of a loop's variant with anything but one name in its parentheses.
    PayloadForm { at: Location },
    /// A name for all that a variant holds, in a side of `|`.
    PayloadInOr { at: Location },
    /// The name of all that a variant holds, where a value is written.
    PayloadAlone { at: Location },
    /// A `comptime` block of fields among the arguments of a function.
    ComptimeFields { at: Location },
    /// The fields of an enum, `ty`, asked at `at`.
    FieldsOfEnum { ty: TyId, at: Location },
    /// The name at `at`, read of a `what`, which has nothing of the name.
    NoReflection { what: Reflecting, at: Location },
    /// `x.get(f)`, at `at`, where `f` is a field of `of`, and `x` a `found`.
    GetOfOther {
        of: FieldsIn,
        found: FieldsIn,
        at: Location,
    },
    /// `x.field(name)` with a name known only as the program runs.
    FieldNameUnknown { at: Location },
    /// A binding of a body, named at `at` where a value the program is compiled with is
    /// needed: in a comptime value, or in a type.
    NotComptime { at: Location },
    /// A comptime value, `def`, that needs its own value to be computed, named at `at`.
    ComptimeCycle { def: DefId, at: Location },
    /// A comptime value, named at `at`, under more than `max` others that wait on it.
    ComptimeTooDeep { max: usize, at: Location },
    /// A comptime value, `def`, whose computing panicked at `panicked`.
    ComptimePanicked {
        def: DefId,
        /// What the panic says.
        what: Symbol,
        panicked: Location,
    },
    /// A comptime value, `def`, whose computing did what no checked program does, in the
    /// `unsafe` code at `inside`.
    ComptimeUndefined {
        def: DefId,
        what: Undefined,
        inside: Location,
    },
    /// A comptime value, `def`, whose computing calls `callee`, an external function, which
    /// the compiler does not run.
    ComptimeExtern { def: DefId, callee: DefId },
    /// A comptime value, `def`, whose computing makes a system call.
    ComptimeSyscall { def: DefId },
    /// A comptime value, `def`, that has a pointer or a `&mut` to a block of the heap.
    ComptimeHeld { def: DefId },
    /// A comptime value, `def`, that refers to a block of the heap and to a `ty`, which is not `Copy`.
    ComptimeMoved { def: DefId, ty: TyId },
    /// A comptime value, `def`, that holds a `fn`, a `dyn` or a reference into itself.
    ComptimeRefers { def: DefId },
    /// What the function of a `comptime` value has beside its heap and its result, or the function,
    /// where it takes no heap.
    ComptimeFnShape { at: Location },
    /// A constant of an `impl` block with parameters that states no type, where what one is decides
    /// its value. `at` is its name.
    ConstantUnstated { at: Location },
    /// A comptime value, `def`, whose computing takes more than `fuel` steps.
    ComptimeOutOfFuel { def: DefId, fuel: u64 },
    /// A comptime value, `def`, whose calls go deeper than the interpreter takes them, at
    /// the call `at`.
    ComptimeTooDeepCalls { def: DefId, at: Location },
    /// A name an arm of a `comptime match` binds.
    ComptimeArmBinds { at: Location },
}

impl ComptimeError {
    pub(super) fn diagnostic(&self, program: &Program) -> Diagnostic {
        let mut notes = Vec::new();
        let (message, location) = match *self {
            Self::ComptimeChanged { at } => (
                format!(
                    "`{0}` is known at compile time and never changes: `mut copy = {0}` makes a \
                     value that does",
                    text_at(program, at)
                ),
                at,
            ),
            Self::LeaveUnrolled { at } => (
                format!(
                    "`{}` does not leave a `comptime for`, which is unrolled as the program is \
                     compiled",
                    text_at(program, at)
                ),
                at,
            ),
            Self::ComptimeFor { at } => (
                String::from(
                    "a `comptime for` goes through the `fields` or the `variants` of a type",
                ),
                at,
            ),
            Self::TooManyTurns { max, at } => (
                format!("the `comptime for` loops of one body take more than {max} turns"),
                at,
            ),
            Self::PayloadForm { at } => (
                String::from(
                    "the pattern of a loop's variant takes one name for all it holds, as `v(a)`",
                ),
                at,
            ),
            Self::PayloadInOr { at } => (
                format!(
                    "`{}` stands for all that one variant holds, and the sides of `|` bind the \
                     same names",
                    text_at(program, at)
                ),
                at,
            ),
            Self::PayloadAlone { at } => (
                format!(
                    "`{0}` is no value: it stands for all that a variant holds, read by \
                     `{0}.get(f)` and `{0}.field(name)`",
                    text_at(program, at)
                ),
                at,
            ),
            Self::ComptimeFields { at } => (
                String::from(
                    "a `comptime` block in parentheses holds the fields of a struct's or a \
                     variant's value, and what a function takes has no names: a value picked by \
                     one is put in parentheses of its own",
                ),
                at,
            ),
            Self::FieldsOfEnum { ty, at } => (
                format!(
                    "`{}` is an enum: which fields a value of it has, its variant says",
                    program.ty_name(ty)
                ),
                at,
            ),
            Self::NoReflection { what, at } => (
                format!(
                    "{} has no `{}`: {}",
                    match what {
                        Reflecting::Type => "a type",
                        Reflecting::Field => "a field of a type",
                        Reflecting::Variant => "a variant of a type",
                        Reflecting::List => "a list of fields or of variants",
                        Reflecting::Value => "what is read of a type",
                    },
                    text_at(program, at),
                    match what {
                        Reflecting::Type => {
                            "`name`, `fields`, `variants`, `is_copy`, `is_enum` and `is_number` are \
                             read of one"
                        }
                        Reflecting::Field => "`name` and `type` are read of one",
                        Reflecting::Variant => "`name`, `index` and `fields` are read of one",
                        Reflecting::List => {
                            "`len()` counts one, and a `comptime for` goes through it"
                        }
                        Reflecting::Value => "it is a text, a `bool` or a number",
                    }
                ),
                at,
            ),
            Self::GetOfOther { of, found, at } => (
                format!(
                    "this reads a field of `{}`, and the value is {}: `field` reads one by its \
                     name",
                    of.name(program),
                    match found {
                        FieldsIn::Type(ty) => program.ty_phrase(ty),
                        FieldsIn::Variant { .. } => format!("of `{}`", found.name(program)),
                    }
                ),
                at,
            ),
            Self::FieldNameUnknown { at } => (
                String::from(
                    "`field` takes a name known as the program is compiled, as a field's `name`",
                ),
                at,
            ),
            Self::NotComptime { at } => (
                format!(
                    "`{}` is no comptime value: it is known only as the program runs",
                    text_at(program, at)
                ),
                at,
            ),
            Self::ComptimeCycle { def, at } => {
                notes = note("declared here", program.def_location(def));
                let message = format!("{} needs its own value", computed_name(program, def));
                (message, at)
            }
            Self::ComptimeTooDeep { max, at } => (
                format!("more than {max} comptime values wait on this one"),
                at,
            ),
            Self::ComptimePanicked {
                def,
                what,
                panicked,
            } => {
                notes = note("panicked here", panicked);
                let message = format!(
                    "computing {} panicked: {}",
                    computed_name(program, def),
                    &program.symbols[what]
                );
                (message, program.def_location(def))
            }
            Self::ComptimeUndefined { def, what, inside } => {
                notes = note("here", inside);
                let message = format!("computing {}: {what}", computed_name(program, def));
                (message, program.def_location(def))
            }
            Self::ComptimeExtern { def, callee } => {
                notes = note("declared here", program.def_location(callee));
                let message = format!(
                    "computing {} calls `{}`, an `extern fn`, which runs only in the program",
                    computed_name(program, def),
                    program.item_name(callee)
                );
                (message, program.def_location(def))
            }
            Self::ComptimeSyscall { def } => (
                format!(
                    "computing {} asks the system, which runs only in the program",
                    computed_name(program, def)
                ),
                program.def_location(def),
            ),
            Self::ComptimeHeld { def } => (
                format!(
                    "{} holds memory of the heap, which ends with its computing: `Box.leak` \
                     gives what lives on",
                    computed_name(program, def)
                ),
                program.def_location(def),
            ),
            Self::ComptimeMoved { def, ty } => (
                format!(
                    "{} refers to {} that comptime code made, which is no data of the program, as it \
                     is not `Copy`",
                    computed_name(program, def),
                    program.ty_phrase(ty)
                ),
                program.def_location(def),
            ),
            Self::ComptimeRefers { def } => (
                format!(
                    "{} holds a `fn`, a `dyn` or a reference into itself, which no comptime value does",
                    computed_name(program, def)
                ),
                program.def_location(def),
            ),
            Self::ComptimeFnShape { at } => (
                String::from(
                    "the function of a `comptime` value is `fn(heap: Heap) -> T { }`, with nothing else",
                ),
                at,
            ),
            Self::ConstantUnstated { at } => (
                String::from(
                    "this asks what a parameter of its `impl` block is, so it states its type: \
                     `comptime NAME: usize = …`",
                ),
                at,
            ),
            Self::ComptimeOutOfFuel { def, fuel } => (
                format!(
                    "computing {} takes more than {fuel} steps",
                    computed_name(program, def)
                ),
                program.def_location(def),
            ),
            Self::ComptimeTooDeepCalls { def, at } => {
                notes = note("called here", at);
                let message = format!(
                    "computing {} makes more than {} calls inside one another, or more than \
                     {} MiB of their locals",
                    computed_name(program, def),
                    Program::COMPTIME_CALLS_MAX,
                    Machine::STACK_BYTES_MAX / (1024 * 1024)
                );
                (message, program.def_location(def))
            }
            Self::ComptimeArmBinds { at } => (
                format!(
                    "`{}` would be a new name here, and an arm of a `comptime match` binds none",
                    text_at(program, at)
                ),
                at,
            ),
        };
        told(message, location, notes)
    }
}

/// What a program reads something of as it is compiled.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Reflecting {
    Type,
    Field,
    Variant,
    /// The fields or the variants of a type.
    List,
    /// A name, an index, or what a type is asked.
    Value,
}

/// What a message calls the `comptime` item `def`: a `comptime if`'s condition and a `comptime
/// match` have no name of their own.
fn computed_name(program: &Program, def: DefId) -> String {
    let file = program.def_file(def);
    let ast = &program.asts[file];
    match ast.node(program.defs[def].node) {
        Node::Comptime { inner } if matches!(ast.node(inner), Node::Match { .. }) => {
            String::from("what this matches")
        }
        Node::Comptime { .. } | Node::If { .. } => String::from("this condition"),
        _ => format!("`{}`", program.item_name(def)),
    }
}
