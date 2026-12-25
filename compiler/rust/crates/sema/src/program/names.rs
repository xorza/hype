//! What an error, a dump and a panic call a definition, an instance, a type and a place.

use alloc::string::String;
use core::fmt;

use collections::index;
use source::{FileId, LineCol, Location, Note};
use syntax::Mutability;

use crate::program::Program;
use crate::program::def::{Def, DefId, DefKind, Parent};
use crate::program::impl_block::{ImplOf, Owner, OwnerRef};
use crate::program::instance::Instance;
use crate::program::lang::LangItem;
use crate::program::lazy::Lazy;
use crate::program::module::{Module, ModuleId};
use crate::program::result_source::{ResultOf, ResultSource};
use crate::program::solve::Step;
use crate::program::trait_ref::TraitRef;
use crate::program::ty::{
    Arg, ArgsId, ClosureTy, DynTy, FnHead, FnTy, ThreadMarks, TyId, TyKind, VarKind,
};
use crate::value::panic_kind::PanicKind;
use crate::value::{ValueId, ValueText};

impl Program {
    /// The file of a function that ran, by its module's path under its package's name, with
    /// `/` on every system, and never the name it was read under: an executable holds nothing
    /// of the machine that built it, as Go's `-trimpath` records a file by its module
    /// ([`go build`](https://pkg.go.dev/cmd/go#hdr-Compile_packages_and_dependencies)).
    pub fn run_file(&self, file: FileId) -> RunFile<'_> {
        RunFile {
            program: self,
            module: self.file_modules[file].expect("what runs is in a module's file"),
        }
    }

    /// A place in a function that ran, as all that is said of a run names it:
    /// `path:line:col`.
    pub fn run_place(&self, at: Location) -> RunPlace<'_> {
        RunPlace {
            file: self.run_file(at.file),
            at: self.files[at.file].line_col(at.span.start()),
        }
    }

    /// The line a panic at a place prints, without its end: `path:line:col: panic: ` and
    /// what failed. The interpreter's and a backend's are this one.
    pub fn panic_line(&self, kind: PanicKind, at: Location) -> PanicLine<'_> {
        PanicLine {
            place: self.run_place(at),
            kind,
        }
    }

    /// A definition by its module's path and its name, as `world.map.load`, a function of a
    /// type with the type's name between them, as `world.map.Tile.new`.
    pub const fn def_path(&self, def: DefId) -> DefPath<'_> {
        DefPath {
            program: self,
            def,
            naming: Naming::Name,
        }
    }

    /// A test as a run names it: `world.map: a row is read`.
    pub(crate) const fn test_name(&self, def: DefId) -> TestName<'_> {
        TestName { program: self, def }
    }

    fn is_test(&self, def: DefId) -> bool {
        let Def { module, name, .. } = self.defs[def];
        self.modules[module].tests.get(&name) == Some(&def)
    }

    /// An instance by its definition's path and its arguments, every type and trait among them
    /// by its path too, as `world.map.Grid.new[world.Tile]`: where no two packages declare
    /// one name, no two instances have. A symbol of an executable is so, whatever else the program holds. Refused: the
    /// path where two names meet alone, as a function's name would tell what else is there; a
    /// number, which no one reads.
    pub const fn instance_path(&self, instance: Instance) -> InstancePath<'_> {
        InstancePath {
            program: self,
            instance,
            naming: Naming::Symbol,
        }
    }

    /// An instance as an error names it, by its definition's path and its arguments as a program
    /// writes them: `world.map.Grid.new[Tile]`.
    pub const fn instance_name(&self, instance: Instance) -> InstancePath<'_> {
        InstancePath {
            program: self,
            instance,
            naming: Naming::Name,
        }
    }

    /// A definition by its name in its module: `load`, and `Tile.new` for a function of a
    /// type.
    pub(crate) const fn item_name(&self, def: DefId) -> ItemName<'_> {
        ItemName {
            program: self,
            def,
            naming: Naming::Name,
        }
    }

    /// The type whose `impl` block of its functions declares a function, where one does.
    pub(crate) fn owner(&self, def: DefId) -> Option<Owner> {
        Some(self.owner_ref(def)?.owner)
    }

    /// The type, as its header writes it, of the `impl` block of functions that declares a function,
    /// where one does.
    pub(crate) fn owner_ref(&self, def: DefId) -> Option<OwnerRef> {
        let block = self.defs[def].parent.block()?;
        match self.impls[block].of {
            ImplOf::Type {
                target: Lazy::Done(Ok(target)),
                ..
            } => Some(target),
            ImplOf::Trait { .. } => None,
            ImplOf::Type { .. } => unreachable!("a function of a block for no type is not checked"),
        }
    }

    /// A trait with its arguments but `Self`, as a program writes it: `` `Mul[Vec2]` ``.
    pub(crate) fn trait_name(&self, trait_ref: TraitRef) -> String {
        let of = TraitName {
            program: self,
            of: trait_ref,
            naming: Naming::Name,
        };
        alloc::format!("`{of}`")
    }

    /// What an error says of a step on the way to a trait not met.
    pub(crate) fn step_note(&self, step: Step) -> Note {
        let (message, location) = match step {
            Step::Impl(block) => (
                String::from("required by this impl"),
                self.header_location(block),
            ),
            Step::Field { owner, field } => (
                String::from("held by this field"),
                self.field_location(owner, &self.fields[index::to_usize(field)]),
            ),
            Step::Captured { closure, name } => (
                alloc::format!("this closure captures `{}`", &self.symbols[name]),
                self.def_location(closure),
            ),
            Step::Shared(effect) => (
                String::from("threads share what implements this effect"),
                self.def_location(effect),
            ),
        };
        Note {
            message,
            location: Some(location),
        }
    }

    /// The type of the argument `nth` of `args`, which is a type's.
    pub(crate) fn args_ty(&self, args: ArgsId, nth: usize) -> TyId {
        match self.types.args[args][nth] {
            Arg::Ty(ty) => ty,
            Arg::Value(_) => unreachable!("the argument is a type parameter's"),
        }
    }

    /// The type as a program writes it.
    pub(crate) const fn ty_name(&self, ty: TyId) -> TyName<'_> {
        TyName {
            program: self,
            ty,
            naming: Naming::Name,
            tail: Tail::Open,
        }
    }

    /// The type as [`ty_name`](Self::ty_name) writes it, with the module's path before the name
    /// of each struct, enum and trait in it: `ids.Id[world.Tile]`.
    pub(crate) const fn ty_path(&self, ty: TyId) -> TyName<'_> {
        TyName {
            program: self,
            ty,
            naming: Naming::Path,
            tail: Tail::Open,
        }
    }

    /// Generic arguments as a program writes them, `[i32, 4]`: nothing for none.
    pub(crate) fn args_text(&self, args: ArgsId) -> ArgsText<'_> {
        ArgsText {
            program: self,
            args: &self.types.args[args],
            naming: Naming::Name,
        }
    }

    /// A value a body names, as a program writes it.
    pub(crate) fn value_text(&self, value: ValueId) -> ValueText<'_> {
        ValueText {
            value: self.types.values[value],
            texts: &self.symbols,
        }
    }

    /// Whether `ty` is a `Fmt`, what a text with substitutions is.
    pub(crate) fn is_fmt(&self, ty: TyId) -> bool {
        matches!(self.types[ty], TyKind::Adt { def, .. } if self.lang.get(LangItem::Fmt) == Some(def))
    }

    /// The type as a sentence names it: in backticks, or a literal's that nothing states by
    /// what the literal is.
    pub(crate) fn ty_phrase(&self, ty: TyId) -> String {
        match self.types[ty] {
            TyKind::Infer(var) => String::from(match var.kind {
                VarKind::Int => "an integer",
                VarKind::Float => "a float",
                VarKind::Any => "a type not known yet",
            }),
            TyKind::Closure(_) => String::from("a closure"),
            _ => alloc::format!("`{}`", self.ty_name(ty)),
        }
    }
}

