use alloc::string::String;
use alloc::vec::Vec;
use core::{mem, slice};

use collections::{BitSet, IdList, index};
use source::Location;
use syntax::{Function, Mutability, Node, NodeId, NodeList, Safety, TokenId, TokenKind};

use crate::borrowck::{Body, Borrowck, ClosureAsks, Same, SameRegions};
use crate::check::body_tables::{BodyTables, Matched};
use crate::check::flow::Flow;
use crate::check::statement::ArmValues;
use crate::check::usefulness::{Arm, Finding, Side, Usefulness};
use crate::check::walk::Walk;
use crate::hir::{Binding, BindingId, Borrow, Expr, ExprId, Hir, Role};
use crate::mir::Mir;
use crate::mir::dataflow::{Dataflow, MovedUse, Unclosed};
use crate::mir::elaborate::Elaborator;
use crate::mir::lower::{Branches, Lowerer, Root};
use crate::mir::move_paths::MovePaths;
use crate::program::Program;
use crate::program::def::{Def, DefId, DefKind, Parent};
use crate::program::error::SemaError;
use crate::program::error::comptime_error::ComptimeError;
use crate::program::error::lang_error::LangError;
use crate::program::error::pattern_error::PatternError;
use crate::program::error::place_error::{CaptureWhy, PlaceError, Through};
use crate::program::error::resolve_error::{Expected, ResolveError};
use crate::program::generic_param::GenericKind;
use crate::program::impl_block::Owner;
use crate::program::instance::Instance;
use crate::program::lazy::Lazy;
use crate::program::module::ModuleId;
use crate::program::package::Symbol;
use crate::program::reported::Reported;
use crate::program::signature::Signature;
use crate::program::trait_ref::BoundedAssoc;
use crate::program::ty::{Arg, ArgsId, AssocTy, DynTy, FnTy, TupleField, TyId, TyKind};
use crate::program::types::NODES_MAX;
use crate::program::used_effect::Passing;
use crate::resolve::{Local, Named, Resolver};
use crate::value::Value;

mod body_tables;
mod call;
mod closure;
mod comptime_value;
mod construct;
mod effects;
mod fallible;
mod fit;
mod flow;
mod format;
mod infer;
mod iteration;
mod literal;
mod marker;
mod number;
mod operator;
mod overload;
mod pattern;
mod place;
mod reflection;
mod statement;
mod traits;
mod unread;
mod usefulness;
mod walk;

/// Checks the body of each function: builds its [`Hir`], from one with no error its `Mir`,
/// and holds that to what it moves. One body at a time: the tables below are the body's, and
/// start over with the next.
pub(crate) struct Checker<'p> {
    names: Resolver<'p>,
    body: BodyTables,
    flow: Flow,
    walk: Walk,
    /// The names a comptime value of the body sees, as [`Resolver::outer_scope`] gives
    /// them.
    scope: Vec<(Symbol, Local)>,
    /// What a literal holds as it is read: a float's digits, or a string's text.
    text: String,
    /// What the calls of the bodies checked so far go by.
    same: SameRegions,
    unit: TyId,
    bool: TyId,
    never: TyId,
    /// `&Str`, a string literal's.
    text_ref: TyId,
    error: TyId,
}

/// Whether anything reads the names that an `is` binds.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Names {
    /// What stands after it in an `&&`, or what its condition guards.
    Read,
    Unread,
}

/// What the place an expression is written in takes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Expect {
    /// Anything: the expression states its own type.
    None,
    Type(TyId),
    /// The function's result, of its type: a place written there is moved out of with no
    /// `.move()`.
    Returned(TyId),
    /// The type of a value a `Box` is made of, `ty`, where the place states a `Box` of a `fn`:
    /// a closure written there is taken as that `fn` is, and is a value of its own type.
    Boxed {
        ty: TyId,
        fn_ty: FnTy,
    },
    /// No value: the place drops what it is given, so a value there would be lost.
    Discard,
}

impl Expect {
    /// The type the place states, where it states one.
    const fn ty(self) -> Option<TyId> {
        match self {
            Self::Type(ty) | Self::Returned(ty) | Self::Boxed { ty, .. } => Some(ty),
            Self::None | Self::Discard => None,
        }
    }
}

/// How a place an expression names is reached.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Reach {
    /// A binding, or a part of one: the body's own to give away.
    Owned,
    /// Through a reference or a pointer: what is not copied stays where it is.
    Borrowed(Through),
    /// A value of an array or a slice, or a part of one: what is not copied stays where it
    /// is, as the array is given away whole.
    Indexed,
    /// A binding the closure being checked captures, or a part of one, which the closure
    /// does not own, as `why` says.
    Captured(BindingId, CaptureWhy),
    /// A binding of an arm, or a part of one, in the arm's guard.
    Guarded(BindingId),
}

/// What a value with fields is of, whose fields are set or matched by name.
#[derive(Debug, Clone, Copy)]
enum FieldsOf {
    Struct {
        def: DefId,
        args: ArgsId,
    },
    Variant {
        ty: TyId,
        variant: u32,
    },
    /// A tuple, its type.
    Tuple(TyId),
}

/// A field's name, and where it is written, or what gives it.
#[derive(Debug, Clone, Copy)]
struct FieldName {
    symbol: Symbol,
    at: Location,
    /// Whether the name itself is written there, and no expression that gives it.
    is_written: bool,
}

/// How a place is changed.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Change {
    Assign,
    /// Lent as `&mut`, written or as a method's `self`: a value in no place is lent too.
    Borrow,
}

/// What a value is used for that not every type allows.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Use {
    /// Given to another with no `.move()`, out of the place reached so: it is copied.
    Given(Reach),
    /// Bound by a pattern as a part of the place reached so: it is copied.
    Bound(Reach),
    /// Ended by `.drop()`, as no must-close value is.
    Dropped,
    /// An error that `catch _` drops: as `Dropped`.
    ErrorDropped,
    /// Held by a closure, which no must-close value is.
    Captured,
}

/// The generic arguments an expression states of what it names.
#[derive(Clone, Copy, Debug)]
enum StatedArgs {
    None,
    /// Those in `[]` after it: the first ones.
    First(NodeList),
    /// Those of `Self` or of a name for a type, which has every argument.
    Own(ArgsId),
}

