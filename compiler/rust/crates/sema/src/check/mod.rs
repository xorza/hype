use alloc::string::String;
use alloc::vec::Vec;
use core::mem;
use core::ops::Range;
use core::slice;

use collections::{BitSet, IdList, IndexMap, ListPool, SideTable, Table, index};
use source::Location;
use syntax::{Function, Mutability, Node, NodeId, NodeList, Safety, TokenId, TokenKind};

use crate::borrowck::{Body, Borrowck, SameRegions};
use crate::check::closure::ClosureFrame;
use crate::check::effects::InForce;
use crate::check::infer::InferTable;
use crate::check::pattern::{OrFrame, OrName, PatName};
use crate::check::statement::ArmValues;
use crate::check::usefulness::{Arm, Finding, Side, Usefulness};
use crate::hir::{
    Binding, BindingId, Borrow, Capture, ClosureBody, Expr, ExprId, Hir, Pat, PatId, Role,
};
use crate::mir::Mir;
use crate::mir::dataflow::{Dataflow, MovedUse, Unclosed};
use crate::mir::elaborate::Elaborator;
use crate::mir::lower::{Branches, Lowerer, Root};
use crate::mir::move_paths::MovePaths;
use crate::program::Program;
use crate::program::builtin::Builtin;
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
use crate::program::ty::{
    Arg, ArgsId, AssocTy, DynTy, FnTy, ThreadMarks, TupleField, TyId, TyKind,
};
use crate::program::types::NODES_MAX;
use crate::program::unbuilt::Unbuilt;
use crate::program::used_effect::Passing;
use crate::resolve::{Local, MarkedArg, Named, Resolver};
use crate::value::Value;

mod call;
mod closure;
mod comptime_value;
mod construct;
mod effects;
mod fallible;
mod fit;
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
mod usefulness;