/// The line a panic prints.
#[derive(Debug, Clone, Copy)]
pub struct PanicLine<'p> {
    place: RunPlace<'p>,
    kind: PanicKind,
}

impl fmt::Display for PanicLine<'_> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            // The library wrote it.
            Self {
                kind: PanicKind::Message,
                ..
            } => Ok(()),
            Self { place, kind } => write!(f, "{}{kind}", place.panicked()),
        }
    }
}

impl RunPlace<'_> {
    /// What a line of a panic here starts with, `path:line:col: panic: `.
    pub(crate) fn panicked(&self) -> String {
        alloc::format!("{self}: panic: ")
    }
}

/// The file of a function that ran, shown as `hype.std/src/vec.hype`.
#[derive(Debug, Clone, Copy)]
pub struct RunFile<'p> {
    program: &'p Program,
    module: ModuleId,
}

/// A place in a function that ran, shown as `path:line:col`.
#[derive(Debug, Clone, Copy)]
pub struct RunPlace<'p> {
    file: RunFile<'p>,
    at: LineCol,
}

impl fmt::Display for RunFile<'_> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let Self { program, module } = *self;
        program.package_prefix(program.modules[module].package, f)?;
        f.write_str(Module::FOLDER)?;
        for &part in &program.paths[program.modules[module].path] {
            write!(f, "/{}", &program.symbols[part])?;
        }
        write!(f, ".{}", Module::EXTENSION)
    }
}