impl StatedArgs {
    fn own(args: Option<ArgsId>) -> Self {
        args.map_or(Self::None, Self::Own)
    }

    /// Those in `[]`, where any are.
    const fn first(self) -> Option<NodeList> {
        match self {
            Self::First(args) => Some(args),
            Self::None | Self::Own(_) => None,
        }
    }
}

/// Whether generic arguments of something named are left to infer.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Inference {
    None,
    Some,
}

impl Inference {
    /// Whether any of two runs of arguments is left to infer.
    const fn or(self, other: Self) -> Self {
        match (self, other) {
            (Self::None, Self::None) => Self::None,
            _ => Self::Some,
        }
    }
}

/// What stands before the dot of a call, where a type or a trait does.
#[derive(Debug, Clone, Copy)]
enum BeforeDot {
    Type(Owner),
    /// A type parameter, or a trait's `Self`, which takes its functions from its bounds.
    Param(TyId),
    Trait(DefId),
    /// An effect, whose operations are called on what is in force for it.
    Effect(DefId),
}

/// How long the lists of a statement were when it began.
#[derive(Debug, Clone, Copy)]
struct Marks {
    literals: usize,
    negations: usize,
}

impl<'p> Checker<'p> {
    pub(crate) fn new(mut names: Resolver<'p>) -> Self {
        let unit = names.intern(TyKind::Unit);
        let bool = names.intern(TyKind::Bool);
        let never = names.intern(TyKind::Never);
        let text = names.intern(TyKind::Str);
        let text_ref = names.reference(Mutability::Shared, text);
        let error = names.intern(TyKind::Error);
        Self {
            names,
            body: BodyTables::default(),
            flow: Flow::new(None),
            walk: Walk::default(),
            scope: Vec::new(),
            text: String::new(),
            same: SameRegions::default(),
            unit,
            bool,
            never,
            text_ref,
            error,
        }
    }

    /// Checks every function of the program that is not checked yet, and computes every
    /// `comptime` binding of a module, named or not, but for what the compiler
    /// [brings](Program::is_brought).
    pub(crate) fn run(mut self) {
        for def in self.names.program.defs.ids() {
            if self.names.program.is_brought(def) {
                continue;
            }
            match self.names.program.defs[def].kind {
                DefKind::Fn | DefKind::ExternFn => self.function(def),
                DefKind::Comptime if !self.names.program.generics[def].is_empty() => {
                    let at = self.names.program.def_location(def);
                    // What is wrong with it is reported.
                    let _ty = self.names.program.constant_ty(def, at);
                    self.function(def);
                }
                DefKind::Comptime => {
                    let at = self.names.program.def_location(def);
                    // What is wrong with it is reported.
                    let _value = self.names.program.comptime(def, at, &[]);
                }
                DefKind::AssocType => self.assoc_type(def),
                DefKind::Struct
                | DefKind::Enum
                | DefKind::Trait
                | DefKind::Effect
                | DefKind::TypeName
                | DefKind::Closure => {}
            }
        }
        self.markers();
    }

    /// Holds what an impl gives for an associated type, `def`, to each bound of the trait's that writes
    /// a reference for any.
    fn assoc_type(&mut self, def: DefId) {
        let program = &mut *self.names.program;
        let Def { name, parent, .. } = program.defs[def];
        let Parent::Impl(block) = parent else {
            return;
        };
        let (Some(header), Some(&Lazy::Done(Ok(ty)))) = (
            program.impls[block].header(),
            program.assoc_values.get(&def),
        ) else {
            return;
        };
        for nth in 0..program.bounded_assocs.len() {
            let BoundedAssoc { trait_def, item } = program.bounded_assocs[nth];
            if trait_def != header.def || program.defs[item].name != name {
                continue;
            }
            for bound in program.own_assoc_bounds(item) {
                let bound = program.predicates[index::to_usize(bound)];
                let same = Same::of_assoc(program, header, ty, bound.trait_ref);
                let bound_at = program.location(trait_def, bound.node);
                let error = same.error(program.def_location(def), Some(bound_at));
                program.errors.extend(error);
            }
        }
    }

    /// Checks the body of the function `def` with a checker of its own, where a comptime
    /// value that runs it asks for it before the check of every body reaches it.
    pub(crate) fn check_body(program: &mut Program, def: DefId) {
        let module = program.defs[def].module;
        Checker::new(Resolver::new(program, module)).function(def);
    }

    /// Checks `def`, a function or a constant of a block with parameters, where it is not checked
    /// yet: its signature, and its body, which becomes its `Mir` where nothing is wrong with it.
    fn function(&mut self, def: DefId) {
        if self.names.program.bodies[def] != Lazy::Pending {
            return;
        }
        self.names.program.bodies[def] = Lazy::Running;
        self.body.function = Some(def);
        let dyn_count = self.names.program.dyns_written.len();
        let Def { kind, node, .. } = self.names.program.defs[def];
        self.names.enter_function(def);
        // What is reported from here on is wrong with this function: a comptime value it
        // names, which fails, fails it too.
        let error_count = self.names.program.errors.len();
        if kind == DefKind::Comptime {
            self.constant_body(def);
        } else {
            self.body(def, kind, node, error_count, dyn_count);
        }
        let closures = self.end_body().closure_defs;
        let body = if self.names.program.errors.len() == error_count {
            Ok(())
        } else {
            Err(Reported(()))
        };
        self.names.program.bodies[def] = Lazy::Done(body);
        for closure in closures {
            self.names.program.bodies[closure] = Lazy::Done(body);
        }
    }