/// Checks the body of each function: builds its [`Hir`], from one with no error its `Mir`,
/// and holds that to what it moves. One body at a time: the tables below are the body's, and
/// start over with the next.
pub(crate) struct Checker<'p> {
    names: Resolver<'p>,
    exprs: Table<Expr>,
    tys: SideTable<Expr, TyId>,
    /// Where each expression is written, in the tree of the function's file.
    nodes: SideTable<Expr, NodeId>,
    lists: ListPool<Expr>,
    bindings: Table<Binding>,
    /// Where each binding's name is written, by the binding's index.
    binding_tokens: Vec<TokenId>,
    pats: Table<Pat>,
    pat_tys: SideTable<Pat, TyId>,
    pat_nodes: SideTable<Pat, NodeId>,
    pat_lists: ListPool<Pat>,
    /// The patterns of the lists being built, the innermost last.
    pat_stack: Vec<PatId>,
    /// The pattern of each field of the struct, variant and tuple patterns being built, the
    /// innermost last: a run of the fields of each.
    pat_slots: Vec<Option<PatId>>,
    /// The names the pattern being checked binds.
    pat_names: Vec<PatName>,
    /// How many patterns of a loop's variant, `v(a)`, the body has so far.
    loop_variants: u32,
    /// The `A | B` patterns being checked, the innermost last.
    or_frames: Vec<OrFrame>,
    /// The names the first sides of `or_frames` bind.
    or_names: Vec<OrName>,
    /// The sides of the `A | B` patterns being checked, each one's a run.
    side_nodes: Vec<NodeId>,
    /// The `let`s with a pattern, the `match`es and the patterns of `is` of the body,
    /// held to what they match once every literal has its value.
    matched: Vec<Matched>,
    /// The fields of a tuple being built.
    tuple_fields: Vec<TupleField>,
    /// How many loops were around the deferred call being checked, where one is: a jump
    /// leaves no deferred call.
    defer_loops: Option<usize>,
    infer: InferTable,
    /// The number literals of the statement being checked.
    literals: Vec<Literal>,
    /// The generic arguments of the body that were left to infer.
    inferred: Vec<Inferred>,
    /// The type arguments of the body that a parameter's marks are asked of once each is
    /// known: each inferred one, and one a method takes from its receiver.
    held: Vec<MarkedArg>,
    /// What was asked of a type of the body that a later statement may state.
    asked: Vec<Asked>,
    /// The bounds of the body's calls.
    obligations: Vec<Obligation>,
    /// The values taken as ones that go to another thread.
    crossings: Vec<Crossing>,
    /// The arguments of the types being resolved, the innermost last.
    arg_stack: Vec<Arg>,
    /// The calls of the body that the compiler wrote to lend what a place leads to. One the program
    /// wrote is in none, and stays what it is.
    lendings: IndexMap<ExprId, Lending>,
    /// The operands of `-` in the statement being checked whose type is not stated yet.
    negations: Vec<ExprId>,
    /// The bindings of the arm whose guard is being checked, by position, for each guard around
    /// the place being checked: a guard reads them alone.
    guards: Vec<Range<u32>>,
    /// The loops around the place being checked, the innermost last.
    loops: Vec<LoopFrame>,
    /// How many turns the `comptime for` loops of the body are unrolled to so far.
    turn_count: u32,
    /// How many `unsafe` blocks are around the place being checked.
    unsafe_depth: u32,
    /// The effects that may be used at the place being checked, the innermost last.
    in_force: Vec<InForce>,
    /// The function, or the comptime value, whose body is being checked.
    function: Option<DefId>,
    /// The names a comptime value of the body sees, as [`Resolver::outer_scope`] gives
    /// them.
    scope: Vec<(Symbol, Local)>,
    /// The condition of a `comptime if` or an `@when` that is being computed.
    condition: Option<NodeId>,
    /// What the function, or the closure of it being checked, returns.
    ret: TyId,
    /// The call whose arguments are being checked, the innermost.
    called: Option<Called>,
    /// The expressions of the lists being built, the innermost last.
    stack: Vec<ExprId>,
    /// Which fields the struct values being built have set, the innermost last.
    set_fields: Vec<bool>,
    /// What a literal holds as it is read: a float's digits, or a string's text.
    text: String,
    /// The uses of a body's places after their moves.
    moved_uses: Vec<MovedUse>,
    /// Where one body moves a part out of a value with a destructor, and its type.
    destroyed_moves: Vec<(NodeId, TyId)>,
    /// The must-close values of a body that end unclosed.
    unclosed: Vec<Unclosed>,
    /// What the borrows of a body break.
    borrow_errors: Vec<SemaError>,
    /// What the calls of the bodies checked so far go by.
    same: SameRegions,
    /// The closure whose body is being checked.
    closure_frames: Vec<ClosureFrame>,
    /// The closures of the body, in the order written.
    closures: Vec<ClosureBody>,
    /// What each closure of the body captures, each one's a run.
    captures: Vec<Capture>,
    /// The closures of the body, which end as it does.
    closure_defs: Vec<DefId>,
    unit: TyId,
    bool: TyId,
    never: TyId,
    /// `&Str`, a string literal's.
    text_ref: TyId,
    error: TyId,
}

/// A loop around the place being checked.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum LoopFrame {
    /// One that runs, and whether a `break` leaves it.
    Runs { has_break: bool },
    /// A `comptime for`, which is no loop as the program runs.
    Unrolled,
}

/// What patterns are held to what they match.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Matched {
    /// A `let`, whose pattern matches every value.
    Let(ExprId),
    /// A `match`, whose arms cover every value. Those from `looped` on, after an arm of a loop's
    /// variant, may each be left with none, by the type.
    Match { expr: ExprId, looped: Option<usize> },
    /// An `is`, whose pattern leaves some value out, but for one of a loop's variant, which may
    /// be the only one of its type.
    Is { expr: ExprId, is_of_loop: bool },
    /// A pattern that matches every value of its type: a loop's, under `Some`.
    Pat(PatId),
}