impl fmt::Display for RunPlace<'_> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let LineCol { line, col } = self.at;
        write!(f, "{}:{}:{}", self.file, line + 1, col + 1)
    }
}

/// A definition, shown by its module's path and its name.
#[derive(Debug, Clone, Copy)]
pub struct DefPath<'p> {
    program: &'p Program,
    def: DefId,
    /// Of the types an item's name holds: its own module's path is always written.
    naming: Naming,
}

impl fmt::Display for DefPath<'_> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let module = self.program.defs[self.def].module;
        let package = self.program.modules[module].package;
        self.program.package_prefix(package, f)?;
        for &part in &self.program.paths[self.program.modules[module].path] {
            write!(f, "{}.", &self.program.symbols[part])?;
        }
        ItemName {
            program: self.program,
            def: self.def,
            naming: self.naming,
        }
        .fmt(f)
    }
}

/// A test, shown by its module's path and its text.
#[derive(Debug, Clone, Copy)]
pub(crate) struct TestName<'p> {
    program: &'p Program,
    def: DefId,
}

impl fmt::Display for TestName<'_> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let program = self.program;
        let Def { module, name, .. } = program.defs[self.def];
        let module = &program.modules[module];
        program.package_prefix(module.package, f)?;
        for (nth, &part) in program.paths[module.path].iter().enumerate() {
            f.write_str(if nth == 0 { "" } else { "." })?;
            f.write_str(&program.symbols[part])?;
        }
        write!(f, ": {}", &program.symbols[name])
    }
}

/// A definition, shown by its name in its module.
#[derive(Debug, Clone, Copy)]
pub(crate) struct ItemName<'p> {
    program: &'p Program,
    def: DefId,
    naming: Naming,
}