    /// The body of `def`, before which `error_count` errors were told, and `dyn_count` types of a
    /// `dyn` written that are not asked for their trait yet.
    fn body(
        &mut self,
        def: DefId,
        kind: DefKind,
        node: NodeId,
        error_count: usize,
        dyn_count: usize,
    ) {
        let Function {
            safety,
            name,
            params,
            variadic,
            ret,
            body,
            ..
        } = self.names.function(node);
        if kind == DefKind::ExternFn && safety == Safety::Safe {
            let word = self.names.token_of(node, TokenKind::KwExtern);
            let at = self.names.at_token(word);
            self.names
                .error(SemaError::Resolve(ResolveError::SafeExtern { at }));
        }
        if let (DefKind::Fn, Some(variadic)) = (kind, variadic) {
            let at = self.names.at_token(variadic);
            self.names
                .error(SemaError::Resolve(ResolveError::VariadicOwn { at }));
        }
        let is_required = matches!(self.names.program.defs[def].parent, Parent::Trait(_));
        // Read first: it finds whether the compiler supplies the function.
        let signature = self.names.signature(def);
        self.names.refuse_dyns(dyn_count);
        let is_intrinsic = self.names.program.intrinsics.contains_key(&def);
        match (kind, body) {
            // A trait's function with no body is one each impl writes, and the compiler
            // supplies an intrinsic's.
            (DefKind::Fn, None) if is_required || is_intrinsic => {}
            (DefKind::Fn, Some(body)) if is_intrinsic => {
                let at = self.names.at(body);
                self.names
                    .error(SemaError::Lang(LangError::IntrinsicBody { at }));
            }
            (DefKind::Fn, None) => {
                let at = self.names.at_token(name);
                self.names
                    .error(SemaError::Resolve(ResolveError::MissingBody { at }));
            }
            _ => {}
        }
        if (kind == DefKind::ExternFn || safety == Safety::Unsafe)
            && self.names.program.is_unsafe_refused(self.names.module())
        {
            let at = self.names.at_token(name);
            self.names
                .error(SemaError::Resolve(ResolveError::UnsafeRefused { at }));
        }
        let Ok(signature) = signature else {
            self.names.program.assert_reported();
            return;
        };
        self.flow.ret = Some(signature.ret);
        for nth in 0..params.len() {
            let Node::Param {
                mutability,
                name,
                ty: written,
            } = self.names.node(self.names.nth(params, nth))
            else {
                unreachable!("a tree with no error holds whole parameters");
            };
            let ty = self.names.program.types.lists[signature.params][index::to_usize(nth)];
            // Parameters are declared together, so none hides another: only they are
            // visible here.
            let symbol = self.names.symbol(name);
            if let Some(first) = self.binding_named(symbol) {
                let first = self.body.binding_tokens[index::to_usize(first.index())];
                let (at, first) = (self.names.at_token(name), self.names.at_token(first));
                self.names
                    .error(SemaError::Resolve(ResolveError::Redeclared { at, first }));
            }
            self.declare(name, ty, mutability);
            if kind == DefKind::ExternFn && !self.is_passed_in_a_register(ty) {
                let at = self.names.at(written);
                self.names
                    .error(SemaError::Resolve(ResolveError::ExternType { at }));
            }
        }
        // A result may also be none at all.
        if let (DefKind::ExternFn, Some(written)) = (kind, ret)
            && !self.is_passed_in_a_register(signature.ret)
            && !matches!(self.kind(signature.ret), TyKind::Unit | TyKind::Never)
        {
            let at = self.names.at(written);
            self.names
                .error(SemaError::Resolve(ResolveError::ExternType { at }));
        }
        // The body of one that asks what its parameters are is each instance's own.
        if self.names.program.reflects(def) {
            return;
        }
        if let (DefKind::Fn, Some(body)) = (kind, body) {
            let expect = if signature.ret == self.unit {
                Expect::Discard
            } else {
                Expect::Returned(signature.ret)
            };
            let token = self.names.first_token(node);
            let first = index::to_usize(self.names.program.written_count(signature));
            let passed = self.names.program.effects[signature.effects].to_vec();
            let passed = passed
                .iter()
                .filter(|used| used.passing != Passing::Nothing);
            for (nth, used) in (first..).zip(passed) {
                let ty = self.names.program.types.lists[signature.params][nth];
                self.enter_effect(used.def, ty, token);
            }
            let root = self.expr(body, expect);
            self.walk.in_force.clear();
            self.settle_body();
            let param_count = self.names.program.types.lists[signature.params].len();
            let param_count = index::from_usize(param_count);
            if let Some(mir) =
                self.lower_body(def, root, signature, param_count, error_count, dyn_count)
            {
                self.keep_mir(def, mir);
            }
        }
    }

    /// Keeps the `Mir` of `def`, a function or a closure of one: of its one instance where
    /// it has no generic parameters, or of the instance whose body it is.
    fn keep_mir(&mut self, def: DefId, mir: Mir) {
        let program = &mut *self.names.program;
        if program.generics[def].is_empty() {
            let instance = program.specialized.get(&def).copied();
            let instance = instance.unwrap_or_else(|| {
                program.instances.intern(Instance {
                    def,
                    args: Program::NO_ARGS,
                })
            });
            program.keep_mir(instance, mir);
        } else {
            program.generic_mirs.insert(def, mir);
        }
    }

    /// Every type the body inferred, settled: its last statement's, then each expression's,
    /// binding's and pattern's, and what is read of each type found.
    fn settle_body(&mut self) {
        // What the body's value holds is the last statement there is.
        self.settle(Marks {
            literals: 0,
            negations: 0,
        });
        self.settle_put_off();
        self.settle_inferred();
        self.settle_put_off();
        self.settle_asked();
        debug_assert!(self.body.put_off.is_empty());
        // Every literal and every argument has its type by now, so no type is a variable
        // past this.
        for expr in self.body.exprs.ids() {
            let ty = self.resolved(self.body.tys[expr]);
            self.body.tys[expr] = self.bounded(ty, self.body.nodes[expr]);
            debug_assert!(!matches!(self.kind(self.body.tys[expr]), TyKind::Infer(_)));
            if let Expr::Call { generics, .. } = self.body.exprs[expr] {
                match self.resolved_args(generics) {
                    Ok(resolved) => {
                        let Expr::Call { generics, .. } = &mut self.body.exprs[expr] else {
                            unreachable!("matched above");
                        };
                        *generics = resolved;
                    }
                    Err(Reported(())) => self.body.tys[expr] = self.error,
                }
            }
            if let Expr::Constant { def, generics } = self.body.exprs[expr] {
                match self.resolved_args(generics) {
                    Ok(generics) => {
                        self.body.exprs[expr] = Expr::Constant { def, generics };
                        self.settle_constant(expr, def, generics);
                    }
                    Err(Reported(())) => self.body.tys[expr] = self.error,
                }
            }
        }
        self.check_variadic();
        for binding in self.body.bindings.ids() {
            self.body.bindings[binding].ty = self.resolved(self.body.bindings[binding].ty);
        }
        for pat in self.body.pats.ids() {
            self.body.pat_tys[pat] = self.resolved(self.body.pat_tys[pat]);
        }
        self.settle_closures();
        self.refuse_fn_of_closure();
        // A missing bound can leave a field's associated type without a layout.
        self.settle_obligations();
        // What is read of the fields of a type with arguments, from here on, is found once.
        let program = &mut *self.names.program;
        for &ty in self.body.tys.iter().chain(self.body.pat_tys.iter()) {
            program.fill(ty);
        }
        self.check_matched();
        self.settle_hidings();
        self.settle_crossings();
    }