/// Whether anything reads the names that an `is` binds.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Names {
    /// What stands after it in an `&&`, or what its condition guards.
    Read,
    Unread,
}

/// A call whose arguments are being checked: the type `ty` of its result, as the function declares
/// it with its parameters inferred, and what the place it is written in takes, `expected`.
#[derive(Debug, Clone, Copy)]
struct Called {
    ty: TyId,
    expected: TyId,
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

/// A number literal whose value is read at the end of its statement, when its type is known.
#[derive(Debug, Clone, Copy)]
struct Literal {
    expr: ExprId,
    /// The literal's own node, where `expr` is written as `-` before it.
    node: NodeId,
    is_negative: bool,
}

/// Generic arguments of `def` left to infer where they are written at `node`: each is
/// stated by the end of the body, or reported.
#[derive(Debug, Clone, Copy)]
struct Inferred {
    def: DefId,
    args: ArgsId,
    node: NodeId,
}

/// What was done with a value whose type, `ty`, had an argument no statement before it states,
/// taken to be allowed: asked again once the body's types are known.
#[derive(Debug, Clone, Copy)]
struct Asked {
    ty: TyId,
    at: Location,
    what: Question,
}

/// What a type is asked where a value of it is used.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Question {
    Allowed(Use),
    /// Whether the place this expression moves is copied: the move is the place then.
    Moved(ExprId),
    /// Whether it is no value, as a statement's is.
    Discarded,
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

/// What a call the compiler wrote lends, as shared until the place is changed.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Lending {
    /// What `Index.index` gives of what is indexed.
    Index,
    /// The value of a `Box`.
    Box,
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

/// A bound of a function called, the `bound` of the program's `predicates`, which its
/// arguments `args` at `node` are held to once the body's types are known.
#[derive(Debug, Clone, Copy)]
struct Obligation {
    bound: u32,
    callee: DefId,
    args: ArgsId,
    node: NodeId,
}

/// A value of the type `ty` taken at `node` as one of a `fn` or a `dyn` that says `threads`,
/// which it is held to once the body's types are known.
#[derive(Debug, Clone, Copy)]
struct Crossing {
    ty: TyId,
    threads: ThreadMarks,
    node: NodeId,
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
            exprs: Table::new(),
            tys: SideTable::new(),
            nodes: SideTable::new(),
            lists: ListPool::new(),
            bindings: Table::new(),
            binding_tokens: Vec::new(),
            pats: Table::new(),
            pat_tys: SideTable::new(),
            pat_nodes: SideTable::new(),
            pat_lists: ListPool::new(),
            pat_stack: Vec::new(),
            pat_slots: Vec::new(),
            pat_names: Vec::new(),
            loop_variants: 0,
            or_frames: Vec::new(),
            or_names: Vec::new(),
            side_nodes: Vec::new(),
            matched: Vec::new(),
            tuple_fields: Vec::new(),
            defer_loops: None,
            infer: InferTable::default(),
            literals: Vec::new(),
            inferred: Vec::new(),
            held: Vec::new(),
            asked: Vec::new(),
            lendings: IndexMap::new(),
            obligations: Vec::new(),
            crossings: Vec::new(),
            arg_stack: Vec::new(),
            negations: Vec::new(),
            guards: Vec::new(),
            loops: Vec::new(),
            turn_count: 0,
            unsafe_depth: 0,
            in_force: Vec::new(),
            function: None,
            scope: Vec::new(),
            condition: None,
            ret: unit,
            called: None,
            stack: Vec::new(),
            set_fields: Vec::new(),
            text: String::new(),
            moved_uses: Vec::new(),
            destroyed_moves: Vec::new(),
            unclosed: Vec::new(),
            borrow_errors: Vec::new(),
            same: SameRegions::default(),
            closure_frames: Vec::new(),
            closures: Vec::new(),
            captures: Vec::new(),
            closure_defs: Vec::new(),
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
                DefKind::Comptime => {
                    let at = self.names.program.def_location(def);
                    // What is wrong with it is reported.
                    let _value = self.names.program.comptime(def, at, &[]);
                }
                DefKind::Struct
                | DefKind::Enum
                | DefKind::Trait
                | DefKind::Effect
                | DefKind::AssocType
                | DefKind::TypeName
                | DefKind::Closure => {}
            }
        }
        self.markers();
    }

    /// Checks the body of the function `def` with a checker of its own, where a comptime
    /// value that runs it asks for it before the check of every body reaches it.
    pub(crate) fn check_body(program: &mut Program, def: DefId) {
        let module = program.defs[def].module;
        Checker::new(Resolver::new(program, module)).function(def);
    }

    /// Checks the function `def`, where it is not checked yet: its signature, and its body,
    /// which becomes its `Mir` where nothing is wrong with it.
    fn function(&mut self, def: DefId) {
        if self.names.program.bodies[def] != Lazy::Pending {
            return;
        }
        self.names.program.bodies[def] = Lazy::Running;
        self.function = Some(def);
        let dyn_count = self.names.program.dyns_written.len();
        let Def { kind, node, .. } = self.names.program.defs[def];
        self.names.enter_function(def);
        // What is reported from here on is wrong with this function: a comptime value it
        // names, which fails, fails it too.
        let error_count = self.names.program.errors.len();
        self.body(def, kind, node, error_count, dyn_count);
        self.end_body();
        let body = if self.names.program.errors.len() == error_count {
            Ok(())
        } else {
            Err(Reported(()))
        };
        self.names.program.bodies[def] = Lazy::Done(body);
        for closure in self.closure_defs.drain(..) {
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
            (DefKind::ExternFn, Some(body)) => {
                let at = self.names.at(body);
                self.names
                    .error(SemaError::Resolve(ResolveError::ExternBody { at }));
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
        self.ret = signature.ret;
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
                let first = self.binding_tokens[index::to_usize(first.index())];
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
            self.in_force.clear();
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
        self.settle_inferred();
        self.settle_asked();
        // Every literal and every argument has its type by now, so no type is a variable
        // past this.
        for expr in self.exprs.ids() {
            let ty = self.resolved(self.tys[expr]);
            self.tys[expr] = self.bounded(ty, self.nodes[expr]);
            debug_assert!(!matches!(self.kind(self.tys[expr]), TyKind::Infer(_)));
            if let Expr::Call { generics, .. } = self.exprs[expr] {
                match self.resolved_args(generics) {
                    Ok(resolved) => {
                        let Expr::Call { generics, .. } = &mut self.exprs[expr] else {
                            unreachable!("matched above");
                        };
                        *generics = resolved;
                    }
                    Err(Reported(())) => self.tys[expr] = self.error,
                }
            }
        }
        self.check_variadic();
        for binding in self.bindings.ids() {
            self.bindings[binding].ty = self.resolved(self.bindings[binding].ty);
        }
        for pat in self.pats.ids() {
            self.pat_tys[pat] = self.resolved(self.pat_tys[pat]);
        }
        self.settle_closures();
        // What is read of the fields of a type with arguments, from here on, is found once.
        let program = &mut *self.names.program;
        for &ty in self.tys.iter().chain(self.pat_tys.iter()) {
            program.fill(ty);
        }
        self.check_matched();
        self.settle_obligations();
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
        let hir = Hir {
            exprs: mem::take(&mut self.exprs),
            tys: mem::take(&mut self.tys),
            nodes: mem::take(&mut self.nodes),
            lists: mem::take(&mut self.lists),
            bindings: mem::take(&mut self.bindings),
            pats: mem::take(&mut self.pats),
            pat_tys: mem::take(&mut self.pat_tys),
            pat_nodes: mem::take(&mut self.pat_nodes),
            pat_lists: mem::take(&mut self.pat_lists),
            param_count,
            root,
            closures: mem::take(&mut self.closures),
            captures: mem::take(&mut self.captures),
        };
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
        let root = Root::Function { ret: signature.ret };
        let mir = self.lower_checked(def, &hir, root, signature);
        for (nth, closure) in hir.closures.iter().enumerate() {
            let signature = self.names.program.signature(closure.def);
            if let Some(mir) = self.lower_checked(def, &hir, Root::Closure(nth), signature) {
                self.keep_mir(closure.def, mir);
            }
        }
        mir
    }

    /// A body of `hir`, of the function `def`, as its `Mir`, where nothing is wrong with its
    /// moves and its borrows: `root` says which, of `signature`.
    fn lower_checked(
        &mut self,
        def: DefId,
        hir: &Hir,
        root: Root,
        signature: Signature,
    ) -> Option<Mir> {
        let mut lowered_mir = None;
        let env = self.names.env();
        let program = &mut *self.names.program;
        let file = program.def_file(def);
        let lowered = Lowerer::run(program, file, hir, root, env.clone(), Branches::All);
        program.prepare(&lowered.mir, def);
        // A body that neither moves nor ends a value has nothing to hold it to.
        let flow = MovePaths::has_ends(&lowered.mir).then(|| Dataflow::run(program, &lowered.mir));
        // A body with no end has no drop.
        let mut destroying = BitSet::new(lowered.mir.blocks.len());
        if let Some(flow) = &flow {
            flow.uses_after_moves(&lowered, &mut self.moved_uses);
            flow.unclosed(program, &lowered.mir, &mut self.unclosed);
            flow.destroying_drops(program, &lowered.mir, &mut destroying);
            lowered.moves_out_of_destroyed(program, &mut self.destroyed_moves);
        }
        // Borrows are checked on the body as lowered, as rustc checks them before it
        // elaborates drops: a drop that may run a destructor reads what it ends, which
        // elaboration leaves as it is.
        let errors = &mut self.borrow_errors;
        let body = Body {
            def,
            root,
            signature,
        };
        Borrowck::run(program, &mut self.same, body, &lowered, &destroying, errors);
        // A body with something wrong is not run.
        if self.moved_uses.is_empty()
            && self.unclosed.is_empty()
            && self.destroyed_moves.is_empty()
            && self.borrow_errors.is_empty()
        {
            let (mir, flow) = if lowered.has_unchosen {
                // What no `comptime` chooses has nothing wrong with it, and is left out.
                let chosen = Lowerer::run(program, file, hir, root, env, Branches::Chosen);
                let flow =
                    MovePaths::has_ends(&chosen.mir).then(|| Dataflow::run(program, &chosen.mir));
                (chosen.mir, flow)
            } else {
                (lowered.mir, flow)
            };
            lowered_mir = Some(match &flow {
                Some(flow) => Elaborator::run(program, mir, flow),
                None => mir,
            });
        }
        for (node, ty) in self.destroyed_moves.drain(..) {
            let at = self.names.at(node);
            self.names
                .error(SemaError::Place(PlaceError::MoveOutOfDestroyed { ty, at }));
        }
        for MovedUse { used, moved } in self.moved_uses.drain(..) {
            let (at, moved) = (self.names.at(used), self.names.at(moved));
            self.names
                .error(SemaError::Place(PlaceError::UseAfterMove { at, moved }));
        }
        for nth in 0..self.unclosed.len() {
            let Unclosed { name, ended } = self.unclosed[nth];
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
        self.unclosed.clear();
        self.names.program.errors.append(&mut self.borrow_errors);
        lowered_mir
    }

    /// Clears what one body's check holds, for the next.
    fn end_body(&mut self) {
        self.function = None;
        self.names.leave(0);
        self.bindings = Table::new();
        self.binding_tokens.clear();
        self.pats = Table::new();
        self.pat_tys = SideTable::new();
        self.pat_nodes = SideTable::new();
        self.pat_lists = ListPool::new();
        self.matched.clear();
        self.obligations.clear();
        self.crossings.clear();
        self.lendings = IndexMap::new();
        self.infer.clear();
        debug_assert!(self.literals.is_empty());
        debug_assert!(self.inferred.is_empty());
        debug_assert!(self.held.is_empty());
        debug_assert!(self.asked.is_empty());
        debug_assert!(self.arg_stack.is_empty());
        debug_assert!(self.negations.is_empty());
        debug_assert!(self.loops.is_empty());
        debug_assert!(self.stack.is_empty());
        debug_assert!(self.set_fields.is_empty());
        debug_assert!(self.pat_stack.is_empty());
        debug_assert!(self.pat_slots.is_empty());
        debug_assert!(self.pat_names.is_empty());
        debug_assert!(self.guards.is_empty());
        debug_assert!(self.side_nodes.is_empty());
        debug_assert!(self.tuple_fields.is_empty());
        debug_assert_eq!(self.defer_loops, None);
        debug_assert_eq!(self.unsafe_depth, 0);
        debug_assert!(self.in_force.is_empty());
        debug_assert!(self.closure_frames.is_empty());
        self.closures.clear();
        self.captures.clear();
        self.turn_count = 0;
    }

    /// Holds the patterns of each `let` and `match` of the body to the values they match:
    /// a `match` covers every value, a `let` matches every one, and no value reaches past
    /// what matches it.
    fn check_matched(&mut self) {
        // What is reported states nothing of what is missing.
        let is_reported = self.exprs.iter().any(|&expr| expr == Expr::Error)
            || self
                .pat_tys
                .iter()
                .any(|&ty| self.kind(ty) == TyKind::Error);
        if is_reported {
            return;
        }
        let mut findings = Vec::new();
        let mut tys = Vec::new();
        for nth in 0..self.matched.len() {
            tys.clear();
            let held = self.matched[nth];
            let alone = match held {
                Matched::Pat(pat) => Some(pat),
                Matched::Let(expr) => match self.exprs[expr] {
                    Expr::Let { pat, .. } => Some(pat),
                    _ => unreachable!("pushed as a `let`"),
                },
                Matched::Is { expr, .. } => match self.exprs[expr] {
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
                } = self.exprs[expr]
                else {
                    unreachable!("pushed as a `match`");
                };
                let scrutinees = &self.lists[scrutinees];
                tys.extend(scrutinees.iter().map(|&of| self.tys[of]));
                for &arm in &self.lists[list] {
                    let Expr::Arm { pats, guard, .. } = self.exprs[arm] else {
                        unreachable!("a match's arms are arms");
                    };
                    arms.push(Arm {
                        pats: &self.pat_lists[pats],
                        is_guarded: guard.is_some(),
                    });
                }
                let (first, last) = (scrutinees[0], scrutinees[scrutinees.len() - 1]);
                let at = self.names.at_run(self.nodes[first], self.nodes[last]);
                (at, looped)
            } else {
                let pat = alone.as_ref().expect("all but a `match` have one pattern");
                tys.push(self.pat_tys[*pat]);
                arms.push(Arm {
                    pats: slice::from_ref(pat),
                    is_guarded: false,
                });
                (self.names.at(self.pat_nodes[*pat]), None)
            };
            // No value of `Never` is made.
            let is_held = |&ty: &TyId| !matches!(self.kind(ty), TyKind::Error | TyKind::Never);
            if !tys.iter().all(is_held) {
                continue;
            }
            let usefulness = Usefulness {
                program: self.names.program,
                package: self.names.program.modules[self.names.module()].package,
                pats: &self.pats,
                tys: &self.pat_tys,
                lists: &self.pat_lists,
                exprs: &self.exprs,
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
                            Side::Pat(pat) => self.names.at(self.pat_nodes[pat]),
                            Side::Arm(nth) => {
                                let pats = arms[nth].pats;
                                let (first, last) = (pats[0], pats[pats.len() - 1]);
                                self.names
                                    .at_run(self.pat_nodes[first], self.pat_nodes[last])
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
        let id = self.exprs.push(expr);
        let ty_row = self.tys.push(ty);
        debug_assert_eq!(ty_row, id);
        let node_row = self.nodes.push(node);
        debug_assert_eq!(node_row, id);
        id
    }

    /// Where an expression is written.
    fn node(&self, expr: ExprId) -> NodeId {
        self.nodes[expr]
    }

    /// An expression that stands where an error is already reported.
    fn error_expr(&mut self, node: NodeId) -> ExprId {
        self.push(Expr::Error, self.error, node)
    }

    fn unbuilt(&mut self, what: Unbuilt, node: NodeId) -> ExprId {
        self.names.unbuilt(what, node);
        self.error_expr(node)
    }

    /// The list of the expressions pushed on the stack since it was `mark` long.
    fn take_list(&mut self, mark: usize) -> IdList<Expr> {
        let list = self.lists.push(&self.stack[mark..]);
        self.stack.truncate(mark);
        list
    }

    /// The type `ty` stands for now, what it refers to and the fields of a tuple with it.
    fn resolved(&mut self, ty: TyId) -> TyId {
        let ty = self.infer.resolve(&self.names.program.types, ty);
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
                let mark = self.tuple_fields.len();
                let mut is_changed = false;
                for nth in 0..self.names.program.types.tuples[fields].len() {
                    let field = self.names.program.types.tuples[fields][nth];
                    let inner = self.resolved(field.ty);
                    is_changed |= inner != field.ty;
                    self.tuple_fields.push(TupleField {
                        name: field.name,
                        ty: inner,
                    });
                }
                let ty = if is_changed {
                    let mut fields = self.tuple_fields.split_off(mark);
                    let ty = self.names.program.tuple(&mut fields);
                    self.tuple_fields.extend(fields);
                    ty
                } else {
                    ty
                };
                self.tuple_fields.truncate(mark);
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
                match self.infer.resolve_value(values, len) {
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
        let mark = self.arg_stack.len();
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
            self.arg_stack.push(arg);
        }
        let resolved = result.map(|()| {
            self.names
                .program
                .types
                .args
                .intern(&self.arg_stack[mark..])
        });
        self.arg_stack.truncate(mark);
        resolved
    }

    /// The type of an expression, as far as it is known now.
    fn ty(&mut self, expr: ExprId) -> TyId {
        self.resolved(self.tys[expr])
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
            let name = self.bindings[binding].name;
            self.names.declare_local(name, Local::Binding(binding));
        }
        binding
    }

    /// A binding written at `token`, under no name yet.
    fn push_binding(&mut self, token: TokenId, ty: TyId, mutability: Mutability) -> BindingId {
        let name = self.names.symbol(token);
        self.binding_tokens.push(token);
        self.bindings.push(Binding {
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
            _ => self.unbuilt(Unbuilt::Expr, node),
        }
    }

    fn name(&mut self, node: NodeId, expect: Expect) -> ExprId {
        if self.is_test_word(node) {
            // This compiler checks the tests, and builds none.
            return self.constant(Value::Bool(false), self.bool, node);
        }
        let token = self.names.first_token(node);
        let name = self.names.symbol(token);
        match self.names.local(name) {
            Some(Local::Binding(binding)) => {
                self.capture(binding, node);
                return self.push(Expr::Binding(binding), self.bindings[binding].ty, node);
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
            Named::Builtin(Builtin::Unchecked) => return self.unbuilt(Unbuilt::TypeName, node),
            Named::Module(_) | Named::Builtin(_) => {}
        }
        self.expected(Expected::Value, node);
        self.error_expr(node)
    }

    fn expected(&mut self, what: Expected, node: NodeId) {
        let at = self.names.at(node);
        self.names
            .error(SemaError::Resolve(ResolveError::Expected { what, at }));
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