impl fmt::Display for ItemName<'_> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let (program, naming) = (self.program, self.naming);
        let symbols = &program.symbols;
        let ty_name = |ty| TyName {
            program,
            ty,
            naming,
            tail: Tail::Open,
        };
        match program.defs[self.def].parent {
            Parent::Module => {}
            Parent::Body(def) => write!(f, "{}.", Self { def, ..*self })?,
            Parent::Trait(owner) | Parent::Struct(owner) => {
                write!(f, "{}.", &symbols[program.defs[owner].name])?;
            }
            // As rustc writes a function of an impl of a trait: `<Point as Eq>`.
            Parent::Impl(block) => match (program.impls[block].header(), program.owner(self.def)) {
                (Some(header), _) => write!(
                    f,
                    "<{} as {}>.",
                    ty_name(program.self_arg(header)),
                    TraitName {
                        program,
                        of: header,
                        naming,
                    }
                )?,
                (None, Some(Owner::Adt(owner) | Owner::Effect(owner))) => {
                    write!(f, "{}.", &symbols[program.defs[owner].name])?;
                }
                (None, Some(Owner::Builtin(ty))) => write!(f, "{}.", ty_name(ty))?,
                (None, Some(Owner::Integer)) => f.write_str("T.")?,
                (None, Some(Owner::Str)) => f.write_str("Str.")?,
                (None, Some(Owner::Slice)) => f.write_str("[T].")?,
                (None, Some(Owner::Array)) => f.write_str("Array.")?,
                (None, Some(Owner::Ptr(Mutability::Shared))) => f.write_str("*T.")?,
                (None, Some(Owner::Ptr(Mutability::Mutable))) => f.write_str("*mut T.")?,
                (None, None) => unreachable!("a block's function has its type"),
            },
        }
        let name = &symbols[program.defs[self.def].name];
        // A test's name is a text, and holds no `"`.
        if program.is_test(self.def) {
            return write!(f, "\"{name}\"");
        }
        f.write_str(name)?;
        // The body of one instance alone, and the fields of one type.
        if matches!(program.defs[self.def].kind, DefKind::Fn | DefKind::Struct)
            && let Some(Instance { args, .. }) = program.specialized(self.def)
        {
            ArgsText {
                program,
                args: &program.types.args[args],
                naming,
            }
            .fmt(f)?;
        }
        Ok(())
    }
}

/// An instance, shown by its definition's path and its arguments.
#[derive(Debug, Clone, Copy)]
pub struct InstancePath<'p> {
    program: &'p Program,
    instance: Instance,
    naming: Naming,
}

impl fmt::Display for InstancePath<'_> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let Self {
            program,
            instance: Instance { def, args },
            naming,
        } = *self;
        DefPath {
            program,
            def,
            naming,
        }
        .fmt(f)?;
        ArgsText {
            program,
            args: &program.types.args[args],
            naming,
        }
        .fmt(f)
    }
}

/// What a type's text calls the structs, the enums and the traits in it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Naming {
    Name,
    /// The module's path before the name.
    Path,
    /// The path, and of a `fn` what no program writes, so two types have two texts.
    Symbol,
}

impl Naming {
    /// Writes what this calls `def`, a struct, an enum or a trait.
    fn def(self, program: &Program, def: DefId, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Name => f.write_str(&program.symbols[program.defs[def].name]),
            Self::Path | Self::Symbol => {
                let naming = self;
                let path = DefPath {
                    program,
                    def,
                    naming,
                };
                write!(f, "{path}")
            }
        }
    }
}

/// Generic arguments, shown as a program writes them.
#[derive(Debug, Clone, Copy)]
pub(crate) struct ArgsText<'p> {
    program: &'p Program,
    args: &'p [Arg],
    naming: Naming,
}

impl fmt::Display for ArgsText<'_> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let args = self.args;
        for (nth, &arg) in args.iter().enumerate() {
            f.write_str(if nth == 0 { "[" } else { ", " })?;
            match arg {
                Arg::Ty(ty) => {
                    let (program, naming) = (self.program, self.naming);
                    TyPart(TyName {
                        program,
                        ty,
                        naming,
                        tail: Tail::InList,
                    })
                    .fmt(f)?;
                }
                Arg::Value(value) => write!(f, "{}", self.program.value_text(value))?,
            }
        }
        if args.is_empty() {
            return Ok(());
        }
        f.write_str("]")
    }
}

impl fmt::Display for ThreadMarks {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        if self.is_send {
            f.write_str(" + Send")?;
        }
        if self.is_sync {
            f.write_str(" + Sync")?;
        }
        Ok(())
    }
}

/// A type, shown as a program writes it.
#[derive(Clone, Copy)]
pub(crate) struct TyName<'p> {
    program: &'p Program,
    ty: TyId,
    naming: Naming,
    tail: Tail,
}