    /// The body checked, as its `Mir`, where nothing is wrong with it, nor with its moves and
    /// its borrows: `root` is its value, of the type `signature` returns. The `Mir` of each
    /// closure in it is kept likewise.
    fn lower_body(
        &mut self,
        def: DefId,
        root: ExprId,
        signature: Signature,
        param_count: u32,
        error_count: usize,
        dyn_count: usize,
    ) -> Option<Mir> {
        self.names.refuse_dyns(dyn_count);
        let hir = self.body.take_hir(param_count, root);
        // Only a body with nothing wrong goes on: one with an error says less than was
        // written.
        let program = &mut *self.names.program;
        program.fill(signature.ret);
        for binding in &hir.bindings {
            program.fill(binding.ty);
        }
        let program = &*program;
        if program.errors.len() != error_count || !hir.is_whole(program, signature.ret) {
            program.assert_reported();
            return None;
        }
        let program = &mut *self.names.program;
        let is_brought = program.is_brought(def);
        if let Some(out) = program.hir_dump.as_mut().filter(|_| !is_brought) {
            let mut text = mem::take(out);
            hir.dump(program, def, signature.ret, &mut text);
            program.hir_dump = Some(text);
        }
        // What an instance alone has may be a `Result` by its arguments.
        if !program.reflects(def) {
            self.warn_unread_results(&hir);
        }
        // A closure before the body it is written in, which answers for what the closure asks.
        let mut asks = ClosureAsks::new();
        for (nth, closure) in hir.closures.iter().enumerate() {
            let signature = self.names.program.signature(closure.def);
            if let Some(mir) =
                self.lower_checked(def, &hir, Root::Closure(nth), signature, &mut asks)
            {
                self.keep_mir(closure.def, mir);
            }
        }
        let root = Root::Function { ret: signature.ret };
        self.lower_checked(def, &hir, root, signature, &mut asks)
    }

    /// A body of `hir`, of the function `def`, as its `Mir`, where nothing is wrong with its
    /// moves and its borrows: `root` says which, of `signature`.
    fn lower_checked(
        &mut self,
        def: DefId,
        hir: &Hir,
        root: Root,
        signature: Signature,
        asks: &mut ClosureAsks,
    ) -> Option<Mir> {
        let mut lowered_mir = None;
        let mut moved_uses = Vec::new();
        // Where the body moves a part out of a value with a destructor, and its type.
        let mut destroyed_moves = Vec::new();
        let mut unclosed = Vec::new();
        let mut borrow_errors = Vec::new();
        let env = self.names.env();
        let program = &mut *self.names.program;
        let file = program.def_file(def);
        let lowered = Lowerer::run(program, file, hir, root, env.clone(), Branches::All);
        program.prepare(&lowered.mir, def).ok()?;
        // A body that neither moves nor ends a value has nothing to hold it to.
        let flow = MovePaths::has_ends(&lowered.mir).then(|| Dataflow::run(&lowered.mir));
        // A body with no end has no drop.
        let mut destroying = BitSet::new(lowered.mir.blocks.len());
        if let Some(flow) = &flow {
            flow.uses_after_moves(&lowered, &mut moved_uses);
            flow.unclosed(program, &lowered.mir, &mut unclosed);
            flow.destroying_drops(program, &lowered.mir, &mut destroying);
            lowered.moves_out_of_destroyed(program, &mut destroyed_moves);
        }
        // Borrows are checked on the body as lowered, as rustc checks them before it
        // elaborates drops: a drop that may run a destructor reads what it ends, which
        // elaboration leaves as it is.
        let errors = &mut borrow_errors;
        let body = Body {
            def,
            root,
            signature,
        };
        Borrowck::run(
            program,
            &mut self.same,
            body,
            &lowered,
            &destroying,
            asks,
            errors,
        );
        // A body with something wrong is not run.
        if moved_uses.is_empty()
            && unclosed.is_empty()
            && destroyed_moves.is_empty()
            && borrow_errors.is_empty()
        {
            let (mir, flow) = if lowered.has_unchosen {
                // What no `comptime` chooses has nothing wrong with it, and is left out.
                let chosen = Lowerer::run(program, file, hir, root, env, Branches::Chosen);
                let flow = MovePaths::has_ends(&chosen.mir).then(|| Dataflow::run(&chosen.mir));
                (chosen.mir, flow)
            } else {
                (lowered.mir, flow)
            };
            lowered_mir = Some(match &flow {
                Some(flow) => Elaborator::run(program, mir, flow),
                None => mir,
            });
        }
        for (node, ty) in destroyed_moves {
            let at = self.names.at(node);
            self.names
                .error(SemaError::Place(PlaceError::MoveOutOfDestroyed { ty, at }));
        }
        for MovedUse { used, moved } in moved_uses {
            let (at, moved) = (self.names.at(used), self.names.at(moved));
            self.names
                .error(SemaError::Place(PlaceError::UseAfterMove { at, moved }));
        }
        for Unclosed { name, ended } in unclosed {
            // A scope ends at its last token, `}`.
            let at = match self.names.node(ended) {
                Node::Block { .. } => {
                    let file = self.names.program.def_file(def);
                    let (_, last) = self.names.program.asts[file].token_range(ended);
                    self.names.at_token(last)
                }
                _ => self.names.at(ended),
            };
            self.names
                .error(SemaError::Place(PlaceError::NotClosed { name, at }));
        }
        self.names.program.errors.append(&mut borrow_errors);
        lowered_mir
    }