/// What stands after a type, by which a `fn` type at its end, `&fn() uses dyn Out`, takes
/// parentheses.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Tail {
    /// Nothing that could be the `fn`'s.
    Open,
    /// Another argument, which would be one more of its effects.
    InList,
    /// The rest of a `fn` whose result the type is, which may have a `from` and effects too.
    OfResult,
}

impl<'p> TyName<'p> {
    /// A type in this one, named as this one is.
    const fn part(&self, ty: TyId) -> TyPart<'p> {
        self.part_before(ty, Tail::Open)
    }

    const fn part_before(&self, ty: TyId, tail: Tail) -> TyPart<'p> {
        TyPart(Self { ty, tail, ..*self })
    }

    const fn args(&self, args: &'p [Arg]) -> ArgsText<'p> {
        ArgsText {
            program: self.program,
            args,
            naming: self.naming,
        }
    }

    fn def(&self, def: DefId, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        self.naming.def(self.program, def, f)
    }
}

/// The most types a part of one is written with where a message says it: a reader needs no more,
/// and one that doubles each time a function calls itself is megabytes of text.
const SAID_MAX: u32 = 256;

/// A type in another, and `…` where it is one of more than [`SAID_MAX`] types.
struct TyPart<'p>(TyName<'p>);

impl fmt::Display for TyPart<'_> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let Self(TyName {
            program,
            ty,
            naming,
            ..
        }) = *self;
        if naming == Naming::Name && program.types.facts(ty).node_count > SAID_MAX {
            return f.write_str("…");
        }
        self.0.fmt(f)
    }
}

impl fmt::Display for TyName<'_> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self.program.types[self.ty] {
            TyKind::Bool => f.write_str("bool"),
            TyKind::Char => f.write_str("char"),
            TyKind::Int(ty) => ty.fmt(f),
            TyKind::Float(ty) => ty.fmt(f),
            TyKind::Unit => f.write_str("()"),
            TyKind::Never => f.write_str("Never"),
            TyKind::Str => f.write_str("Str"),
            TyKind::Array { elem, len } => {
                let program = self.program;
                write!(f, "Array[{}, {}]", self.part(elem), program.value_text(len))
            }
            TyKind::Slice(elem) => write!(f, "[{}]", self.part(elem)),
            TyKind::Ptr {
                mutability,
                pointee,
            } => {
                let word = match mutability {
                    Mutability::Shared => "",
                    Mutability::Mutable => "mut ",
                };
                write!(f, "*{word}{}", self.part_before(pointee, self.tail))
            }
            TyKind::Dyn(DynTy { def, args, threads }) => {
                let program = self.program;
                f.write_str("dyn ")?;
                self.def(def, f)?;
                self.args(&program.types.args[args]).fmt(f)?;
                // One of an effect is both with no mark.
                if program.is_effect(def) {
                    return Ok(());
                }
                threads.fmt(f)
            }
            TyKind::Fn(FnTy {
                head:
                    FnHead {
                        result_from,
                        threads,
                    },
                params,
                ret,
                given,
                given_params,
            }) => {
                let program = self.program;
                let written = index::to_usize(program.fn_written_count(params));
                let (params, passed) = program.types.lists[params].split_at(written);
                let is_apart = match self.tail {
                    Tail::Open => false,
                    Tail::InList => !passed.is_empty(),
                    Tail::OfResult => true,
                };
                f.write_str(if is_apart { "(fn(" } else { "fn(" })?;
                // A type has no names for its parameters: they are told by their positions.
                let sources = &program.result_sources[result_from];
                // What is written so with no `from`, and one of nothing but what is given, which
                // none says.
                let is_given =
                    index::to_usize(program.region_count(ret)) == program.positions[given].len();
                let is_by_rule =
                    is_given || program.is_by_rule(sources, params, ret, ResultOf::Function);
                let from = if is_by_rule { &[] } else { sources };
                for (nth, &param) in (0..).zip(params) {
                    if nth > 0 {
                        f.write_str(", ")?;
                    }
                    if from.iter().any(|source| source.param() == nth) {
                        write!(f, "p{nth}: ")?;
                    }
                    self.part(param).fmt(f)?;
                }
                f.write_str(")")?;
                if program.types[ret] != TyKind::Unit {
                    write!(f, " -> {}", self.part_before(ret, Tail::OfResult))?;
                }
                if !is_by_rule && from.is_empty() {
                    f.write_str(" from static")?;
                }
                for (place, &source) in from.iter().enumerate() {
                    f.write_str(match (place, from.len()) {
                        (0, 1) => " from ",
                        (0, _) => " from (",
                        _ => ", ",
                    })?;
                    match source.param().checked_sub(index::from_usize(written)) {
                        None => match source {
                            ResultSource::Param(nth) => write!(f, "p{nth}")?,
                            ResultSource::Inner(nth) => write!(f, "inner(p{nth})")?,
                        },
                        Some(nth) => {
                            let effect = program.effect_of_pair(passed[index::to_usize(nth)]);
                            self.def(effect.expect("counted as one"), f)?;
                        }
                    }
                }
                if from.len() > 1 {
                    f.write_str(")")?;
                }
                for (nth, &pair) in passed.iter().enumerate() {
                    f.write_str(if nth == 0 { " uses " } else { ", " })?;
                    self.part(program.pointee(pair)).fmt(f)?;
                }
                threads.fmt(f)?;
                if self.naming == Naming::Symbol {
                    for (start, regions) in
                        [(" given result(", given), (" given params(", given_params)]
                    {
                        let regions = &program.positions[regions];
                        for (nth, region) in regions.iter().enumerate() {
                            write!(f, "{}{region}", if nth == 0 { start } else { ", " })?;
                        }
                        if !regions.is_empty() {
                            f.write_str(")")?;
                        }
                    }
                }
                f.write_str(if is_apart { ")" } else { "" })
            }
            TyKind::Closure(ClosureTy { def, args }) => {
                let (program, naming) = (self.program, self.naming);
                let path = DefPath {
                    program,
                    def,
                    naming,
                };
                write!(f, "{path}{}", self.args(&program.types.args[args]))
            }
            TyKind::Adt { def, args } => {
                let program = self.program;
                self.def(def, f)?;
                self.args(&program.types.args[args]).fmt(f)
            }
            TyKind::Param(param) => f.write_str(&self.program.symbols[param.name]),
            TyKind::Assoc(assoc) => {
                let program = self.program;
                let item = &program.symbols[program.defs[assoc.item].name];
                write!(f, "{}.{item}", self.part(program.args_ty(assoc.args, 0)))
            }
            TyKind::Tuple(fields) => {
                f.write_str("(")?;
                for (nth, field) in self.program.types.tuples[fields].iter().enumerate() {
                    if nth > 0 {
                        f.write_str(", ")?;
                    }
                    let name = &self.program.symbols[field.name];
                    write!(f, "{name}: {}", self.part(field.ty))?;
                }
                f.write_str(")")
            }
            TyKind::Ref {
                mutability,
                pointee,
            } => {
                f.write_str(match mutability {
                    Mutability::Shared => "&",
                    Mutability::Mutable => "&mut ",
                })?;
                self.part_before(pointee, self.tail).fmt(f)
            }
            TyKind::Infer(var) => f.write_str(match var.kind {
                VarKind::Int => "{integer}",
                VarKind::Float => "{float}",
                VarKind::Any => "_",
            }),
            TyKind::Error => f.write_str("{error}"),
        }
    }
}

/// A trait with its arguments but `Self`, shown as a program writes it.
#[derive(Debug, Clone, Copy)]
struct TraitName<'p> {
    program: &'p Program,
    of: TraitRef,
    naming: Naming,
}

impl fmt::Display for TraitName<'_> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let Self {
            program,
            of,
            naming,
        } = *self;
        naming.def(program, of.def, f)?;
        ArgsText {
            program,
            args: &program.types.args[of.args][1..],
            naming,
        }
        .fmt(f)
    }
}