    /// Ends the body checked, and gives what was known of it.
    fn end_body(&mut self) -> BodyTables {
        self.names.leave(0);
        debug_assert!(self.walk.is_empty());
        debug_assert!(self.flow.loops.is_empty());
        mem::take(&mut self.body)
    }

    /// Holds the patterns of each `let` and `match` of the body to the values they match:
    /// a `match` covers every value, a `let` matches every one, and no value reaches past
    /// what matches it.
    fn check_matched(&mut self) {
        // What is reported states nothing of what is missing.
        let is_reported = self.body.exprs.iter().any(|&expr| expr == Expr::Error)
            || self
                .body
                .pat_tys
                .iter()
                .any(|&ty| self.kind(ty) == TyKind::Error);
        if is_reported {
            return;
        }
        let mut findings = Vec::new();
        let mut tys = Vec::new();
        for nth in 0..self.body.matched.len() {
            tys.clear();
            let held = self.body.matched[nth];
            let alone = match held {
                Matched::Pat(pat) => Some(pat),
                Matched::Let(expr) => match self.body.exprs[expr] {
                    Expr::Let { pat, .. } => Some(pat),
                    _ => unreachable!("pushed as a `let`"),
                },
                Matched::Is { expr, .. } => match self.body.exprs[expr] {
                    Expr::Is { pat, .. } => Some(pat),
                    _ => unreachable!("pushed as an `is`"),
                },
                Matched::Match { .. } => None,
            };
            let mut arms = Vec::new();
            let (at, looped) = if let Matched::Match { expr, looped } = held {
                let Expr::Match {
                    scrutinees,
                    arms: list,
                } = self.body.exprs[expr]
                else {
                    unreachable!("pushed as a `match`");
                };
                let scrutinees = &self.body.lists[scrutinees];
                tys.extend(scrutinees.iter().map(|&of| self.body.tys[of]));
                for &arm in &self.body.lists[list] {
                    let Expr::Arm { pats, guard, .. } = self.body.exprs[arm] else {
                        unreachable!("a match's arms are arms");
                    };
                    arms.push(Arm {
                        pats: &self.body.pat_lists[pats],
                        is_guarded: guard.is_some(),
                    });
                }
                let (first, last) = (scrutinees[0], scrutinees[scrutinees.len() - 1]);
                let at = self
                    .names
                    .at_run(self.body.nodes[first], self.body.nodes[last]);
                (at, looped)
            } else {
                let pat = alone.as_ref().expect("all but a `match` have one pattern");
                tys.push(self.body.pat_tys[*pat]);
                arms.push(Arm {
                    pats: slice::from_ref(pat),
                    is_guarded: false,
                });
                (self.names.at(self.body.pat_nodes[*pat]), None)
            };
            // No value of `Never` is made, so nothing refers to one.
            let is_held = |&ty: &TyId| {
                let mut ty = ty;
                while let TyKind::Ref { pointee, .. } = self.kind(ty) {
                    ty = pointee;
                }
                !matches!(self.kind(ty), TyKind::Error | TyKind::Never)
            };
            if !tys.iter().all(is_held) {
                continue;
            }
            let usefulness = Usefulness {
                program: self.names.program,
                package: self.names.program.modules[self.names.module()].package,
                pats: &self.body.pats,
                tys: &self.body.pat_tys,
                lists: &self.body.pat_lists,
                exprs: &self.body.exprs,
            };
            usefulness.check(&arms, looped, &tys, &mut findings);
            if let Matched::Is { is_of_loop, .. } = held {
                let is_total = !findings.iter().any(|finding| {
                    matches!(finding, Finding::Missing { .. } | Finding::TooComplex)
                });
                if is_total && !is_of_loop {
                    self.names
                        .error(SemaError::Pattern(PatternError::AlwaysMatches { at }));
                }
                findings.retain(|finding| !matches!(finding, Finding::Missing { .. }));
            }
            #[expect(
                clippy::iter_with_drain,
                reason = "the list is kept for the next `match`, so its room is too"
            )]
            for finding in findings.drain(..) {
                let error = match finding {
                    Finding::Missing { value, grows } => {
                        let missing = self.names.program.symbols.intern(&value);
                        let grows = grows.map(|def| self.names.program.def_location(def));
                        if alone.is_none() {
                            SemaError::Pattern(PatternError::NonExhaustive { missing, grows, at })
                        } else {
                            SemaError::Pattern(PatternError::Refutable { missing, grows, at })
                        }
                    }
                    Finding::Unreachable { side, covered } => {
                        let at_of = |side: Side| match side {
                            Side::Pat(pat) => self.names.at(self.body.pat_nodes[pat]),
                            Side::Arm(nth) => {
                                let pats = arms[nth].pats;
                                let (first, last) = (pats[0], pats[pats.len() - 1]);
                                self.names
                                    .at_run(self.body.pat_nodes[first], self.body.pat_nodes[last])
                            }
                        };
                        SemaError::Pattern(PatternError::Unreachable {
                            at: at_of(side),
                            covered: at_of(covered),
                        })
                    }
                    Finding::TooComplex => {
                        SemaError::Pattern(PatternError::PatternTooComplex { at })
                    }
                };
                self.names.error(error);
            }
        }
    }

    /// The type `ty` of what is written at `node`: one past [`NODES_MAX`] is reported, and is the
    /// error, so no walk of a type meets one.
    fn bounded(&mut self, ty: TyId, node: NodeId) -> TyId {
        if self.names.program.types.facts(ty).node_count <= NODES_MAX {
            return ty;
        }
        let at = self.names.at(node);
        self.names
            .error(SemaError::Resolve(ResolveError::TypeTooLarge { at }));
        self.error
    }

    fn push(&mut self, expr: Expr, ty: TyId, node: NodeId) -> ExprId {
        let ty = self.bounded(ty, node);
        let id = self.body.exprs.push(expr);
        let ty_row = self.body.tys.push(ty);
        debug_assert_eq!(ty_row, id);
        let node_row = self.body.nodes.push(node);
        debug_assert_eq!(node_row, id);
        id
    }

    /// Where an expression is written.
    fn node(&self, expr: ExprId) -> NodeId {
        self.body.nodes[expr]
    }

    /// An expression that stands where an error is already reported.
    fn error_expr(&mut self, node: NodeId) -> ExprId {
        self.push(Expr::Error, self.error, node)
    }

    /// The list of the expressions pushed on the stack since it was `mark` long.
    fn take_list(&mut self, mark: usize) -> IdList<Expr> {
        let list = self.body.lists.push(&self.walk.stack[mark..]);
        self.walk.stack.truncate(mark);
        list
    }

    /// The type `ty` stands for now, what it refers to and the fields of a tuple with it.
    fn resolved(&mut self, ty: TyId) -> TyId {
        let ty = self.body.infer.resolve(&self.names.program.types, ty);
        let facts = self.names.program.types.facts(ty);
        if !(facts.holds_infer || facts.holds_assoc || facts.holds_error) {
            return ty;
        }
        match self.kind(ty) {
            TyKind::Ref {
                mutability,
                pointee,
            } => {
                let inner = self.resolved(pointee);
                if inner == pointee {
                    ty
                } else {
                    self.names.reference(mutability, inner)
                }
            }
            TyKind::Ptr {
                mutability,
                pointee,
            } => {
                // One to an error is the error, as a reference's is.
                let inner = self.resolved(pointee);
                if inner == pointee {
                    ty
                } else if inner == self.error {
                    inner
                } else {
                    self.names.intern(TyKind::Ptr {
                        mutability,
                        pointee: inner,
                    })
                }
            }
            TyKind::Tuple(fields) => {
                let mark = self.walk.tuple_fields.len();
                let mut is_changed = false;
                for nth in 0..self.names.program.types.tuples[fields].len() {
                    let field = self.names.program.types.tuples[fields][nth];
                    let inner = self.resolved(field.ty);
                    is_changed |= inner != field.ty;
                    self.walk.tuple_fields.push(TupleField {
                        name: field.name,
                        ty: inner,
                    });
                }
                let ty = if is_changed {
                    let mut fields = self.walk.tuple_fields.split_off(mark);
                    let ty = self.names.program.tuple(&mut fields);
                    self.walk.tuple_fields.extend(fields);
                    ty
                } else {
                    ty
                };
                self.walk.tuple_fields.truncate(mark);
                ty
            }
            TyKind::Adt { def, args } => match self.resolved_args(args) {
                Ok(resolved) if resolved == args => ty,
                Ok(args) => self.names.intern(TyKind::Adt { def, args }),
                // A type with an argument that is an error is the error.
                Err(Reported(())) => self.error,
            },
            TyKind::Dyn(dyn_ty) => match self.resolved_args(dyn_ty.args) {
                Ok(resolved) if resolved == dyn_ty.args => ty,
                Ok(args) => self.names.intern(TyKind::Dyn(DynTy { args, ..dyn_ty })),
                Err(Reported(())) => self.error,
            },
            TyKind::Fn(FnTy {
                head,
                params,
                ret,
                given,
                given_params,
            }) => {
                let count = self.names.program.types.lists[params].len();
                let mut resolved = Vec::with_capacity(count);
                for nth in 0..count {
                    let param = self.names.program.types.lists[params][nth];
                    resolved.push(self.resolved(param));
                }
                let given = self.settled_given(ret, given);
                let ret = self.resolved(ret);
                if resolved.contains(&self.error) || ret == self.error {
                    return self.error;
                }
                let program = &mut *self.names.program;
                let declared = params;
                let params = program.types.lists.intern(&resolved);
                let given_params = program.given_params_through(declared, given_params, params);
                self.names.intern(TyKind::Fn(FnTy {
                    head,
                    params,
                    ret,
                    given,
                    given_params,
                }))
            }
            TyKind::Array { elem, len } => {
                let resolved = self.resolved(elem);
                let values = &self.names.program.types.values;
                match self.body.infer.resolve_value(values, len) {
                    _ if resolved == self.error => self.error,
                    Ok(resolved_len) if resolved == elem && resolved_len == len => ty,
                    Ok(len) => self.names.intern(TyKind::Array {
                        elem: resolved,
                        len,
                    }),
                    Err(Reported(())) => self.error,
                }
            }
            TyKind::Slice(elem) => match self.resolved(elem) {
                resolved if resolved == elem => ty,
                resolved if resolved == self.error => self.error,
                resolved => self.names.intern(TyKind::Slice(resolved)),
            },
            // What its arguments are known as may name the impl that states it.
            TyKind::Assoc(AssocTy { item, args }) => match self.resolved_args(args) {
                Ok(args) => {
                    let env = self.names.env();
                    let assoc = AssocTy { item, args };
                    let normal = self.names.program.normalize_in(assoc, &env);
                    // What an impl states may hold another.
                    if normal == ty {
                        ty
                    } else {
                        self.resolved(normal)
                    }
                }
                Err(Reported(())) => self.error,
            },
            _ => ty,
        }
    }

    /// Generic arguments as far as they are known now, each resolved: an error where one is.
    fn resolved_args(&mut self, args: ArgsId) -> Result<ArgsId, Reported> {
        let mark = self.walk.arg_stack.len();
        let mut result = Ok(());
        for nth in 0..self.names.program.types.args[args].len() {
            let arg = match self.names.program.types.args[args][nth] {
                Arg::Ty(ty) => {
                    let ty = self.resolved(ty);
                    if ty == self.error {
                        result = Err(Reported(()));
                    }
                    Arg::Ty(ty)
                }
                Arg::Value(value) => {
                    match self
                        .body
                        .infer
                        .resolve_value(&self.names.program.types.values, value)
                    {
                        Ok(value) => Arg::Value(value),
                        Err(reported) => {
                            result = Err(reported);
                            Arg::Value(value)
                        }
                    }
                }
            };
            self.walk.arg_stack.push(arg);
        }
        let resolved = result.map(|()| {
            self.names
                .program
                .types
                .args
                .intern(&self.walk.arg_stack[mark..])
        });
        self.walk.arg_stack.truncate(mark);
        resolved
    }

    /// The type of an expression, as far as it is known now.
    fn ty(&mut self, expr: ExprId) -> TyId {
        self.resolved(self.body.tys[expr])
    }

    fn kind(&self, ty: TyId) -> TyKind {
        self.names.program.types[ty]
    }

    /// The binding a name stands for, where a binding has it.
    fn binding_named(&self, name: Symbol) -> Option<BindingId> {
        match self.names.local(name)? {
            Local::Binding(binding) => Some(binding),
            Local::Payload { .. } | Local::Comptime(_) | Local::Outer | Local::Reflected(_) => None,
        }
    }

    /// Declares a binding at its name. It hides what has the name, a binding or an item,
    /// until the block it is in ends.
    fn declare(&mut self, token: TokenId, ty: TyId, mutability: Mutability) -> BindingId {
        let binding = self.push_binding(token, ty, mutability);
        // The language's name stays the language's.
        if self.names.declarable(token).is_ok() {
            let name = self.body.bindings[binding].name;
            self.names.declare_local(name, Local::Binding(binding));
        }
        binding
    }

    /// A binding written at `token`, under no name yet.
    fn push_binding(&mut self, token: TokenId, ty: TyId, mutability: Mutability) -> BindingId {
        let name = self.names.symbol(token);
        self.body.binding_tokens.push(token);
        self.body.bindings.push(Binding {
            name,
            ty,
            mutability,
            role: Role::Named,
        })
    }

    /// Checks an expression whose value is given to the place it is written in, against
    /// what the place takes. What does not fit is reported, and has the error type from then
    /// on, so the places around it say nothing more.
    fn expr(&mut self, node: NodeId, expect: Expect) -> ExprId {
        self.lent_as(node, expect, Borrow::Mutable)
    }

    /// Checks an argument of a call, as [`expr`](Self::expr): a `&mut` it lends on is lent
    /// in two phases, so the call's other arguments still read what it refers to, as rustc
    /// lends one ([two-phase borrows](https://rustc-dev-guide.rust-lang.org/borrow-check/two-phase-borrows.html)).
    fn argument(&mut self, node: NodeId, expect: Expect) -> ExprId {
        self.lent_as(node, expect, Borrow::TwoPhase)
    }

    /// Checks an expression whose value is given to the place it is written in, a `&mut`
    /// lent on as `lend`.
    fn lent_as(&mut self, node: NodeId, expect: Expect, lend: Borrow) -> ExprId {
        let expr = self.infer_expr(node, expect);
        let expr = self.given(expr, expect, lend);
        self.held_to(expr, expect)
    }

    /// Checks an expression by its own form. `expect` is a hint here: it gives a literal its
    /// type and is handed to the parts whose value is the expression's.
    fn infer_expr(&mut self, node: NodeId, expect: Expect) -> ExprId {
        match self.names.node(node) {
            // What the parentheses stand in decides what is done with what they hold.
            Node::Paren { inner } => self.infer_expr(inner, expect),
            Node::Int | Node::Float => self.literal(node, node, false, expect),
            Node::True => self.constant(Value::Bool(true), self.bool, node),
            Node::False => self.constant(Value::Bool(false), self.bool, node),
            Node::Char => self.char(node),
            Node::Unit => self.constant(Value::Unit, self.unit, node),
            Node::Str { pieces } => self.string(pieces, node, expect),
            Node::Name => self.name(node, expect),
            Node::Closure {
                capture,
                params,
                body,
                ..
            } => self.closure(node, capture, params, body, expect),
            Node::Block { statements } => self.block(statements, node, expect),
            Node::Unsafe { body } => self.unsafe_block(body, node, expect),
            Node::With {
                effect,
                value,
                body,
            } => self.with(effect, value, body, node, expect),
            Node::If {
                condition,
                then,
                otherwise,
            } => self.if_else(condition, then, otherwise, node, expect),
            Node::Comptime { inner } if self.holds_fields(inner) => {
                let at = self.names.at(node);
                self.names
                    .error(SemaError::Comptime(ComptimeError::ComptimeFields { at }));
                self.error_expr(node)
            }
            Node::Comptime { inner } => match self.names.node(inner) {
                Node::For {
                    pattern,
                    iterable,
                    body,
                } => self.comptime_for(pattern, iterable, body, node),
                Node::Match { scrutinees, arms } => {
                    self.comptime_match(scrutinees, arms, node, expect)
                }
                _ => self.comptime_if(inner, node, expect),
            },
            Node::Is { .. } => self.condition_alone(node),
            Node::VariantName { .. } => {
                let at = self.names.at(node);
                self.names
                    .error(SemaError::Pattern(PatternError::VariantOutOfPattern { at }));
                self.error_expr(node)
            }
            Node::While { condition, body } => {
                let scope = self.names.locals_mark();
                let cond = self.condition(condition, Names::Read);
                let (body, _) = self.loop_body(body);
                self.names.leave(scope);
                self.push(Expr::While { cond, body }, self.unit, node)
            }
            Node::For {
                pattern,
                iterable,
                body,
            } => self.for_(pattern, iterable, body, node),
            Node::Loop { body } => {
                let (body, has_break) = self.loop_body(body);
                let ty = if has_break { self.unit } else { self.never };
                self.push(Expr::Loop { body }, ty, node)
            }
            Node::Break => self.jump(Expr::Break, node),
            Node::Continue => self.jump(Expr::Continue, node),
            Node::Return { value } => self.return_(value, node),
            Node::Unary { op, operand } => self.unary(op, operand, node, expect),
            Node::Binary { op, lhs, rhs } => self.binary(op, lhs, rhs, node, expect),
            Node::Range { start, end, limits } => {
                let (Some(start), Some(end)) = (start, end) else {
                    unreachable!("a range with no end is an index's, which reads it itself");
                };
                self.range_value(start, end, limits, node, expect)
            }
            Node::Call { callee, args } => self.call(callee, args, node, expect),
            Node::Field { base, name } => self.field(base, name, node, expect),
            Node::Tuple { fields } => self.tuple_value(fields, node, expect),
            Node::Array { items } => self.array_value(items, node, expect),
            Node::Bracket { base, args } => self.index(base, args, node),
            Node::Match { scrutinees, arms } => {
                self.match_(scrutinees, arms, ArmValues::Written, node, expect)
            }
            Node::Fail { value } => self.fail(value, node),
            Node::Try { value } => self.try_(value, node),
            Node::Else { value, otherwise } => self.else_(value, otherwise, node),
            Node::Catch {
                value,
                name,
                handler,
            } => self.catch(value, name, handler, node),
            Node::Rest => {
                let at = self.names.at(node);
                self.names
                    .error(SemaError::Pattern(PatternError::RestOutsidePattern { at }));
                self.error_expr(node)
            }
            _ => {
                self.expected(Expected::Value, node);
                self.error_expr(node)
            }
        }
    }

    fn name(&mut self, node: NodeId, expect: Expect) -> ExprId {
        if self.is_test_word(node) {
            // This compiler checks the tests, and builds none, nor any bench.
            return self.constant(Value::Bool(false), self.bool, node);
        }
        let token = self.names.first_token(node);
        let name = self.names.symbol(token);
        match self.names.local(name) {
            Some(Local::Binding(binding)) => {
                self.capture(binding, node);
                return self.push(Expr::Binding(binding), self.body.bindings[binding].ty, node);
            }
            Some(Local::Payload { .. }) => {
                let at = self.names.at(node);
                self.names
                    .error(SemaError::Comptime(ComptimeError::PayloadAlone { at }));
                return self.error_expr(node);
            }
            Some(Local::Comptime(def)) => return self.comptime_value(def, node),
            Some(Local::Outer) => {
                let at = self.names.at(node);
                self.names
                    .error(SemaError::Comptime(ComptimeError::NotComptime { at }));
                return self.error_expr(node);
            }
            Some(Local::Reflected(reflected)) => return self.reflected_value(reflected, node),
            None => {}
        }
        if let Some((nth, param)) = self.names.generic_named(name) {
            return match param.kind {
                GenericKind::Value(Ok(ty)) => {
                    let value = self.names.param_value(nth);
                    let ty = self.names.intern(TyKind::Int(ty));
                    self.push(Expr::Literal(value), ty, node)
                }
                GenericKind::Value(Err(Reported(()))) => self.error_expr(node),
                GenericKind::Ty { .. } => {
                    self.expected(Expected::Value, node);
                    self.error_expr(node)
                }
            };
        }
        match self.names.name(token) {
            Ok(named) => self.named_value(named, node, expect),
            Err(Reported(())) => self.error_expr(node),
        }
    }

    /// A name that is no binding, written at `node` where a value is, which `expect` takes.
    fn named_value(&mut self, named: Named, node: NodeId, expect: Expect) -> ExprId {
        match named {
            Named::Def(def) => match self.names.program.defs[def].kind {
                DefKind::Fn | DefKind::ExternFn => return self.function_value(def, node, expect),
                DefKind::TypeName => {
                    if self.names.is_wrong_type_name(def) {
                        return self.error_expr(node);
                    }
                }
                DefKind::Effect => return self.effect_reference(def, node),
                DefKind::Struct | DefKind::Enum | DefKind::Trait => {}
                DefKind::Comptime => return self.comptime_value(def, node),
                DefKind::AssocType => unreachable!("an associated type is named after its type"),
                DefKind::Closure => unreachable!("a closure has no name a program writes"),
            },
            Named::Variant { def, variant } => {
                return self.unit_variant(def, StatedArgs::None, variant, node);
            }
            Named::Module(_) | Named::Builtin(_) => {}
        }
        self.expected(Expected::Value, node);
        self.error_expr(node)
    }

    fn expected(&mut self, what: Expected, node: NodeId) {
        self.names.expected(what, node);
    }

    /// The field's name written at `token`.
    fn field_name(&mut self, token: TokenId) -> FieldName {
        FieldName {
            symbol: self.names.symbol(token),
            at: self.names.at_token(token),
            is_written: true,
        }
    }

    /// The module a name before a dot stands for, where no binding has the name.
    fn module_before_dot(&mut self, base: NodeId) -> Option<ModuleId> {
        let Node::Name = self.names.node(base) else {
            return None;
        };
        let name = self.names.symbol(self.names.first_token(base));
        if self.names.local(name).is_some() {
            return None;
        }
        self.names.imported_module(name)
    }

    /// What a name before a dot or a callee stands for, where no value is: an item that is
    /// no binding, by its name or as a member of a module, with the generic arguments
    /// written after it. `None` where it is something else.
    fn named_before_dot(&mut self, node: NodeId) -> Option<(Result<Named, Reported>, StatedArgs)> {
        match self.names.node(node) {
            Node::Name => {
                let token = self.names.first_token(node);
                let name = self.names.symbol(token);
                // `None` is a value, and `Some` a variant called.
                if self.names.local(name).is_some() || self.names.is_lang_variant(token) {
                    return None;
                }
                let named = self.names.name_with_args(token, node);
                self.with_own(named)
            }
            Node::Field { base, name } => {
                let module = self.module_before_dot(base)?;
                let named = self.names.member_with_args(module, name, node);
                self.with_own(named)
            }
            Node::Bracket { base, args } => {
                let (named, written) = self.named_before_dot(base)?;
                let named = match written {
                    StatedArgs::None => named,
                    StatedArgs::First(_) => {
                        let at = self.names.at(node);
                        Err(self
                            .names
                            .error(SemaError::Resolve(ResolveError::NotGeneric { at })))
                    }
                    StatedArgs::Own(_) => {
                        let at = self.names.at(node);
                        Err(self
                            .names
                            .error(SemaError::Resolve(ResolveError::NotGeneric { at })))
                    }
                };
                Some((named, StatedArgs::First(args)))
            }
            _ => None,
        }
    }

    /// What a name stands for and the arguments it has by itself, but where it is a `comptime`
    /// binding, which is a value.
    fn with_own(
        &self,
        named: Result<(Named, Option<ArgsId>), Reported>,
    ) -> Option<(Result<Named, Reported>, StatedArgs)> {
        match named {
            Ok((Named::Def(def), _)) if self.names.program.defs[def].kind == DefKind::Comptime => {
                None
            }
            Ok((named, own)) => Some((Ok(named), StatedArgs::own(own))),
            Err(reported) => Some((Err(reported), StatedArgs::None)),
        }
    }
}
