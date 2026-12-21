use alloc::string::String;
use alloc::vec::Vec;
use core::mem;
use core::ops::Range;

use hype_collections::{BitSet, IdList, ListPool, SideTable, Table, index};
use hype_source::Location;
use hype_syntax::{
    BinaryOp, FloatType, IntType, Mutability, Node, NodeId, NodeList, NumberLiteral, NumberType,
    Safety, Signedness, TokenId, TokenKind, UnaryOp, Visibility,
};

use crate::borrowck::Borrowck;
use crate::check::closure::ClosureFrame;
use crate::check::infer::InferTable;
use crate::check::operator::Operator;
use crate::check::pattern::{OrFrame, OrName, PatName};
use crate::check::usefulness::{Finding, Usefulness};
use crate::hir::{
    Binding, BindingId, Borrow, Capture, ClosureBody, Expr, ExprId, Hir, LogicOp, Pat, PatId,
};
use crate::mir::Mir;
use crate::mir::dataflow::{Dataflow, MovedUse, Unclosed};
use crate::mir::elaborate::Elaborator;
use crate::mir::lower::{Lowerer, Root};
use crate::mir::move_paths::MovePaths;
use crate::program::Program;
use crate::program::builtin::Builtin;
use crate::program::def::{Def, DefId, DefKind, Parent};
use crate::program::error::{
    ArgOf, CaptureWhy, ClosureExit, Expected, FieldsOwner, SemaError, Through,
};
use crate::program::generic_param::GenericKind;
use crate::program::impl_block::Owner;
use crate::program::instance::Instance;
use crate::program::lang_operator::LangOperator;
use crate::program::lazy::Lazy;
use crate::program::manifest::UnsafeCode;
use crate::program::module::ModuleId;
use crate::program::package::Symbol;
use crate::program::reported::Reported;
use crate::program::signature::{Arity, Signature};
use crate::program::ty::{
    Arg, ArgsId, AssocTy, Closing, DynTy, FnTy, TupleField, TyId, TyKind, VarKind,
};
use crate::resolve::{ClosingArg, Local, Named, Resolver};
use crate::value::bin_op::{BinOp, Operands};
use crate::value::un_op::UnOp;
use crate::value::{Value, ValueId};

mod closure;
mod comptime;
mod fallible;
mod infer;
mod iteration;
mod number;
mod operator;
mod overload;
mod pattern;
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
    /// The bindings the patterns of the `let`s and `match`es being checked bind, the
    /// innermost last.
    pat_bound: Vec<BindingId>,
    /// The `A | B` patterns being checked, the innermost last.
    or_frames: Vec<OrFrame>,
    /// The names the first sides of `or_frames` bind.
    or_names: Vec<OrName>,
    /// The sides of the `A | B` patterns being checked, each one's a run.
    side_nodes: Vec<NodeId>,
    /// The `let`s with a pattern, the `match`es and the patterns of `if let` of the body,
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
    /// The generic arguments of the statement being checked that were left to infer.
    inferred: Vec<Inferred>,
    /// The type arguments of the statement being checked that the type a parameter's mark
    /// is asked of waits for: each inferred one, and one a method takes from its receiver.
    held: Vec<ClosingArg>,
    /// The bounds of the body's calls.
    obligations: Vec<Obligation>,
    /// The arguments of the types being resolved, the innermost last.
    arg_stack: Vec<Arg>,
    /// The operands of `-` in the statement being checked whose type is not stated yet.
    negations: Vec<ExprId>,
    /// One per loop around the place being checked: whether a `break` leaves it.
    loops: Vec<bool>,
    /// How many `unsafe` blocks are around the place being checked.
    unsafe_depth: u32,
    /// The function, or the comptime value, whose body is being checked.
    function: Option<DefId>,
    /// The names a comptime value of the body sees, as [`Resolver::outer_scope`] gives
    /// them.
    scope: Vec<(Symbol, Local)>,
    /// What the function returns.
    ret: TyId,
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
    /// The closure whose body is being checked.
    closure: Option<ClosureFrame>,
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

/// What patterns are held to what they match.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Matched {
    /// A `let`, whose pattern matches every value, or a `match`, whose arms cover them.
    Expr(ExprId),
    /// A pattern that matches every value of its type: `if let`'s, under the variant.
    Pat(PatId),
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
    /// No value: the place drops what it is given, so a value there would be lost.
    Discard,
}

impl Expect {
    /// The type the place states, where it states one.
    const fn ty(self) -> Option<TyId> {
        match self {
            Self::Type(ty) | Self::Returned(ty) => Some(ty),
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
/// stated by the end of its statement, or reported.
#[derive(Debug, Clone, Copy)]
struct Inferred {
    def: DefId,
    args: ArgsId,
    node: NodeId,
}

/// The generic arguments written after what an expression names, in `[]`: the first ones,
/// where any are.
type Written = Option<NodeList>;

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

/// What stands before the dot of a call, where a type or a trait does.
#[derive(Debug, Clone, Copy)]
enum BeforeDot {
    Type(Owner),
    /// A type parameter, or a trait's `Self`, which takes its functions from its bounds.
    Param(TyId),
    Trait(DefId),
}

/// How long the lists of a statement were when it began.
#[derive(Debug, Clone, Copy)]
struct Marks {
    literals: usize,
    negations: usize,
    inferred: usize,
    held: usize,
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
            pat_bound: Vec::new(),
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
            obligations: Vec::new(),
            arg_stack: Vec::new(),
            negations: Vec::new(),
            loops: Vec::new(),
            unsafe_depth: 0,
            function: None,
            scope: Vec::new(),
            ret: unit,
            stack: Vec::new(),
            set_fields: Vec::new(),
            text: String::new(),
            moved_uses: Vec::new(),
            destroyed_moves: Vec::new(),
            unclosed: Vec::new(),
            borrow_errors: Vec::new(),
            closure: None,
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
    /// `comptime` binding of a module, named or not.
    pub(crate) fn run(mut self) {
        for def in self.names.program.defs.ids() {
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
                | DefKind::Closure => {}
            }
        }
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
        let Def { kind, node, .. } = self.names.program.defs[def];
        self.names.enter_function(def);
        // What is reported from here on is wrong with this function: a comptime value it
        // names, which fails, fails it too.
        let error_count = self.names.program.errors.len();
        self.body(def, kind, node, error_count);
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

    fn body(&mut self, def: DefId, kind: DefKind, node: NodeId, error_count: usize) {
        let Node::Fn {
            safety,
            name,
            params,
            variadic,
            ret,
            body,
            ..
        } = self.names.node(node)
        else {
            unreachable!("a function's node is its declaration");
        };
        if kind == DefKind::ExternFn && safety == Safety::Safe {
            let word = self.names.token_of(node, TokenKind::KwExtern);
            let at = self.names.at_token(word);
            self.names.error(SemaError::SafeExtern { at });
        }
        if let (DefKind::Fn, Some(variadic)) = (kind, variadic) {
            let at = self.names.at_token(variadic);
            self.names.error(SemaError::VariadicOwn { at });
        }
        let is_required = matches!(self.names.program.defs[def].parent, Parent::Trait(_));
        // Read first: it finds whether the compiler supplies the function.
        let signature = self.names.signature(def);
        let is_intrinsic = self.names.program.intrinsics.contains_key(&def);
        match (kind, body) {
            // A trait's function with no body is one each impl writes, and the compiler
            // supplies an intrinsic's.
            (DefKind::Fn, None) if is_required || is_intrinsic => {}
            (DefKind::Fn, Some(body)) if is_intrinsic => {
                let at = self.names.at(body);
                self.names.error(SemaError::IntrinsicBody { at });
            }
            (DefKind::Fn, None) => {
                let at = self.names.at_token(name);
                self.names.error(SemaError::MissingBody { at });
            }
            (DefKind::ExternFn, Some(body)) => {
                let at = self.names.at(body);
                self.names.error(SemaError::ExternBody { at });
            }
            _ => {}
        }
        if (kind == DefKind::ExternFn || safety == Safety::Unsafe) && self.is_unsafe_refused() {
            let at = self.names.at_token(name);
            self.names.error(SemaError::UnsafeRefused { at });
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
            let ty = self.names.program.ty_lists[signature.params][index::to_usize(nth)];
            // Parameters are declared together, so none hides another: only they are
            // visible here.
            let symbol = self.names.symbol(name);
            if let Some(first) = self.binding_named(symbol) {
                let first = self.binding_tokens[index::to_usize(first.index())];
                let (at, first) = (self.names.at_token(name), self.names.at_token(first));
                self.names.error(SemaError::Redeclared { at, first });
            }
            self.declare(name, ty, mutability);
            if kind == DefKind::ExternFn
                && !self.is_passed_in_a_register(ty)
                && !self.is_debug_str_text(def, ty)
            {
                let at = self.names.at(written);
                self.names.error(SemaError::ExternType { at });
            }
        }
        // A result may also be none at all.
        if let (DefKind::ExternFn, Some(written)) = (kind, ret)
            && !self.is_passed_in_a_register(signature.ret)
            && !matches!(self.kind(signature.ret), TyKind::Unit | TyKind::Never)
        {
            let at = self.names.at(written);
            self.names.error(SemaError::ExternType { at });
        }
        if let (DefKind::Fn, Some(body)) = (kind, body) {
            let expect = if signature.ret == self.unit {
                Expect::Discard
            } else {
                Expect::Returned(signature.ret)
            };
            let root = self.expr(body, expect);
            self.settle_body();
            if let Some(mir) = self.lower_body(def, root, signature, params.len(), error_count) {
                self.keep_mir(def, mir);
            }
        }
    }

    /// Keeps the `Mir` of `def`, a function or a closure of one: of its one instance where
    /// it has no generic parameters.
    fn keep_mir(&mut self, def: DefId, mir: Mir) {
        let program = &mut *self.names.program;
        if program.generics[def].is_empty() {
            let instance = program.instances.intern(Instance {
                def,
                args: Program::NO_ARGS,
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
            inferred: 0,
            held: 0,
        });
        // Every literal and every argument has its type by now, so no type is a variable
        // past this.
        for expr in self.exprs.ids() {
            self.tys[expr] = self.resolved(self.tys[expr]);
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
    ) -> Option<Mir> {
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
        let program = &*self.names.program;
        if program.errors.len() != error_count || !hir.is_whole(program, signature.ret) {
            program.assert_reported();
            return None;
        }
        let program = &mut *self.names.program;
        if let Some(out) = program.hir_dump.as_mut() {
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
        let lowered = Lowerer::run(program, hir, root, env);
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
        let file = program.def_file(def);
        let errors = &mut self.borrow_errors;
        Borrowck::run(program, &lowered, &destroying, signature, file, errors);
        // A body with something wrong is not run.
        if self.moved_uses.is_empty()
            && self.unclosed.is_empty()
            && self.destroyed_moves.is_empty()
            && self.borrow_errors.is_empty()
        {
            lowered_mir = Some(match &flow {
                Some(flow) => Elaborator::run(program, lowered.mir, flow),
                None => lowered.mir,
            });
        }
        for (node, ty) in self.destroyed_moves.drain(..) {
            let at = self.names.at(node);
            self.names.error(SemaError::MoveOutOfDestroyed { ty, at });
        }
        for MovedUse { used, moved } in self.moved_uses.drain(..) {
            let (at, moved) = (self.names.at(used), self.names.at(moved));
            self.names.error(SemaError::UseAfterMove { at, moved });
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
            self.names.error(SemaError::NotClosed { name, at });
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
        self.infer.clear();
        debug_assert!(self.literals.is_empty());
        debug_assert!(self.inferred.is_empty());
        debug_assert!(self.held.is_empty());
        debug_assert!(self.arg_stack.is_empty());
        debug_assert!(self.negations.is_empty());
        debug_assert!(self.loops.is_empty());
        debug_assert!(self.stack.is_empty());
        debug_assert!(self.set_fields.is_empty());
        debug_assert!(self.pat_stack.is_empty());
        debug_assert!(self.pat_slots.is_empty());
        debug_assert!(self.pat_names.is_empty());
        debug_assert!(self.pat_bound.is_empty());
        debug_assert!(self.side_nodes.is_empty());
        debug_assert!(self.tuple_fields.is_empty());
        debug_assert_eq!(self.defer_loops, None);
        debug_assert_eq!(self.unsafe_depth, 0);
        debug_assert!(self.closure.is_none());
        self.closures.clear();
        self.captures.clear();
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
        let mut arms = Vec::new();
        for nth in 0..self.matched.len() {
            arms.clear();
            let (ty, at, is_let) = match self.matched[nth] {
                Matched::Pat(pat) => {
                    arms.push(pat);
                    (self.pat_tys[pat], self.pat_nodes[pat], true)
                }
                Matched::Expr(expr) => match self.exprs[expr] {
                    Expr::Let { pat, .. } => {
                        arms.push(pat);
                        (self.pat_tys[pat], self.pat_nodes[pat], true)
                    }
                    Expr::Match {
                        scrutinee,
                        arms: list,
                    } => {
                        for &arm in &self.lists[list] {
                            let Expr::Arm { pat, .. } = self.exprs[arm] else {
                                unreachable!("a match's arms are arms");
                            };
                            arms.push(pat);
                        }
                        (self.tys[scrutinee], self.node(scrutinee), false)
                    }
                    _ => unreachable!("a `let` or a `match` is matched"),
                },
            };
            // No value of `Never` is made.
            if matches!(self.kind(ty), TyKind::Error | TyKind::Never) {
                continue;
            }
            let usefulness = Usefulness {
                program: self.names.program,
                pats: &self.pats,
                tys: &self.pat_tys,
                lists: &self.pat_lists,
                exprs: &self.exprs,
            };
            usefulness.check(&arms, ty, &mut findings);
            #[expect(
                clippy::iter_with_drain,
                reason = "the list is kept for the next `match`, so its room is too"
            )]
            for finding in findings.drain(..) {
                let error = match finding {
                    Finding::Missing(missing) => {
                        let missing = self.names.program.symbols.intern(&missing);
                        let at = self.names.at(at);
                        if is_let {
                            SemaError::Refutable { missing, at }
                        } else {
                            SemaError::NonExhaustive { missing, at }
                        }
                    }
                    Finding::Unreachable { pat, covered } => SemaError::Unreachable {
                        at: self.names.at(self.pat_nodes[pat]),
                        covered: self.names.at(self.pat_nodes[covered]),
                    },
                    Finding::TooComplex => SemaError::PatternTooComplex {
                        at: self.names.at(at),
                    },
                };
                self.names.error(error);
            }
        }
    }

    /// Whether an `extern` function takes a value of the type, called as C calls a function:
    /// with what a register holds. A type that is an error passes, as its error is reported.
    /// Holds each argument a call gives past a variadic function's parameters to the types
    /// C's promotions leave: an `i32`, `u32`, `i64`, `u64`, `isize`, `usize`, `f64` or a raw
    /// pointer.
    fn check_variadic(&mut self) {
        for expr in self.exprs.ids() {
            let Expr::Call { callee, args, .. } = self.exprs[expr] else {
                continue;
            };
            let Ok(signature) = self.names.signature(callee) else {
                continue;
            };
            if signature.arity == Arity::Fixed {
                continue;
            }
            let named = self.names.program.ty_lists[signature.params].len();
            for nth in named..self.lists[args].len() {
                let arg = self.lists[args][nth];
                let ty = self.tys[arg];
                let is_taken = match self.kind(ty) {
                    // `isize` and `usize` are 64 bits.
                    TyKind::Int(int) => matches!(int.bits(), 32 | 64),
                    TyKind::Float(float) => float == FloatType::F64,
                    TyKind::Ptr { .. } | TyKind::Error => true,
                    _ => false,
                };
                if !is_taken {
                    let at = self.names.at(self.node(arg));
                    self.names.error(SemaError::VariadicType { ty, at });
                }
            }
        }
    }

    fn is_passed_in_a_register(&self, ty: TyId) -> bool {
        match self.kind(ty) {
            TyKind::Bool
            | TyKind::Int(_)
            | TyKind::Float(_)
            | TyKind::Ptr { .. }
            | TyKind::Error => true,
            TyKind::Unit
            | TyKind::Never
            | TyKind::Str
            | TyKind::Adt { .. }
            | TyKind::Tuple(_)
            | TyKind::Array { .. }
            | TyKind::Slice(_)
            | TyKind::Dyn(_)
            | TyKind::Fn(_)
            | TyKind::Ref { .. }
            | TyKind::Param(_)
            | TyKind::Assoc(_) => false,
            TyKind::Infer(_) => unreachable!("a signature states its types"),
            TyKind::Closure(_) => unreachable!("a closure's type is written nowhere"),
        }
    }

    /// Whether `ty` is the `&Str` of `unsafe extern fn debug_str(s: &Str)`, which prints a
    /// text until a library can: the one reference an external function takes, by its name,
    /// as the compiler gives the function.
    fn is_debug_str_text(&self, def: DefId, ty: TyId) -> bool {
        ty == self.text_ref && self.names.program.name(def) == "debug_str"
    }

    fn is_unsafe_refused(&self) -> bool {
        let program = &*self.names.program;
        let package = program.modules[self.names.module()].package;
        // A manifest that is wrong states nothing, so nothing is refused by it.
        program.packages[package]
            .manifest()
            .is_ok_and(|manifest| manifest.unsafe_code() == UnsafeCode::Refused)
    }

    fn push(&mut self, expr: Expr, ty: TyId, node: NodeId) -> ExprId {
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

    fn unsupported(&mut self, node: NodeId) -> ExprId {
        self.names.unsupported(node);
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
                for nth in 0..self.names.program.tuples[fields].len() {
                    let field = self.names.program.tuples[fields][nth];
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
            TyKind::Dyn(DynTy { def, args }) => match self.resolved_args(args) {
                Ok(resolved) if resolved == args => ty,
                Ok(args) => self.names.intern(TyKind::Dyn(DynTy { def, args })),
                Err(Reported(())) => self.error,
            },
            TyKind::Fn(FnTy { params, ret }) => {
                let count = self.names.program.ty_lists[params].len();
                let mut resolved = Vec::with_capacity(count);
                for nth in 0..count {
                    let param = self.names.program.ty_lists[params][nth];
                    resolved.push(self.resolved(param));
                }
                let ret = self.resolved(ret);
                if resolved.contains(&self.error) || ret == self.error {
                    return self.error;
                }
                let params = self.names.program.ty_lists.intern(&resolved);
                self.names.intern(TyKind::Fn(FnTy { params, ret }))
            }
            TyKind::Array { elem, len } => {
                let resolved = self.resolved(elem);
                let values = &self.names.program.values;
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
                Ok(resolved) if resolved == args => ty,
                Ok(args) => self.names.program.normalize(AssocTy { item, args }),
                Err(Reported(())) => self.error,
            },
            _ => ty,
        }
    }

    /// Generic arguments as far as they are known now, each resolved: an error where one is.
    fn resolved_args(&mut self, args: ArgsId) -> Result<ArgsId, Reported> {
        let mark = self.arg_stack.len();
        let mut result = Ok(());
        for nth in 0..self.names.program.args[args].len() {
            let arg = match self.names.program.args[args][nth] {
                Arg::Ty(ty) => {
                    let ty = self.resolved(ty);
                    if ty == self.error {
                        result = Err(Reported(()));
                    }
                    Arg::Ty(ty)
                }
                Arg::Value(value) => {
                    match self.infer.resolve_value(&self.names.program.values, value) {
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
        let resolved = result.map(|()| self.names.program.args.intern(&self.arg_stack[mark..]));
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
            Local::Comptime(_) | Local::Outer => None,
        }
    }

    /// Declares a binding at its name. It hides what has the name, a binding or an item,
    /// until the block it is in ends.
    fn declare(&mut self, token: TokenId, ty: TyId, mutability: Mutability) -> BindingId {
        let name = self.names.symbol(token);
        let binding = self.bindings.push(Binding {
            name,
            ty,
            mutability,
        });
        self.binding_tokens.push(token);
        // The language's name stays the language's.
        if self.names.declarable(token).is_ok() {
            self.names.declare_local(name, Local::Binding(binding));
        }
        binding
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

    /// Checks an expression that stays where it is, for what is written around it to read,
    /// change, lend or take: an operand, what stands before a dot, what is assigned to.
    fn place(&mut self, node: NodeId, expect: Expect) -> ExprId {
        let expr = self.infer_expr(node, expect);
        self.held_to(expr, expect)
    }

    /// How an expression names a place, where it does: a value of its own is in none, and a
    /// field of one is a place of the body's own, as the value is a temporary.
    fn reach(&mut self, mut expr: ExprId) -> Option<Reach> {
        let mut is_field = false;
        loop {
            match self.exprs[expr] {
                Expr::Binding(binding) => {
                    return Some(self.captured_reach(binding).unwrap_or(Reach::Owned));
                }
                Expr::Deref(through) => {
                    let ty = self.ty(through);
                    return Some(Reach::Borrowed(match self.kind(ty) {
                        TyKind::Ptr { .. } => Through::Pointer,
                        _ => Through::Reference,
                    }));
                }
                Expr::Index { .. } | Expr::Slice { .. } => return Some(Reach::Indexed),
                Expr::Field { base, .. } => (expr, is_field) = (base, true),
                _ => return is_field.then_some(Reach::Owned),
            }
        }
    }

    /// What an expression is where its value is given away. A place's value is copied where
    /// its type is, and a `&mut` lent: as shared where a `&` is taken, as a `&mut` in no place
    /// is there too. Anything else a place holds stays, unless the function returns it:
    /// `.move()` gives it away.
    fn given(&mut self, expr: ExprId, expect: Expect, lend: Borrow) -> ExprId {
        if expect == Expect::Discard {
            return expr;
        }
        let reach = self.reach(expr);
        let (ty, node) = (self.ty(expr), self.node(expr));
        if let TyKind::Ref {
            mutability: Mutability::Mutable,
            pointee,
        } = self.kind(ty)
        {
            let taken = expect.ty().map(|taken| self.resolved(taken));
            let mutability = match taken.map(|taken| self.kind(taken)) {
                Some(TyKind::Ref { mutability, .. }) => mutability,
                _ => Mutability::Mutable,
            };
            if reach.is_none() && mutability == Mutability::Mutable {
                return expr;
            }
            let place = self.push(Expr::Deref(expr), pointee, node);
            if mutability == Mutability::Mutable {
                self.changeable(place, Change::Borrow);
            }
            let ty = self.names.reference(mutability, pointee);
            let borrow = match mutability {
                Mutability::Shared => Borrow::Shared,
                Mutability::Mutable => lend,
            };
            return self.push(Expr::Ref { borrow, place }, ty, node);
        }
        let Some(reach) = reach else {
            return expr;
        };
        if self.names.program.is_copy(ty, self.names.env()) {
            return expr;
        }
        let at = self.names.at(node);
        let error = match (reach, expect) {
            _ if matches!(self.kind(ty), TyKind::Slice(_)) => SemaError::SliceValue { at },
            _ if matches!(self.kind(ty), TyKind::Dyn(_)) => SemaError::DynValue { ty, at },
            (Reach::Borrowed(through), _) => SemaError::MoveOutOfReference { through, at },
            (Reach::Indexed, _) => SemaError::MoveOutOfIndex { at },
            (Reach::Captured(binding, why), _) => self.out_of_capture(binding, why, at),
            (Reach::Owned, Expect::Returned(_)) => return self.push(Expr::Move(expr), ty, node),
            (Reach::Owned, _) => SemaError::NotCopyable { ty, at },
        };
        self.names.error(error);
        self.tys[expr] = self.error;
        expr
    }

    /// A value a method whose `self` is the value takes whole: moved out of a place whose
    /// type is not copied.
    fn taken(&mut self, expr: ExprId) -> ExprId {
        let (ty, node) = (self.ty(expr), self.node(expr));
        let is_copy = self.names.program.is_copy(ty, self.names.env());
        match self.reach(expr) {
            Some(Reach::Owned) if !is_copy => self.push(Expr::Move(expr), ty, node),
            Some(reach @ (Reach::Borrowed(_) | Reach::Indexed | Reach::Captured(..)))
                if !is_copy =>
            {
                let at = self.names.at(node);
                self.names.error(match reach {
                    _ if matches!(self.kind(ty), TyKind::Dyn(_)) => SemaError::DynValue { ty, at },
                    Reach::Indexed => SemaError::MoveOutOfIndex { at },
                    Reach::Captured(binding, why) => self.out_of_capture(binding, why, at),
                    Reach::Borrowed(through) => SemaError::MoveOutOfReference { through, at },
                    Reach::Owned => unreachable!("matched above"),
                });
                self.tys[expr] = self.error;
                expr
            }
            _ => expr,
        }
    }

    /// Holds an expression to what its place takes.
    fn held_to(&mut self, expr: ExprId, expect: Expect) -> ExprId {
        let found = self.ty(expr);
        let at = self.node(expr);
        let error = match expect {
            Expect::None => return expr,
            Expect::Type(expected) | Expect::Returned(expected) => {
                let expected = self.resolved(expected);
                if let Expect::Returned(_) = expect
                    && let Some(wrapped) = self.wrapped(expr, found, expected)
                {
                    return wrapped;
                }
                if self.fits(found, expected) {
                    return expr;
                }
                if self.is_unsized_to(found, expected, at) {
                    return self.push(Expr::Unsize(expr), expected, at);
                }
                if self.is_pointer_to(found, expected) {
                    return self.push(Expr::Pointer(expr), expected, at);
                }
                SemaError::Mismatch {
                    expected,
                    found,
                    at: self.names.at(at),
                }
            }
            Expect::Discard => match self.kind(found) {
                // A literal with no type is reported as that, at the end of its statement.
                TyKind::Unit | TyKind::Never | TyKind::Error | TyKind::Infer(_) => return expr,
                // `.drop()` does not end it.
                _ if self.names.program.is_must_close(found) => SemaError::NotClosed {
                    name: None,
                    at: self.names.at(at),
                },
                _ => SemaError::UnusedResult {
                    at: self.names.at(at),
                },
            },
        };
        self.names.error(error);
        self.tys[expr] = self.error;
        expr
    }

    /// Whether a reference to an array, `found`, is taken as one to a slice of its values,
    /// `expected`, as `DESIGN.md` takes `&buf` where a `&[u8]` is stated: both of one
    /// mutability, of one type of values. Or a reference to a value of a type that implements
    /// a trait as one to a `dyn` of the trait, of one mutability too: one whose type does not
    /// implement it, or which the check does not take yet, is reported at `at`, and is taken
    /// all the same.
    fn is_unsized_to(&mut self, found: TyId, expected: TyId, at: NodeId) -> bool {
        let (
            TyKind::Ref {
                mutability: found_mutability,
                pointee: array,
            },
            TyKind::Ref {
                mutability: expected_mutability,
                pointee: slice,
            },
        ) = (self.kind(found), self.kind(expected))
        else {
            return false;
        };
        if found_mutability != expected_mutability {
            return false;
        }
        let pointee = self.resolved(array);
        match (self.kind(pointee), self.kind(slice)) {
            (TyKind::Array { elem: found, .. }, TyKind::Slice(expected)) => {
                self.is_same(found, expected)
            }
            // A value of no size the type states has no table of it; one being inferred is
            // not known to implement the trait.
            (TyKind::Str | TyKind::Slice(_) | TyKind::Infer(_), TyKind::Dyn(_)) => false,
            // A `dyn` taken as one of a trait it builds on is not checked yet.
            (TyKind::Dyn(_), TyKind::Dyn(_)) => {
                let at = self.names.at(at);
                self.names.error(SemaError::Unsupported { at });
                true
            }
            (_, TyKind::Dyn(dyn_ty)) => {
                let at = self.names.at(at);
                self.dyn_made(dyn_ty, at);
                let goal = self.names.program.dyn_trait_ref(pointee, dyn_ty);
                let env = self.names.env();
                if let Err(unmet) = self.names.program.solve(goal, env) {
                    self.names.unmet(unmet, at, None);
                }
                true
            }
            _ => false,
        }
    }

    /// Whether a reference or a pointer, `found`, is taken where a pointer to what it refers
    /// to, `expected`, is: a `&T` or a `*mut T` as a `*T`, a `&mut T` as either, as Rust
    /// coerces them
    /// ([reference: coercion types](https://doc.rust-lang.org/reference/type-coercions.html#coercion-types)).
    fn is_pointer_to(&mut self, found: TyId, expected: TyId) -> bool {
        let TyKind::Ptr {
            mutability: to,
            pointee: expected,
        } = self.kind(expected)
        else {
            return false;
        };
        let (TyKind::Ref {
            mutability: from,
            pointee: found,
        }
        | TyKind::Ptr {
            mutability: from,
            pointee: found,
        }) = self.kind(found)
        else {
            return false;
        };
        (from == Mutability::Mutable || to == Mutability::Shared) && self.is_same(found, expected)
    }

    /// Reports a `dyn` made at `at` of a trait whose functions a table cannot all hold, or
    /// of arguments the check does not take yet: one with a reference in it, now or once a
    /// parameter is given one, would need the regions a `dyn` hides.
    pub(super) fn dyn_made(&mut self, dyn_ty: DynTy, at: Location) {
        let program = &mut *self.names.program;
        let is_plain = program.args[dyn_ty.args].iter().all(|&arg| match arg {
            Arg::Ty(ty) => program.is_concrete(ty) && program.region_count(ty) == 0,
            Arg::Value(_) => true,
        });
        if !is_plain {
            self.names.error(SemaError::Unsupported { at });
        } else if let Some((function, why)) = program.dyn_refusal(dyn_ty) {
            self.names.error(SemaError::NotDynCompatible {
                dyn_def: dyn_ty.def,
                function,
                why,
                at,
            });
        }
    }

    /// Whether a value of the type `found` is taken where `expected` is, both resolved. A
    /// literal's type that is not stated yet becomes the other.
    fn fits(&mut self, found: TyId, expected: TyId) -> bool {
        match (self.kind(found), self.kind(expected)) {
            (TyKind::Infer(var), TyKind::Error) | (TyKind::Error, TyKind::Infer(var)) => {
                self.infer.bind(var, self.error);
                true
            }
            (TyKind::Error | TyKind::Never, _) | (_, TyKind::Error) => true,
            _ => self.is_same(found, expected),
        }
    }

    /// Whether two types are one: what a reference refers to is of exactly the type it
    /// states, where a value of `Never` is taken as any. A type that is not stated yet
    /// becomes the other: a literal's where that is a number of its kind, a generic
    /// argument's where that does not hold it.
    fn is_same(&mut self, found: TyId, expected: TyId) -> bool {
        let mut found = self.infer.resolve(&self.names.program.types, found);
        let mut expected = self.infer.resolve(&self.names.program.types, expected);
        for ty in [&mut found, &mut expected] {
            if let TyKind::Assoc(_) = self.kind(*ty) {
                *ty = self.resolved(*ty);
            }
        }
        if found == expected {
            return true;
        }
        let takes = |var: VarKind, ty: TyKind| match (var, ty) {
            (VarKind::Int, TyKind::Int(_)) | (VarKind::Float, TyKind::Float(_)) => true,
            (_, TyKind::Infer(other)) => other.kind == var,
            _ => false,
        };
        match (self.kind(found), self.kind(expected)) {
            (TyKind::Infer(var), _) if var.kind == VarKind::Any => {
                self.bind_any(var.index, found, expected)
            }
            (_, TyKind::Infer(var)) if var.kind == VarKind::Any => {
                self.bind_any(var.index, expected, found)
            }
            (TyKind::Infer(var), other) if takes(var.kind, other) => {
                self.infer.bind(var, expected);
                true
            }
            (other, TyKind::Infer(var)) if takes(var.kind, other) => {
                self.infer.bind(var, found);
                true
            }
            (
                TyKind::Ref {
                    mutability: found_mutability,
                    pointee: found,
                },
                TyKind::Ref {
                    mutability: expected_mutability,
                    pointee: expected,
                },
            ) => found_mutability == expected_mutability && self.is_same(found, expected),
            (
                TyKind::Ptr {
                    mutability: found_mutability,
                    pointee: found,
                },
                TyKind::Ptr {
                    mutability: expected_mutability,
                    pointee: expected,
                },
            ) => found_mutability == expected_mutability && self.is_same(found, expected),
            (TyKind::Tuple(found), TyKind::Tuple(expected)) => {
                let count = self.names.program.tuples[found].len();
                count == self.names.program.tuples[expected].len()
                    && (0..count).all(|nth| {
                        let (found, expected) = (
                            self.names.program.tuples[found][nth],
                            self.names.program.tuples[expected][nth],
                        );
                        found.name == expected.name && self.is_same(found.ty, expected.ty)
                    })
            }
            (
                TyKind::Adt {
                    def: found_def,
                    args: found,
                },
                TyKind::Adt {
                    def: expected_def,
                    args: expected,
                },
            ) => found_def == expected_def && self.is_same_args(found, expected),
            (TyKind::Dyn(found), TyKind::Dyn(expected)) => {
                found.def == expected.def && self.is_same_args(found.args, expected.args)
            }
            (TyKind::Fn(found), TyKind::Fn(expected)) => {
                let count = self.names.program.ty_lists[found.params].len();
                count == self.names.program.ty_lists[expected.params].len()
                    && (0..count).all(|nth| {
                        let program = &self.names.program;
                        let (found, expected) = (
                            program.ty_lists[found.params][nth],
                            program.ty_lists[expected.params][nth],
                        );
                        self.is_same(found, expected)
                    })
                    && self.is_same(found.ret, expected.ret)
            }
            (
                TyKind::Array {
                    elem: found,
                    len: found_len,
                },
                TyKind::Array {
                    elem: expected,
                    len: expected_len,
                },
            ) => self.is_same(found, expected) && self.is_same_value(found_len, expected_len),
            (TyKind::Slice(found), TyKind::Slice(expected)) => self.is_same(found, expected),
            _ => false,
        }
    }

    /// Whether the arguments of one definition's parameters are one, each binding what it
    /// can as [`is_same`](Self::is_same) does.
    fn is_same_args(&mut self, found: ArgsId, expected: ArgsId) -> bool {
        let count = self.names.program.args[found].len();
        (0..count).all(|nth| {
            let program = &self.names.program;
            match (program.args[found][nth], program.args[expected][nth]) {
                (Arg::Ty(found), Arg::Ty(expected)) => self.is_same(found, expected),
                (Arg::Value(found), Arg::Value(expected)) => self.is_same_value(found, expected),
                _ => unreachable!("one parameter takes one kind of argument"),
            }
        })
    }

    /// Binds the generic argument's variable at `index`, the type `var`, to `ty`, where `ty`
    /// does not hold it: a type cannot hold itself.
    fn bind_any(&mut self, index: u32, var: TyId, ty: TyId) -> bool {
        if self.holds_var(ty, index) {
            return false;
        }
        let TyKind::Infer(var) = self.kind(var) else {
            unreachable!("a variable is bound");
        };
        self.infer.bind(var, ty);
        true
    }

    /// Whether a type holds the variable at `index`, anywhere in it.
    fn holds_var(&mut self, ty: TyId, index: u32) -> bool {
        let ty = self.infer.resolve(&self.names.program.types, ty);
        match self.kind(ty) {
            TyKind::Infer(var) => var.index == index,
            TyKind::Ref { pointee, .. }
            | TyKind::Ptr { pointee, .. }
            | TyKind::Array { elem: pointee, .. }
            | TyKind::Slice(pointee) => self.holds_var(pointee, index),
            TyKind::Tuple(fields) => (0..self.names.program.tuples[fields].len()).any(|nth| {
                let field = self.names.program.tuples[fields][nth].ty;
                self.holds_var(field, index)
            }),
            TyKind::Adt { args, .. } | TyKind::Dyn(DynTy { args, .. }) => {
                (0..self.names.program.args[args].len()).any(|nth| {
                    match self.names.program.args[args][nth] {
                        Arg::Ty(arg) => self.holds_var(arg, index),
                        Arg::Value(_) => false,
                    }
                })
            }
            TyKind::Fn(FnTy { params, ret }) => {
                (0..self.names.program.ty_lists[params].len()).any(|nth| {
                    let param = self.names.program.ty_lists[params][nth];
                    self.holds_var(param, index)
                }) || self.holds_var(ret, index)
            }
            _ => false,
        }
    }

    /// Whether two values of generic arguments are one. A value not stated yet becomes the
    /// other.
    fn is_same_value(&mut self, found: ValueId, expected: ValueId) -> bool {
        let values = &self.names.program.values;
        let (Ok(found), Ok(expected)) = (
            self.infer.resolve_value(values, found),
            self.infer.resolve_value(values, expected),
        ) else {
            return true;
        };
        if found == expected {
            return true;
        }
        match (values[found], values[expected]) {
            (Value::Infer { index, .. }, _) => self.infer.bind_value(index, Ok(expected)),
            (_, Value::Infer { index, .. }) => self.infer.bind_value(index, Ok(found)),
            _ => return false,
        }
        true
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
            Node::Unit => self.constant(Value::Unit, self.unit, node),
            Node::Str { pieces } => self.string(pieces, node),
            Node::Name => self.name(node, expect),
            Node::Closure {
                asyncness,
                capture,
                params,
                body,
            } => self.closure(node, asyncness, capture, params, body, expect),
            Node::Block { statements } => self.block(statements, node, expect),
            Node::Unsafe { body } => self.unsafe_block(body, node, expect),
            Node::If {
                condition,
                then,
                otherwise,
            } => self.if_else(condition, then, otherwise, node, expect),
            Node::Comptime { inner } => self.comptime_if(inner, node, expect),
            Node::While { condition, body } => {
                let cond = self.expr(condition, Expect::Type(self.bool));
                let (body, _) = self.loop_body(body);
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
            Node::Call { callee, args } => self.call(callee, args, node),
            Node::Field { base, name } => self.field(base, name, node, expect),
            Node::Tuple { fields } => self.tuple_value(fields, node, expect),
            Node::Array { items } => self.array_value(items, node, expect),
            Node::Bracket { base, args } => self.index(base, args, node),
            Node::Match { scrutinee, arms } => self.match_(scrutinee, arms, node, expect),
            Node::Fail { value } => self.fail(value, node),
            Node::Try { value } => self.try_(value, node),
            Node::Else { value, otherwise } => self.else_(value, otherwise, node),
            Node::Catch {
                value,
                name,
                handler,
            } => self.catch(value, name, handler, node),
            _ => self.unsupported(node),
        }
    }

    fn constant(&mut self, value: Value, ty: TyId, node: NodeId) -> ExprId {
        let value = self.names.program.values.intern(value);
        self.push(Expr::Literal(value), ty, node)
    }

    /// A string literal, a `&Str` to its text. One with a substitution is a `Fmt`, which is
    /// not checked yet.
    fn string(&mut self, pieces: NodeList, node: NodeId) -> ExprId {
        self.text.clear();
        for nth in 0..pieces.len() {
            let piece = self.names.nth(pieces, nth);
            if self.names.node(piece) != Node::StrText {
                return self.unsupported(node);
            }
            let token = self.names.first_token(piece);
            hype_syntax::unescape(self.names.token_text(token), &mut self.text);
        }
        let text = self.names.program.symbols.intern(&self.text);
        self.constant(Value::Str(text), self.text_ref, node)
    }

    /// A number literal, written at `literal`, with `-` before it where `is_negative`: its
    /// type now, and its value when the statement ends.
    fn literal(
        &mut self,
        node: NodeId,
        literal: NodeId,
        is_negative: bool,
        expect: Expect,
    ) -> ExprId {
        let number = self.number(literal);
        let ty = match number.suffix() {
            Some(NumberType::Int(ty)) => self.names.intern(TyKind::Int(ty)),
            Some(NumberType::Float(ty)) => self.names.intern(TyKind::Float(ty)),
            None => {
                let kind = if number.has_point_or_exponent() {
                    VarKind::Float
                } else {
                    VarKind::Int
                };
                let stated = expect.ty().map(|ty| self.resolved(ty));
                match (kind, stated.map(|ty| (ty, self.kind(ty)))) {
                    (VarKind::Int, Some((ty, TyKind::Int(_))))
                    | (VarKind::Float, Some((ty, TyKind::Float(_)))) => ty,
                    _ => self.infer.fresh(kind, &mut self.names.program.types),
                }
            }
        };
        // The value until the statement ends; an assignment to it is one to a value.
        let expr = self.constant(Value::Unit, ty, node);
        self.literals.push(Literal {
            expr,
            node: literal,
            is_negative,
        });
        expr
    }

    fn number(&self, literal: NodeId) -> NumberLiteral<'_> {
        let text = self.names.token_text(self.names.first_token(literal));
        NumberLiteral::read(text).expect("a tree with no error holds well-formed numbers")
    }

    const fn marks(&self) -> Marks {
        Marks {
            literals: self.literals.len(),
            negations: self.negations.len(),
            inferred: self.inferred.len(),
            held: self.held.len(),
        }
    }

    /// Ends a statement that began at `marks`: each of its literals has its type by now, or
    /// is reported, and has its value read.
    fn settle(&mut self, marks: Marks) {
        for nth in marks.literals..self.literals.len() {
            let Literal {
                expr,
                node,
                is_negative,
            } = self.literals[nth];
            let ty = self.ty(expr);
            let value = match self.kind(ty) {
                TyKind::Int(ty) => self
                    .number(node)
                    .int_value()
                    .and_then(|magnitude| Value::int(ty, magnitude, is_negative))
                    .ok_or(NumberType::Int(ty)),
                TyKind::Float(ty) => {
                    let mut decimal = mem::take(&mut self.text);
                    decimal.clear();
                    self.number(node).push_decimal(&mut decimal);
                    let value = Value::float(ty, &decimal, is_negative);
                    self.text = decimal;
                    value.ok_or(NumberType::Float(ty))
                }
                TyKind::Infer(var) => {
                    let at = self.names.at(self.node(expr));
                    self.names.error(SemaError::LiteralWithoutType { at });
                    self.infer.bind(var, self.error);
                    self.exprs[expr] = Expr::Error;
                    continue;
                }
                TyKind::Error => {
                    self.exprs[expr] = Expr::Error;
                    continue;
                }
                other => unreachable!("a literal is no {other:?}"),
            };
            self.exprs[expr] = match value {
                Ok(value) => Expr::Literal(self.names.program.values.intern(value)),
                Err(ty) => {
                    let at = self.names.at(self.node(expr));
                    self.names.error(SemaError::LiteralOutOfRange { ty, at });
                    Expr::Error
                }
            };
        }
        self.literals.truncate(marks.literals);

        for nth in marks.negations..self.negations.len() {
            let operand = self.negations[nth];
            let ty = self.ty(operand);
            if let TyKind::Int(int) = self.kind(ty)
                && int.signedness() == Signedness::Unsigned
            {
                let at = self.names.at(self.node(operand));
                self.names.error(SemaError::Operand { ty, at });
            }
        }
        self.negations.truncate(marks.negations);

        for nth in marks.inferred..self.inferred.len() {
            let Inferred { def, args, node } = self.inferred[nth];
            let start = self.names.program.generics[def].start;
            for position in 0..self.names.program.args[args].len() {
                let is_free = match self.names.program.args[args][position] {
                    Arg::Ty(ty) => {
                        let ty = self.infer.resolve(&self.names.program.types, ty);
                        match self.kind(ty) {
                            TyKind::Infer(var) if var.kind == VarKind::Any => {
                                self.infer.bind(var, self.error);
                                true
                            }
                            _ => false,
                        }
                    }
                    Arg::Value(value) => {
                        let values = &self.names.program.values;
                        match self
                            .infer
                            .resolve_value(values, value)
                            .map(|value| values[value])
                        {
                            Ok(Value::Infer { index, .. }) => {
                                self.infer.bind_value(index, Err(Reported(())));
                                true
                            }
                            _ => false,
                        }
                    }
                };
                if is_free {
                    let slot = index::to_usize(start) + position;
                    let name = self.names.program.generic_params[slot].name;
                    let at = self.names.at(node);
                    self.names.error(SemaError::CannotInfer { name, at });
                }
            }
        }
        self.inferred.truncate(marks.inferred);
        // One left free is the error by now.
        for nth in marks.held..self.held.len() {
            let mut held = self.held[nth];
            held.ty = self.resolved(held.ty);
            self.names.closing_arg(held);
        }
        self.held.truncate(marks.held);
    }

    fn name(&mut self, node: NodeId, expect: Expect) -> ExprId {
        let token = self.names.first_token(node);
        let name = self.names.symbol(token);
        match self.names.local(name) {
            Some(Local::Binding(binding)) => {
                self.capture(binding, node);
                return self.push(Expr::Binding(binding), self.bindings[binding].ty, node);
            }
            Some(Local::Comptime(def)) => return self.comptime_value(def, node),
            Some(Local::Outer) => {
                let at = self.names.at(node);
                self.names.error(SemaError::NotComptime { at });
                return self.error_expr(node);
            }
            None => {}
        }
        if let Some((nth, param)) = self.names.generic_named(name) {
            return match param.kind {
                GenericKind::Value(Ok(ty)) => {
                    let Ok(Arg::Value(value)) = self.names.param_arg(nth) else {
                        unreachable!("a value parameter of a type is a value");
                    };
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
                DefKind::Struct | DefKind::Enum | DefKind::Trait => {}
                DefKind::Comptime => return self.comptime_value(def, node),
                // Reported where it is declared.
                DefKind::Effect => return self.error_expr(node),
                DefKind::AssocType => unreachable!("an associated type is named after its type"),
                DefKind::Closure => unreachable!("a closure has no name a program writes"),
            },
            Named::Variant { def, variant } => return self.unit_variant(def, None, variant, node),
            Named::Builtin(Builtin::Unchecked) => return self.unsupported(node),
            Named::Module(_) | Named::Builtin(_) => {}
        }
        self.expected(Expected::Value, node);
        self.error_expr(node)
    }

    fn expected(&mut self, what: Expected, node: NodeId) {
        let at = self.names.at(node);
        self.names.error(SemaError::Expected { what, at });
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

    fn block(&mut self, statements: NodeList, node: NodeId, expect: Expect) -> ExprId {
        let scope = self.names.locals_mark();
        let mark = self.stack.len();
        let mut value = None;
        for nth in 0..statements.len() {
            let statement = self.names.nth(statements, nth);
            let is_statement = matches!(
                self.names.node(statement),
                Node::Let { .. } | Node::ComptimeLet { .. } | Node::Defer { .. }
            );
            if nth + 1 == statements.len() && !is_statement {
                // The block's value is no statement: it belongs to the one the block is in.
                value = Some(self.expr(statement, expect));
            } else {
                let statement = self.statement(statement);
                self.stack.push(statement);
            }
        }
        self.names.leave(scope);
        let stmts = self.take_list(mark);
        let ty = match value {
            Some(value) => self.ty(value),
            None => self.unit,
        };
        self.push(Expr::Block { stmts, tail: value }, ty, node)
    }

    fn statement(&mut self, node: NodeId) -> ExprId {
        let marks = self.marks();
        let statement = match self.names.node(node) {
            Node::Let { pattern, ty, value } => self.let_(pattern, ty, value, node),
            Node::Defer { value } => self.defer(value, node),
            Node::ComptimeLet { .. } => self.comptime_let(node),
            _ => self.expr(node, Expect::Discard),
        };
        self.settle(marks);
        statement
    }

    /// `let pattern = value`. A name alone takes the value as any place does; a pattern
    /// reads a place, and takes a value apart.
    fn let_(&mut self, pattern: NodeId, ty: Option<NodeId>, value: NodeId, node: NodeId) -> ExprId {
        let stated = ty.map(|ty| self.names.ty(ty, Visibility::Private));
        let expect = stated.map_or(Expect::None, Expect::Type);
        let (name, mutability) = match self.names.node(pattern) {
            Node::Name => (self.names.first_token(pattern), Mutability::Shared),
            Node::MutBind { name } => (name, Mutability::Mutable),
            _ => {
                let value = self.place(value, expect);
                let ty = stated.unwrap_or(self.tys[value]);
                let bound = self.pat_bound.len();
                let pat = self.pattern_top(pattern, ty);
                let value = self.scrutinee(value, &[pat], bound);
                self.pat_bound.truncate(bound);
                let expr = self.push(Expr::Let { pat, value }, self.unit, node);
                self.matched.push(Matched::Expr(expr));
                return expr;
            }
        };
        let value = self.expr(value, expect);
        let ty = stated.unwrap_or(self.tys[value]);
        let binding = self.declare(name, ty, mutability);
        let pat = self.push_pat(Pat::Binding(binding), ty, pattern);
        self.push(Expr::Let { pat, value }, self.unit, node)
    }

    /// `defer call`: the call is checked as a statement, and no jump leaves it.
    fn defer(&mut self, value: NodeId, node: NodeId) -> ExprId {
        let expect = if matches!(self.names.node(value), Node::Call { .. }) {
            Expect::Discard
        } else {
            let at = self.names.at(value);
            self.names.error(SemaError::DeferForm { at });
            // What else is deferred is reported, and its value is not held to anything.
            Expect::Type(self.error)
        };
        let outer = self.defer_loops.replace(self.loops.len());
        let call = self.expr(value, expect);
        self.defer_loops = outer;
        self.push(Expr::Defer(call), self.unit, node)
    }

    /// Reports a jump that would leave the deferred call it is in.
    fn jump_from_defer(&mut self, loops_left: usize, node: NodeId) {
        if self
            .defer_loops
            .is_some_and(|loops| self.loops.len() - loops < loops_left)
        {
            let at = self.names.at_token(self.names.first_token(node));
            self.names.error(SemaError::JumpFromDefer { at });
        }
    }

    /// `match scrutinee { arms }`: the first arm whose pattern matches gives the value. The
    /// arms' type is the first's that has one, as `if`'s.
    fn match_(
        &mut self,
        scrutinee: NodeId,
        arms: NodeList,
        node: NodeId,
        expect: Expect,
    ) -> ExprId {
        let scrutinee = self.place(scrutinee, Expect::None);
        let scrutinee_ty = self.ty(scrutinee);
        let bound = self.pat_bound.len();
        let mark = self.stack.len();
        let mut expect = expect;
        let mut ty = None;
        for nth in 0..arms.len() {
            let arm = self.names.nth(arms, nth);
            let Node::Arm { pattern, value } = self.names.node(arm) else {
                unreachable!("a match's arms are arms");
            };
            let scope = self.names.locals_mark();
            let pat = self.pattern_top(pattern, scrutinee_ty);
            let value = self.expr(value, expect);
            self.names.leave(scope);
            let value_ty = self.ty(value);
            if !matches!(self.kind(value_ty), TyKind::Never | TyKind::Error) {
                if ty.is_none() {
                    ty = Some(value_ty);
                }
                if expect == Expect::None {
                    expect = Expect::Type(value_ty);
                }
            }
            let arm = self.push(Expr::Arm { pat, value }, value_ty, arm);
            self.stack.push(arm);
        }
        let pats: Vec<PatId> = self.stack[mark..]
            .iter()
            .map(|&arm| match self.exprs[arm] {
                Expr::Arm { pat, .. } => pat,
                _ => unreachable!("pushed as arms"),
            })
            .collect();
        let scrutinee = self.scrutinee(scrutinee, &pats, bound);
        self.pat_bound.truncate(bound);
        let arms = self.take_list(mark);
        let ty = match ty {
            Some(ty) => self.resolved(ty),
            // No arm gives a value: each leaves, or there is none.
            None => self.never,
        };
        let expr = self.push(Expr::Match { scrutinee, arms }, ty, node);
        self.matched.push(Matched::Expr(expr));
        expr
    }

    fn unsafe_block(&mut self, body: NodeId, node: NodeId, expect: Expect) -> ExprId {
        if self.is_unsafe_refused() {
            let at = self.names.at_token(self.names.first_token(node));
            self.names.error(SemaError::UnsafeRefused { at });
        }
        self.unsafe_depth += 1;
        let body = self.expr(body, expect);
        self.unsafe_depth -= 1;
        body
    }

    fn if_else(
        &mut self,
        condition: NodeId,
        then: NodeId,
        otherwise: Option<NodeId>,
        node: NodeId,
        expect: Expect,
    ) -> ExprId {
        if let Node::LetCondition { pattern, value } = self.names.node(condition) {
            return self.if_let(pattern, value, then, otherwise, node, expect);
        }
        let cond = self.expr(condition, Expect::Type(self.bool));
        let Some(otherwise) = otherwise else {
            // With no `else` there is no value where the condition does not hold.
            let then = self.expr(then, Expect::Discard);
            let expr = Expr::If {
                cond,
                then,
                otherwise: None,
            };
            return self.push(expr, self.unit, node);
        };
        let then = self.expr(then, expect);
        let (otherwise, ty) = self.otherwise(then, otherwise, expect);
        let expr = Expr::If {
            cond,
            then,
            otherwise: Some(otherwise),
        };
        self.push(expr, ty, node)
    }

    /// The `else` branch at `otherwise` of an `if` whose first branch is `then`, and the
    /// type of the two: with nothing stated, the first branch that has a type states it.
    fn otherwise(&mut self, then: ExprId, otherwise: NodeId, expect: Expect) -> (ExprId, TyId) {
        let then_ty = self.ty(then);
        let is_typed = !matches!(self.kind(then_ty), TyKind::Never | TyKind::Error);
        let expect = match expect {
            Expect::None if is_typed => Expect::Type(then_ty),
            _ => expect,
        };
        let otherwise = self.expr(otherwise, expect);
        let ty = if self.kind(then_ty) == TyKind::Never {
            self.ty(otherwise)
        } else {
            self.resolved(then_ty)
        };
        (otherwise, ty)
    }

    /// The body of a loop, and whether a `break` leaves the loop.
    fn loop_body(&mut self, body: NodeId) -> (ExprId, bool) {
        self.loops.push(false);
        let body = self.expr(body, Expect::Discard);
        let has_break = self.loops.pop().expect("pushed above");
        (body, has_break)
    }

    /// A `break` or a `continue`.
    fn jump(&mut self, jump: Expr, node: NodeId) -> ExprId {
        self.jump_from_defer(1, node);
        if let Some(has_break) = self.loops.last_mut() {
            *has_break |= jump == Expr::Break;
        } else {
            let at = self.names.at(node);
            self.names.error(SemaError::OutsideLoop { at });
        }
        self.push(jump, self.never, node)
    }

    fn return_(&mut self, value: Option<NodeId>, node: NodeId) -> ExprId {
        if self.exit_in_closure(ClosureExit::Return, node) {
            if let Some(value) = value {
                self.expr(value, Expect::Type(self.error));
            }
            return self.error_expr(node);
        }
        self.jump_from_defer(usize::MAX, node);
        let value = value.map(|value| self.expr(value, Expect::Returned(self.ret)));
        if value.is_none() && !matches!(self.kind(self.ret), TyKind::Unit | TyKind::Error) {
            let at = self.names.at(node);
            self.names.error(SemaError::Mismatch {
                expected: self.ret,
                found: self.unit,
                at,
            });
        }
        self.push(Expr::Return(value), self.never, node)
    }

    fn unary(&mut self, op: UnaryOp, operand: NodeId, node: NodeId, expect: Expect) -> ExprId {
        let op = match op {
            // A `-` written before a number is the number's own: `-128_i8` fits.
            UnaryOp::Neg if matches!(self.names.node(operand), Node::Int | Node::Float) => {
                return self.literal(node, operand, true, expect);
            }
            UnaryOp::Neg => UnOp::Neg,
            UnaryOp::Not => UnOp::Not,
            UnaryOp::Ref => return self.reference(Mutability::Shared, operand, node, expect),
            UnaryOp::RefMut => return self.reference(Mutability::Mutable, operand, node, expect),
            UnaryOp::Deref => return self.deref(operand, node),
            UnaryOp::DerefMut => return self.unsupported(node),
        };
        let hint = self.operand_hint(expect);
        let value = self.infer_expr(operand, hint);
        if op == UnOp::Neg {
            let ty = self.ty(value);
            if !self.is_builtin_operand(ty) {
                return self.negation_trait(value, node);
            }
        }
        let value = self.held_to(value, hint);
        let mut ty = self.ty(value);
        let is_taken = match (op, self.kind(ty)) {
            (_, TyKind::Never | TyKind::Error)
            | (UnOp::Neg, TyKind::Float(_))
            | (UnOp::Not, TyKind::Bool | TyKind::Int(_)) => true,
            (UnOp::Neg, TyKind::Int(int)) => int.signedness() == Signedness::Signed,
            (UnOp::Neg, TyKind::Infer(_)) => {
                // Whether it has a sign is known when the statement ends.
                self.negations.push(value);
                true
            }
            (UnOp::Not, TyKind::Infer(var)) => var.kind == VarKind::Int,
            _ => false,
        };
        if !is_taken {
            let at = self.names.at(operand);
            self.names.error(SemaError::Operand { ty, at });
            ty = self.error;
        }
        self.push(Expr::Unary { op, operand: value }, ty, node)
    }

    /// `&operand` or `&mut operand`
    fn reference(
        &mut self,
        mutability: Mutability,
        operand: NodeId,
        node: NodeId,
        expect: Expect,
    ) -> ExprId {
        // The place a reference goes to states what it refers to.
        let hint = match expect.ty() {
            Some(ty) => {
                let ty = self.resolved(ty);
                match self.kind(ty) {
                    // A value of any type that implements the trait is taken where a `dyn` is
                    // stated, and the reference is held to it.
                    TyKind::Ref { pointee, .. } if matches!(self.kind(pointee), TyKind::Dyn(_)) => {
                        Expect::None
                    }
                    // A closure is written with no `&` where a `&fn` is taken.
                    TyKind::Ref { pointee, .. } if matches!(self.kind(pointee), TyKind::Fn(_)) => {
                        Expect::None
                    }
                    TyKind::Ref { pointee, .. } | TyKind::Ptr { pointee, .. } => {
                        Expect::Type(pointee)
                    }
                    // What is reported states nothing, and takes everything.
                    TyKind::Error => Expect::Type(ty),
                    _ => Expect::None,
                }
            }
            None => Expect::None,
        };
        let place = match hint {
            // What an array refers to is taken where a slice is stated: the values' type
            // goes to the array, and the reference is held to the slice.
            Expect::Type(pointee) if matches!(self.kind(pointee), TyKind::Slice(_)) => {
                self.infer_expr(operand, hint)
            }
            _ => self.place(operand, hint),
        };
        if mutability == Mutability::Mutable {
            self.changeable(place, Change::Borrow);
        }
        let pointee = self.ty(place);
        // The closure a `fn` owns is reached through it, a place no lowering reads yet.
        if let TyKind::Fn(_) = self.kind(pointee) {
            return self.unsupported(node);
        }
        let ty = self.names.reference(mutability, pointee);
        let borrow = Borrow::from(mutability);
        self.push(Expr::Ref { borrow, place }, ty, node)
    }

    /// `*operand`
    fn deref(&mut self, operand: NodeId, node: NodeId) -> ExprId {
        let reference = self.place(operand, Expect::None);
        let ty = self.ty(reference);
        match self.kind(ty) {
            // Where the length of a place of `Str` is, a value of no size its type states, is
            // not decided.
            TyKind::Ref { pointee, .. } if self.kind(pointee) == TyKind::Str => {
                self.unsupported(node)
            }
            TyKind::Ref { pointee, .. } => self.push(Expr::Deref(reference), pointee, node),
            TyKind::Ptr { pointee, .. } => {
                if self.unsafe_depth == 0 {
                    let at = self.names.at_token(self.names.first_token(node));
                    self.names.error(SemaError::UnsafeDeref { at });
                }
                self.push(Expr::Deref(reference), pointee, node)
            }
            TyKind::Error => self.error_expr(node),
            _ => {
                let at = self.names.at(operand);
                self.names.error(SemaError::Operand { ty, at });
                self.error_expr(node)
            }
        }
    }

    /// What an expression refers to through every reference, and itself where it is none.
    fn through_references(&mut self, mut expr: ExprId) -> ExprId {
        loop {
            let ty = self.ty(expr);
            let TyKind::Ref { pointee, .. } = self.kind(ty) else {
                return expr;
            };
            expr = self.push(Expr::Deref(expr), pointee, self.node(expr));
        }
    }

    fn binary(
        &mut self,
        op: BinaryOp,
        lhs: NodeId,
        rhs: NodeId,
        node: NodeId,
        expect: Expect,
    ) -> ExprId {
        match Operator::from(op) {
            Operator::Value(op) => {
                let hint = if op.is_comparison() {
                    Expect::None
                } else {
                    self.operand_hint(expect)
                };
                // An operator reads its operands where they stand: none takes a value that is
                // not copied yet.
                let left = self.infer_expr(lhs, hint);
                let left_ty = self.ty(left);
                // A trait's operator gives a type of its own, which the place states nothing of.
                if !self.is_builtin_operand(left_ty) {
                    return self.binary_trait(op, left, rhs, node);
                }
                // The operand beside it states a literal's type.
                let beside = match self.kind(left_ty) {
                    TyKind::Never => hint,
                    _ => Expect::Type(left_ty),
                };
                let right = self.infer_expr(rhs, beside);
                let operator = LangOperator::Binary(op);
                let right_ty = self.ty(right);
                if let Some(def) = self.mixed_operator(operator, left_ty, right_ty) {
                    return self.binary_call(def, left, right, node);
                }
                // The operator is the number's own, whose type the place does state.
                let left = self.held_to(left, hint);
                let left_ty = self.ty(left);
                let beside = match self.kind(left_ty) {
                    TyKind::Never => hint,
                    _ => Expect::Type(left_ty),
                };
                let right = self.held_to(right, beside);
                let ty = match self.kind(left_ty) {
                    TyKind::Never => self.ty(right),
                    _ => self.resolved(left_ty),
                };
                let ty = self.operand(op, ty, lhs);
                let ty = if op.is_comparison() { self.bool } else { ty };
                let expr = Expr::Binary {
                    op,
                    lhs: left,
                    rhs: right,
                };
                self.push(expr, ty, node)
            }
            Operator::Logic(op) => self.logic(op, lhs, rhs, node),
            Operator::Assign(op) => self.assign(op, lhs, rhs, node),
            Operator::Range => self.range_value(lhs, rhs, node, expect),
            Operator::RangeInclusive => self.unsupported(node),
        }
    }

    /// The operands' type where the operator takes it, and the error type where it is
    /// reported for not being taken.
    fn operand(&mut self, op: BinOp, ty: TyId, operand: NodeId) -> TyId {
        let is_taken = match (op.operands(), self.kind(ty)) {
            (_, TyKind::Never | TyKind::Error | TyKind::Int(_))
            | (Operands::Numbers | Operands::Equal, TyKind::Float(_) | TyKind::Infer(_))
            | (Operands::Equal, TyKind::Bool) => true,
            (Operands::Integers, TyKind::Infer(var)) => var.kind == VarKind::Int,
            _ => false,
        };
        if is_taken {
            return ty;
        }
        let at = self.names.at(operand);
        self.names.error(SemaError::Operand { ty, at });
        self.error
    }

    fn logic(&mut self, op: LogicOp, lhs: NodeId, rhs: NodeId, node: NodeId) -> ExprId {
        let lhs = self.place(lhs, Expect::Type(self.bool));
        let rhs = self.place(rhs, Expect::Type(self.bool));
        self.push(Expr::Logic { op, lhs, rhs }, self.bool, node)
    }

    fn assign(&mut self, op: Option<BinOp>, lhs: NodeId, rhs: NodeId, node: NodeId) -> ExprId {
        let place = self.place(lhs, Expect::None);
        let mut ty = self.ty(place);
        if let Some(op) = op
            && !self.is_builtin_operand(ty)
        {
            return self.assign_trait(op, place, rhs, node);
        }
        let value = self.infer_expr(rhs, Expect::Type(ty));
        if let Some(op) = op {
            let operator = LangOperator::Assign(op);
            let value_ty = self.ty(value);
            if let Some(def) = self.mixed_operator(operator, ty, value_ty) {
                let value = self.given(value, Expect::Type(value_ty), Borrow::TwoPhase);
                return self.assign_call(def, place, value, node);
            }
        }
        self.changeable(place, Change::Assign);
        if let Some(op) = op {
            ty = self.operand(op, ty, lhs);
        }
        let expect = Expect::Type(ty);
        let value = self.given(value, expect, Borrow::Mutable);
        let value = self.held_to(value, expect);
        self.push(Expr::Assign { op, place, value }, self.unit, node)
    }

    /// Reports what is changed where it cannot be: a binding that is not `mut` or a field
    /// of one, what a `&` leads to, and, assigned to, what is no place. What `Index.index`
    /// gives is changed through `IndexMut.index_mut`, which lends what it indexes as
    /// `&mut`.
    fn changeable(&mut self, place: ExprId, mut change: Change) {
        let at = self.names.at(self.node(place));
        let mut expr = place;
        // Past a `&mut` only that reference is read, so what holds it needs no `mut` and is
        // no place: no `&` may stand on the way to it still.
        let mut is_through_mut = false;
        let binding = loop {
            match self.exprs[expr] {
                Expr::Field { base, .. } | Expr::Index { base, .. } | Expr::Slice { base, .. } => {
                    expr = base;
                }
                Expr::Deref(reference) => {
                    if let Some(base) = self.index_mut(reference) {
                        // What is indexed is lent, and needs to be no place of its own.
                        (change, expr) = (Change::Borrow, base);
                        continue;
                    }
                    let ty = self.ty(reference);
                    let (through, mutability) = match self.kind(ty) {
                        TyKind::Ref { mutability, .. } => (Through::Reference, mutability),
                        TyKind::Ptr { mutability, .. } => (Through::Pointer, mutability),
                        other => unreachable!("a {other:?} is read through"),
                    };
                    if mutability == Mutability::Shared {
                        self.names.error(SemaError::BehindShared { through, at });
                        return;
                    }
                    (is_through_mut, expr) = (true, reference);
                }
                Expr::Binding(binding) if !is_through_mut => break binding,
                // What a `&mut` a closure captures refers to is changed through it.
                Expr::Binding(binding) => return self.capture_changed(binding, at),
                Expr::Error => return,
                _ => {
                    if change == Change::Assign && !is_through_mut {
                        self.names.error(SemaError::NotAPlace { at });
                    }
                    return;
                }
            }
        };
        self.capture_changed(binding, at);
        let Binding {
            name, mutability, ..
        } = self.bindings[binding];
        if mutability == Mutability::Shared {
            let declared = self.binding_tokens[index::to_usize(binding.index())];
            let declared = self.names.at_token(declared);
            self.names
                .error(SemaError::NotMutable { name, at, declared });
        }
    }

    fn field(&mut self, base: NodeId, name: TokenId, node: NodeId, expect: Expect) -> ExprId {
        if let Some(module) = self.module_before_dot(base) {
            return match self.names.member(module, name) {
                Ok(def) => self.named_value(Named::Def(def), node, expect),
                Err(Reported(())) => self.error_expr(node),
            };
        }
        if self.names.token_text(name) == "move" {
            return self.unsupported(node);
        }
        // `Shape.Empty`, a variant with no fields.
        if let Some((named, written)) = self.named_before_dot(base) {
            return match named {
                Ok(Named::Def(def)) if self.names.program.defs[def].kind == DefKind::Enum => {
                    self.variant_without_fields(def, written, name, node)
                }
                Ok(named) => {
                    self.named_value(named, base, Expect::None);
                    self.error_expr(node)
                }
                Err(Reported(())) => self.error_expr(node),
            };
        }
        let base = self.place(base, Expect::None);
        let base = self.through_references(base);
        let ty = self.ty(base);
        let field = match self.kind(ty) {
            TyKind::Adt { def, args } if self.names.program.defs[def].kind == DefKind::Struct => {
                self.field_index(def, name)
                    .and_then(|field| Ok((field, self.field_ty(def, args, field, name)?)))
            }
            TyKind::Tuple(_) => {
                let of = FieldsOf::Tuple(ty);
                self.field_position(of, name)
                    .map(|field| (field, self.names.program.field_ty(ty, field)))
            }
            TyKind::Error => Err(Reported(())),
            _ => {
                let (of, at) = (FieldsOwner::Ty(ty), self.names.at_token(name));
                Err(self.names.error(SemaError::NoField { of, at }))
            }
        };
        match field {
            Ok((field, ty)) => self.push(Expr::Field { base, field }, ty, node),
            Err(Reported(())) => self.error_expr(node),
        }
    }

    /// What a name before a dot or a callee stands for, where no value is: an item that is
    /// no binding, by its name or as a member of a module, with the generic arguments
    /// written after it. `None` where it is something else.
    fn named_before_dot(&mut self, base: NodeId) -> Option<(Result<Named, Reported>, Written)> {
        match self.names.node(base) {
            Node::Name => {
                let token = self.names.first_token(base);
                let name = self.names.symbol(token);
                // `None` is a value, and `Some` a variant called.
                if self.names.local(name).is_some() || self.names.is_lang_variant(token) {
                    return None;
                }
                let named = self.names.name(token);
                (!self.is_comptime(named)).then_some((named, None))
            }
            Node::Field { base, name } => {
                let module = self.module_before_dot(base)?;
                let named = self.names.member(module, name).map(Named::Def);
                (!self.is_comptime(named)).then_some((named, None))
            }
            Node::Bracket { base, args } => {
                let (named, written) = self.named_before_dot(base)?;
                if written.is_some() {
                    return Some((Err(self.names.unsupported(base)), None));
                }
                Some((named, Some(args)))
            }
            _ => None,
        }
    }

    /// Whether a name stands for a `comptime` binding, which is a value.
    fn is_comptime(&self, named: Result<Named, Reported>) -> bool {
        matches!(named, Ok(Named::Def(def)) if self.names.program.defs[def].kind == DefKind::Comptime)
    }

    /// `Shape.Empty`: a value of the variant of `def` named at `name`, which has no fields,
    /// with the generic arguments `written`.
    fn variant_without_fields(
        &mut self,
        def: DefId,
        written: Written,
        name: TokenId,
        node: NodeId,
    ) -> ExprId {
        let Ok(variant) = self.variant_named(def, name) else {
            return self.error_expr(node);
        };
        self.unit_variant(def, written, variant, node)
    }

    /// A value of the variant at `variant` of `def`, which has no fields, with the generic
    /// arguments `written`.
    fn unit_variant(&mut self, def: DefId, written: Written, variant: u32, node: NodeId) -> ExprId {
        if self.has_fields(def, variant) {
            let at = self.names.at(node);
            let of = FieldsOwner::Variant { def, variant };
            self.names.error(SemaError::VariantForm { of, at });
            return self.error_expr(node);
        }
        let Ok(args) = self.item_args(def, written, node) else {
            return self.error_expr(node);
        };
        let ty = self.names.intern(TyKind::Adt { def, args });
        let inits = IdList::default();
        self.push(Expr::Variant { variant, inits }, ty, node)
    }

    /// Whether the variant at `variant` of the enum `def`, whose variants are read, has
    /// fields.
    pub(super) fn has_fields(&self, def: DefId, variant: u32) -> bool {
        !self.names.program.variants(def)[index::to_usize(variant)]
            .fields
            .is_empty()
    }

    /// An array value, `[a, b, c]`: its values evaluated as written, each of the type of the
    /// first or of what the place states, an array or a slice it is referred to as. The type
    /// of its values may not be must-close, which the statement's end finds where it is
    /// inferred.
    fn array_value(&mut self, items: NodeList, node: NodeId, expect: Expect) -> ExprId {
        let stated = match expect.ty().map(|ty| self.resolved(ty)) {
            Some(ty) => match self.kind(ty) {
                TyKind::Array { elem, .. } | TyKind::Slice(elem) => Some(elem),
                // What is reported states nothing of its values.
                TyKind::Error => Some(ty),
                _ => None,
            },
            None => None,
        };
        let elem = match (stated, items.len()) {
            (Some(elem), _) => elem,
            (None, 0) => {
                let at = self.names.at(node);
                self.names.error(SemaError::EmptyArray { at });
                return self.error_expr(node);
            }
            (None, _) => {
                let types = &mut self.names.program.types;
                self.infer.fresh(VarKind::Any, types)
            }
        };
        let mark = self.stack.len();
        for nth in 0..items.len() {
            let item = self.names.nth(items, nth);
            let item = self.expr(item, Expect::Type(elem));
            self.stack.push(item);
        }
        let items_list = self.take_list(mark);
        let at = self.names.at(node);
        self.held.push(ClosingArg {
            ty: elem,
            of: ArgOf::Element,
            closing: Closing::Dropped,
            at,
        });
        let len = Value::Int {
            ty: IntType::Usize,
            bits: u64::from(items.len()),
        };
        let len = self.names.program.values.intern(len);
        let ty = self.names.intern(TyKind::Array { elem, len });
        self.push(Expr::Array { items: items_list }, ty, node)
    }

    /// `base[index]` or `base[start..end]`, where `base` is a value: a value of an array or
    /// a slice, through every reference, or a slice of it, and on a type of the program what
    /// its `Index` gives. Where `base` names an item, the brackets are its generic
    /// arguments, which only a call or a dot takes yet.
    fn index(&mut self, base: NodeId, args: NodeList, node: NodeId) -> ExprId {
        if self.named_before_dot(base).is_some() {
            return self.unsupported(node);
        }
        let base = self.place(base, Expect::None);
        let base = self.through_references(base);
        let ty = self.ty(base);
        let usize = self.names.intern(TyKind::Int(IntType::Usize));
        let at = self.names.at(node);
        if args.len() != 1 {
            self.names.error(SemaError::IndexArgs { at });
            return self.error_expr(node);
        }
        let arg = self.names.nth(args, 0);
        let is_range = matches!(
            self.names.node(arg),
            Node::Binary {
                op: BinaryOp::Range,
                ..
            }
        );
        let elem = match self.kind(ty) {
            TyKind::Array { elem, .. } | TyKind::Slice(elem) => elem,
            TyKind::Error => return self.error_expr(node),
            // A range is no value yet.
            _ if !self.is_builtin_operand(ty) && is_range => return self.unsupported(node),
            _ if !self.is_builtin_operand(ty) => return self.index_trait(base, arg, node),
            _ => {
                self.names.error(SemaError::NotIndexable { ty, at });
                return self.error_expr(node);
            }
        };
        if let Node::Binary {
            op: BinaryOp::Range,
            lhs,
            rhs,
        } = self.names.node(arg)
        {
            let start = self.expr(lhs, Expect::Type(usize));
            let end = self.expr(rhs, Expect::Type(usize));
            let slice = self.names.intern(TyKind::Slice(elem));
            return self.push(Expr::Slice { base, start, end }, slice, node);
        }
        let index = self.expr(arg, Expect::Type(usize));
        self.push(Expr::Index { base, index }, elem, node)
    }

    /// A tuple value, `(w: 800, h: 600)`: its fields evaluated as written, its type their
    /// names and types in any order.
    fn tuple_value(&mut self, fields: NodeList, node: NodeId, expect: Expect) -> ExprId {
        let stated = match expect.ty().map(|ty| self.resolved(ty)) {
            Some(ty) if matches!(self.kind(ty), TyKind::Tuple(_)) => Some(ty),
            _ => None,
        };
        let mark = self.stack.len();
        let tuple_mark = self.tuple_fields.len();
        let mut is_whole = true;
        for nth in 0..fields.len() {
            let field = self.names.nth(fields, nth);
            let Node::Labeled { name, value } = self.names.node(field) else {
                let at = self.names.at(field);
                self.names.error(SemaError::UnlabeledField { at });
                self.expr(field, Expect::Type(self.error));
                is_whole = false;
                continue;
            };
            let symbol = self.names.symbol(name);
            let hint = stated.and_then(|stated| {
                let TyKind::Tuple(fields) = self.kind(stated) else {
                    unreachable!("matched above");
                };
                let fields = &self.names.program.tuples[fields];
                fields
                    .iter()
                    .find(|field| field.name == symbol)
                    .map(|field| field.ty)
            });
            let value = self.expr(value, hint.map_or(Expect::None, Expect::Type));
            if self.tuple_fields[tuple_mark..]
                .iter()
                .any(|field| field.name == symbol)
            {
                let at = self.names.at_token(name);
                self.names.error(SemaError::SetTwice { at });
                is_whole = false;
                continue;
            }
            let ty = self.ty(value);
            self.tuple_fields.push(TupleField { name: symbol, ty });
            self.stack.push(value);
        }
        if !is_whole {
            self.tuple_fields.truncate(tuple_mark);
            self.stack.truncate(mark);
            return self.error_expr(node);
        }
        // Each value's position in the type, which orders its fields by their names.
        let written = self.tuple_fields[tuple_mark..].to_vec();
        let mut sorted = self.tuple_fields.split_off(tuple_mark);
        let ty = self.names.program.tuple(&mut sorted);
        for (nth, field) in written.iter().enumerate() {
            let position = sorted
                .iter()
                .position(|sorted| sorted.name == field.name)
                .expect("the sorted fields are the written ones");
            let value = self.stack[mark + nth];
            let init = Expr::Init {
                field: index::from_usize(position),
                value,
            };
            self.stack[mark + nth] = self.push(init, field.ty, self.node(value));
        }
        let inits = self.take_list(mark);
        self.push(Expr::Struct { inits }, ty, node)
    }

    /// How many fields a struct, a variant or a tuple has: none where they are reported.
    fn fields_len(&mut self, of: FieldsOf) -> Option<u32> {
        match of {
            FieldsOf::Struct { def, .. } => self
                .names
                .struct_fields(def)
                .ok()
                .map(|fields| fields.end - fields.start),
            FieldsOf::Variant { ty, variant } => Some(index::from_usize(
                self.names.program.variant_fields(ty, variant).len(),
            )),
            FieldsOf::Tuple(ty) => Some(self.names.program.field_count(ty)),
        }
    }

    /// The type of the one field of `of`, where it is a variant of the library's `Option` or
    /// `Result`, which `DESIGN.md` writes with no name: `Some(x)`. `None` for any other.
    fn positional_field(&mut self, of: FieldsOf) -> Option<TyId> {
        let FieldsOf::Variant { ty, variant } = of else {
            return None;
        };
        let TyKind::Adt { def, args } = self.kind(ty) else {
            unreachable!("a variant is an enum's");
        };
        self.names.program.lang.item_of(def)?;
        // A lang enum of another shape is reported.
        let [field] = self.names.program.variant_fields(ty, variant) else {
            return None;
        };
        let declared = field.ty;
        Some(self.declared(declared, args))
    }

    /// The one value written of a variant whose value has no name, of `args` at `node`, as
    /// `x` of `Some(x)`; `None` where it is not one value with no name, which is reported.
    fn positional_arg(&mut self, args: NodeList, node: NodeId) -> Option<NodeId> {
        if args.len() != 1 {
            let at = self.names.at(node);
            self.names.error(SemaError::ArgumentCount {
                expected: 1,
                found: args.len(),
                at,
            });
            return None;
        }
        let arg = self.names.nth(args, 0);
        if let Node::Labeled { name, .. } = self.names.node(arg) {
            let at = self.names.at_token(name);
            self.names.error(SemaError::LabeledVariant { at });
            return None;
        }
        Some(arg)
    }

    /// The name of the field at a position of a struct, a variant or a tuple.
    fn field_symbol(&self, of: FieldsOf, field: u32) -> Symbol {
        let program = &*self.names.program;
        match of {
            FieldsOf::Struct { def, .. } => {
                let fields = program.adt_fields(def).expect("a struct with fields read");
                program.fields(fields)[index::to_usize(field)].name
            }
            FieldsOf::Variant { ty, variant } => {
                program.variant_fields(ty, variant)[index::to_usize(field)].name
            }
            FieldsOf::Tuple(ty) => program.field_symbol(ty, field),
        }
    }

    /// The position of the field named at `name` in a struct, a variant or a tuple.
    fn field_position(&mut self, of: FieldsOf, name: TokenId) -> Result<u32, Reported> {
        let symbol = self.names.symbol(name);
        let (found, owner) = match of {
            FieldsOf::Struct { def, .. } => return self.field_index(def, name),
            FieldsOf::Variant { ty, variant } => {
                let TyKind::Adt { def, .. } = self.kind(ty) else {
                    unreachable!("a variant is an enum's");
                };
                (
                    self.names
                        .program
                        .variant_fields(ty, variant)
                        .iter()
                        .position(|field| field.name == symbol),
                    FieldsOwner::Variant { def, variant },
                )
            }
            FieldsOf::Tuple(ty) => {
                let TyKind::Tuple(fields) = self.kind(ty) else {
                    unreachable!("a tuple's fields are a tuple's");
                };
                let fields = &self.names.program.tuples[fields];
                let found = fields.iter().position(|field| field.name == symbol);
                (found, FieldsOwner::Ty(ty))
            }
        };
        if let Some(found) = found {
            return Ok(index::from_usize(found));
        }
        let (of, at) = (owner, self.names.at_token(name));
        Err(self.names.error(SemaError::NoField { of, at }))
    }

    /// The type of the field at a position of a struct, a variant or a tuple, which the
    /// module being checked may name, at `name`: a variant's and a tuple's fields are seen
    /// wherever they are.
    fn field_visible_ty(
        &mut self,
        of: FieldsOf,
        field: u32,
        name: TokenId,
    ) -> Result<TyId, Reported> {
        match of {
            FieldsOf::Struct { def, args } => self.field_ty(def, args, field, name),
            FieldsOf::Variant { ty, variant } => {
                let TyKind::Adt { args, .. } = self.kind(ty) else {
                    unreachable!("a variant is an enum's");
                };
                let declared =
                    self.names.program.variant_fields(ty, variant)[index::to_usize(field)].ty;
                Ok(self.declared(declared, args))
            }
            FieldsOf::Tuple(ty) => Ok(self.names.program.field_ty(ty, field)),
        }
    }

    /// The position in a struct of the field named at `name`.
    fn field_index(&mut self, owner: DefId, name: TokenId) -> Result<u32, Reported> {
        self.names.struct_fields(owner)?;
        let symbol = self.names.symbol(name);
        if let Some(&field) = self.names.program.field_indices.get(&(owner, symbol)) {
            return Ok(field);
        }
        let of = FieldsOwner::Def(owner);
        let at = self.names.at_token(name);
        Err(self.names.error(SemaError::NoField { of, at }))
    }

    /// The type of a field of the struct `owner` with the arguments `args`, which the module
    /// being checked may name, at `name`.
    fn field_ty(
        &mut self,
        owner: DefId,
        args: ArgsId,
        field: u32,
        name: TokenId,
    ) -> Result<TyId, Reported> {
        let fields = self.names.struct_fields(owner)?;
        let program = &*self.names.program;
        let field = program.fields(fields)[index::to_usize(field)];
        if field.visibility == Visibility::Private
            && program.defs[owner].module != self.names.module()
        {
            let declared = program.field_location(owner, &field);
            let at = self.names.at_token(name);
            return Err(self.names.error(SemaError::Private { at, declared }));
        }
        Ok(self.declared(field.ty, args))
    }

    /// A type as a definition declares it, `ty`, for the arguments `args` of its generic
    /// parameters.
    fn declared(&mut self, ty: TyId, args: ArgsId) -> TyId {
        if self.names.program.args[args].is_empty() {
            return ty;
        }
        self.names.program.subst(ty, args)
    }

    /// The generic arguments of `def` where it is named at `node`, with the arguments
    /// `written`: each after them is inferred by the end of the statement, as an expression
    /// takes no default.
    pub(super) fn item_args(
        &mut self,
        def: DefId,
        written: Written,
        node: NodeId,
    ) -> Result<ArgsId, Reported> {
        let params = self.names.program.generics[def].clone();
        if params.is_empty() && written.is_none() {
            return Ok(Program::NO_ARGS);
        }
        let mark = self.arg_stack.len();
        let pushed = self.push_args(def, params, written, node);
        Ok(self.take_args(def, mark, pushed?, node))
    }

    /// The generic arguments of a method, `def`, of the type `owner` with its arguments
    /// `owner_args`, as the value it is called on or the type before the dot has them: the
    /// method's own are inferred. An argument of the type's parameter marked `@must_close`
    /// is held to the `impl` block's, which may not be.
    fn method_args(
        &mut self,
        def: DefId,
        owner: Owner,
        owner_args: ArgsId,
        node: NodeId,
    ) -> Result<ArgsId, Reported> {
        let params = self.names.program.generics[def].clone();
        let owned = index::from_usize(self.names.program.args[owner_args].len());
        debug_assert!(owned <= params.end - params.start);
        // A built-in type marks none of its parameters.
        let types = match owner {
            Owner::Adt(owner) => self.names.program.generics[owner].clone(),
            Owner::Builtin(_) | Owner::Array | Owner::Ptr(_) => 0..0,
        };
        for nth in 0..types.len().min(index::to_usize(owned)) {
            let nth = index::from_usize(nth);
            let of_type = self.names.program.generic_params[index::to_usize(types.start + nth)];
            let of_impl = self.names.program.generic_params[index::to_usize(params.start + nth)];
            if let (
                GenericKind::Ty {
                    closing: Closing::MustClose,
                    ..
                },
                GenericKind::Ty {
                    closing: Closing::Dropped,
                    ..
                },
                Arg::Ty(ty),
            ) = (
                of_type.kind,
                of_impl.kind,
                self.names.program.args[owner_args][index::to_usize(nth)],
            ) {
                let at = self.names.at(node);
                self.held.push(ClosingArg {
                    ty,
                    of: ArgOf::Param {
                        def,
                        name: of_impl.name,
                    },
                    closing: Closing::Dropped,
                    at,
                });
            }
        }
        if owned == params.end - params.start {
            return Ok(owner_args);
        }
        let mark = self.arg_stack.len();
        for nth in 0..index::to_usize(owned) {
            let arg = self.names.program.args[owner_args][nth];
            self.arg_stack.push(arg);
        }
        let pushed = self.push_args(def, params.start + owned..params.end, None, node);
        Ok(self.take_args(def, mark, pushed?, node))
    }

    /// Pushes the arguments of the generic parameters `params` of `def`, a part of its run,
    /// to `arg_stack`: those `written`, then a variable for each after them. Whether any is
    /// a variable; on an error, `arg_stack` is as it was.
    fn push_args(
        &mut self,
        def: DefId,
        params: Range<u32>,
        written: Written,
        node: NodeId,
    ) -> Result<Inference, Reported> {
        let mark = self.arg_stack.len();
        let count = params.end - params.start;
        let found = written.map_or(0, NodeList::len);
        if found > count {
            let at = self.names.at(node);
            return Err(self
                .names
                .error(SemaError::GenericArgCount { def, found, at }));
        }
        let mut result = Ok(if found < count {
            Inference::Some
        } else {
            Inference::None
        });
        for nth in 0..count {
            let param = self.names.program.generic_params[index::to_usize(params.start + nth)];
            let arg = match (written, param.kind) {
                (Some(written), _) if nth < found => {
                    let arg = self.names.nth(written, nth);
                    self.names.arg(def, param, arg, Visibility::Private)
                }
                (_, GenericKind::Ty { closing, .. }) => {
                    let types = &mut self.names.program.types;
                    let ty = self.infer.fresh(VarKind::Any, types);
                    let at = self.names.at(node);
                    self.held.push(ClosingArg {
                        ty,
                        of: ArgOf::Param {
                            def,
                            name: param.name,
                        },
                        closing,
                        at,
                    });
                    Ok(Arg::Ty(ty))
                }
                (_, GenericKind::Value(ty)) => ty.map(|ty| {
                    let values = &mut self.names.program.values;
                    Arg::Value(self.infer.fresh_value(ty, values))
                }),
            };
            match arg {
                Ok(arg) => self.arg_stack.push(arg),
                Err(reported) => result = Err(reported),
            }
        }
        if result.is_err() {
            self.arg_stack.truncate(mark);
        }
        result
    }

    /// The arguments of `def` pushed to `arg_stack` since it was `mark` long, named at
    /// `node`: where any is a variable, it is to be known by the end of the statement.
    fn take_args(&mut self, def: DefId, mark: usize, inference: Inference, node: NodeId) -> ArgsId {
        let args = self.names.program.args.intern(&self.arg_stack[mark..]);
        self.arg_stack.truncate(mark);
        if inference == Inference::Some {
            self.inferred.push(Inferred { def, args, node });
        }
        args
    }

    /// Binds each variable of `args` that is free to the error: what is reported says why
    /// nothing states it.
    pub(super) fn forget_args(&mut self, args: ArgsId) {
        for nth in 0..self.names.program.args[args].len() {
            match self.names.program.args[args][nth] {
                Arg::Ty(ty) => {
                    let ty = self.infer.resolve(&self.names.program.types, ty);
                    if let TyKind::Infer(var) = self.kind(ty) {
                        self.infer.bind(var, self.error);
                    }
                }
                Arg::Value(value) => {
                    let values = &self.names.program.values;
                    if let Ok(Value::Infer { index, .. }) = self
                        .infer
                        .resolve_value(values, value)
                        .map(|value| values[value])
                    {
                        self.infer.bind_value(index, Err(Reported(())));
                    }
                }
            }
        }
    }

    fn call(&mut self, callee: NodeId, args: NodeList, node: NodeId) -> ExprId {
        let named = match self.names.node(callee) {
            Node::Field { base, name } => {
                if let Some(module) = self.module_before_dot(base) {
                    self.names
                        .member(module, name)
                        .map(|def| (Named::Def(def), None))
                } else if self.names.token_text(name) == "drop" {
                    return self.drop(base, args, node);
                } else if self.names.token_text(name) == "move" {
                    return self.move_(base, args, node);
                } else if let Some(owner) = self.type_before_dot(base, callee) {
                    return self.call_on_type(owner, base, name, args, node);
                } else {
                    return self.method_call(base, name, args, node);
                }
            }
            Node::Name | Node::Bracket { .. } => match self.named_before_dot(callee) {
                Some((named, written)) => named.map(|named| (named, written)),
                None if self.names.node(callee) == Node::Name
                    && self.names.is_lang_variant(self.names.first_token(callee)) =>
                {
                    self.names
                        .name(self.names.first_token(callee))
                        .map(|named| (named, None))
                }
                // A binding, which may hold a `fn` or refer to one.
                None if self.names.node(callee) == Node::Name => {
                    return self.call_fn(callee, args, node);
                }
                // A value indexed, which is called in no batch yet.
                None => Err(self.names.unsupported(callee)),
            },
            Node::Paren { .. } => return self.call_fn(callee, args, node),
            _ => Err(self.names.unsupported(callee)),
        };
        match named {
            Ok((Named::Def(def), written)) => match self.names.program.defs[def].kind {
                DefKind::Fn | DefKind::ExternFn => {
                    if let Ok(instance) = self.item_args(def, written, callee) {
                        return self.call_function(def, None, instance, args, node);
                    }
                }
                DefKind::Struct => return self.struct_value(def, written, args, node),
                DefKind::Enum | DefKind::Trait => self.expected(Expected::Function, callee),
                // Reported where it is declared.
                DefKind::Effect => {}
                DefKind::Comptime => unreachable!("a comptime binding called is a value"),
                DefKind::AssocType => unreachable!("an associated type is named after its type"),
                DefKind::Closure => unreachable!("a closure has no name a program writes"),
            },
            Ok((Named::Variant { def, variant }, _)) => {
                return self.variant_value(def, None, variant, args, node);
            }
            Ok((Named::Builtin(Builtin::Unchecked), _)) => {
                self.names.unsupported(callee);
            }
            Ok((Named::Module(_) | Named::Builtin(_), _)) => {
                self.expected(Expected::Function, callee);
            }
            Err(Reported(())) => {}
        }
        self.arguments_alone(args);
        self.error_expr(node)
    }

    /// `Shape.Circle(r: 1.0)`, `Vec[i32].new(a)` or `i32.abs(n)`: a variant of an enum, or a
    /// function of a type, `owner`, named before the dot with the arguments written there.
    fn call_on_type(
        &mut self,
        before: Result<(BeforeDot, Written), Reported>,
        base: NodeId,
        name: TokenId,
        args: NodeList,
        node: NodeId,
    ) -> ExprId {
        if let Ok((BeforeDot::Type(Owner::Builtin(ty)), _)) = before
            && matches!(self.kind(ty), TyKind::Int(_) | TyKind::Float(_))
            && let Some(function) = number::number_function(self.names.token_text(name))
        {
            return self.conversion(function, ty, base, name, args, node);
        }
        let owner = match before {
            Ok((BeforeDot::Trait(def), written)) => {
                if let Ok((def, instance)) = self.trait_call(def, written, name, node) {
                    return self.call_function(def, None, instance, args, node);
                }
                self.arguments_alone(args);
                return self.error_expr(node);
            }
            Ok((BeforeDot::Param(ty), _)) => {
                let found = self.trait_method(ty, name, node).unwrap_or_else(|| {
                    let (of, at) = (FieldsOwner::Ty(ty), self.names.at_token(name));
                    Err(self.names.error(SemaError::NoMethod { of, at }))
                });
                if let Ok((def, instance)) = found {
                    return self.call_function(def, None, instance, args, node);
                }
                self.arguments_alone(args);
                return self.error_expr(node);
            }
            Ok((BeforeDot::Type(owner), written)) => Ok((owner, written)),
            Err(reported) => Err(reported),
        };
        if let Ok((Owner::Adt(owner), written)) = owner
            && self.names.program.defs[owner].kind == DefKind::Enum
            && self.names.enum_variants(owner).is_ok()
        {
            let symbol = self.names.symbol(name);
            let variant = self.names.program.variant_indices.get(&(owner, symbol));
            if let Some(&variant) = variant {
                return self.variant_value(owner, written, variant, args, node);
            }
        }
        // A method too, its `self` the first argument: the dot is short for this. A type's
        // own first, then a trait's.
        let called = owner.and_then(|(owner, written)| {
            let (of, owner_args, ty) = match owner {
                Owner::Adt(def) => {
                    let args = self.item_args(def, written, base)?;
                    let ty = self.names.intern(TyKind::Adt { def, args });
                    (FieldsOwner::Def(def), args, ty)
                }
                Owner::Builtin(ty) => (FieldsOwner::Ty(ty), Program::NO_ARGS, ty),
                Owner::Array | Owner::Ptr(_) => {
                    unreachable!("an array and a pointer are named before a dot with arguments")
                }
            };
            let symbol = self.names.symbol(name);
            let found = if self.names.program.methods.contains_key(&(owner, symbol)) {
                self.method_named(owner, of, name)
                    .and_then(|def| Ok((def, self.method_args(def, owner, owner_args, node)?)))
            } else {
                self.trait_method(ty, name, node).unwrap_or_else(|| {
                    let at = self.names.at_token(name);
                    Err(self.names.error(SemaError::NoMethod { of, at }))
                })
            };
            if found.is_err() {
                self.forget_args(owner_args);
            }
            found
        });
        if let Ok((def, instance)) = called {
            return self.call_function(def, None, instance, args, node);
        }
        self.arguments_alone(args);
        self.error_expr(node)
    }

    /// Checks the arguments of a call that nothing states the parameters of, each by itself.
    fn arguments_alone(&mut self, args: NodeList) {
        for nth in 0..args.len() {
            let arg = match self.names.node(self.names.nth(args, nth)) {
                Node::Labeled { value, .. } => value,
                _ => self.names.nth(args, nth),
            };
            // Nothing takes it, so a place is not held to how it is given.
            self.place(arg, Expect::Type(self.error));
        }
    }

    /// The struct or enum that stands before the dot of the callee `callee`, where a type
    /// does and no value, with the generic arguments written after it: a name that is no
    /// binding, or a member of a module. Anything else such a name stands for has no
    /// function to call, and is reported.
    fn type_before_dot(
        &mut self,
        base: NodeId,
        callee: NodeId,
    ) -> Option<Result<(BeforeDot, Written), Reported>> {
        if let Some(ty) = self.names.param_before_dot(base) {
            return Some(Ok((BeforeDot::Param(ty), None)));
        }
        let (named, written) = self.named_before_dot(base)?;
        Some(named.and_then(|named| {
            let builtin = match named {
                Named::Def(def) => {
                    return match self.names.program.defs[def].kind {
                        DefKind::Struct | DefKind::Enum => {
                            Ok((BeforeDot::Type(Owner::Adt(def)), written))
                        }
                        DefKind::Trait => Ok((BeforeDot::Trait(def), written)),
                        DefKind::Fn | DefKind::ExternFn => Err(self.names.unsupported(callee)),
                        DefKind::Closure => unreachable!("a closure has no name a program writes"),
                        // Reported where it is declared.
                        DefKind::Effect => Err(Reported(())),
                        DefKind::Comptime => {
                            unreachable!("a comptime binding before a dot is a value")
                        }
                        DefKind::AssocType => {
                            unreachable!("an associated type is named after its type")
                        }
                    };
                }
                Named::Builtin(Builtin::Number(NumberType::Int(ty))) if written.is_none() => {
                    TyKind::Int(ty)
                }
                Named::Builtin(Builtin::Number(NumberType::Float(ty))) if written.is_none() => {
                    TyKind::Float(ty)
                }
                Named::Builtin(Builtin::Bool) if written.is_none() => TyKind::Bool,
                Named::Variant { .. } => unreachable!("a variant is a value before a dot"),
                // The other types of the language take functions with the blocks of some
                // arguments of a type.
                Named::Module(_) | Named::Builtin(_) => {
                    return Err(self.names.unsupported(callee));
                }
            };
            Ok((
                BeforeDot::Type(Owner::Builtin(self.names.intern(builtin))),
                None,
            ))
        }))
    }

    /// The function of the type `owner`, `of` as an error names it, that is named at `name`,
    /// which the module being checked may call.
    fn method_named(
        &mut self,
        owner: Owner,
        of: FieldsOwner,
        name: TokenId,
    ) -> Result<DefId, Reported> {
        let symbol = self.names.symbol(name);
        let at = self.names.at_token(name);
        let Some(&def) = self.names.program.methods.get(&(owner, symbol)) else {
            return Err(self.names.error(SemaError::NoMethod { of, at }));
        };
        let Def {
            visibility, module, ..
        } = self.names.program.defs[def];
        if visibility == Visibility::Private && module != self.names.module() {
            let declared = self.names.program.def_location(def);
            return Err(self.names.error(SemaError::Private { at, declared }));
        }
        Ok(def)
    }

    /// `base.name(args)` where `base` is a value: a call of a method of its type, through
    /// every reference, which lends the value or takes it as the method's `self` says.
    fn method_call(&mut self, base: NodeId, name: TokenId, args: NodeList, node: NodeId) -> ExprId {
        let receiver = self.place(base, Expect::None);
        let mut ty = self.ty(receiver);
        while let TyKind::Ref { pointee, .. } = self.kind(ty) {
            ty = pointee;
        }
        if self.is_integer(ty)
            && let Some(op) = number::wrapping_op(self.names.token_text(name))
        {
            let value = self.through_references(receiver);
            return self.wrapping(op, value, ty, args, node);
        }
        let at = self.names.at_token(name);
        let (owner, of) = match self.kind(ty) {
            TyKind::Adt { def, args } => (Some((Owner::Adt(def), args)), FieldsOwner::Def(def)),
            TyKind::Bool | TyKind::Int(_) | TyKind::Float(_) => (
                Some((Owner::Builtin(ty), Program::NO_ARGS)),
                FieldsOwner::Ty(ty),
            ),
            TyKind::Array { elem, len } => {
                let args = [Arg::Ty(elem), Arg::Value(len)];
                let args = self.names.program.args.intern(&args);
                (Some((Owner::Array, args)), FieldsOwner::Ty(ty))
            }
            TyKind::Ptr {
                mutability,
                pointee,
            } => {
                let args = self.names.program.args.intern(&[Arg::Ty(pointee)]);
                (Some((Owner::Ptr(mutability), args)), FieldsOwner::Ty(ty))
            }
            _ => (None, FieldsOwner::Ty(ty)),
        };
        // A type's own method first, then a trait's.
        let symbol = self.names.symbol(name);
        let inherent =
            owner.filter(|&(owner, _)| self.names.program.methods.contains_key(&(owner, symbol)));
        let found = match inherent {
            _ if self.kind(ty) == TyKind::Error => Err(Reported(())),
            Some((owner, owner_args)) => self.method_named(owner, of, name).and_then(|def| {
                let instance = self.method_args(def, owner, owner_args, node)?;
                Ok((def, instance))
            }),
            None => self
                .trait_method(ty, name, node)
                .unwrap_or_else(|| Err(self.names.error(SemaError::NoMethod { of, at }))),
        };
        let method = found.and_then(|(def, instance)| {
            let signature = self.names.signature(def);
            let signature = match signature {
                Ok(signature) if signature.has_receiver => signature,
                Ok(_) => {
                    let declared = self.names.program.def_location(def);
                    self.names.error(SemaError::NoReceiver { at, declared });
                    self.forget_args(instance);
                    return Err(Reported(()));
                }
                Err(reported) => {
                    self.forget_args(instance);
                    return Err(reported);
                }
            };
            Ok((def, signature, instance))
        });
        let Ok((def, signature, instance)) = method else {
            self.arguments_alone(args);
            return self.error_expr(node);
        };
        let this = self.names.program.ty_lists[signature.params][0];
        let this = self.declared(this, instance);
        let receiver = match self.kind(this) {
            // A `&` is copied to the method; a `&mut` is lent on, as anything else is lent.
            TyKind::Ref {
                mutability: Mutability::Shared,
                ..
            } if self.ty(receiver) == this => receiver,
            TyKind::Ref { mutability, .. } => {
                let place = self.through_references(receiver);
                let borrow = match mutability {
                    Mutability::Shared => Borrow::Shared,
                    Mutability::Mutable => {
                        self.changeable(place, Change::Borrow);
                        Borrow::TwoPhase
                    }
                };
                self.push(Expr::Ref { borrow, place }, this, base)
            }
            _ => {
                let value = self.through_references(receiver);
                self.taken(value)
            }
        };
        self.call_function(def, Some(receiver), instance, args, node)
    }

    /// A call of the function `def`, with the generic arguments `instance`, and the
    /// arguments written, after `receiver` where it is a method called on one.
    fn call_function(
        &mut self,
        def: DefId,
        receiver: Option<ExprId>,
        instance: ArgsId,
        args: NodeList,
        node: NodeId,
    ) -> ExprId {
        let signature = self.names.signature(def);
        if self.names.program.is_destructor(def) {
            let at = self.names.at(node);
            self.names.error(SemaError::DestroyCalled { at });
        }
        if let Ok(Signature {
            safety: Safety::Unsafe,
            ..
        }) = signature
            && self.unsafe_depth == 0
        {
            let at = self.names.at(node);
            self.names.error(SemaError::UnsafeCall { at });
        }
        // A method's `self` is no argument that is written.
        let first = u32::from(receiver.is_some());
        let param_count = signature.map_or(args.len(), |signature| {
            index::from_usize(self.names.program.ty_lists[signature.params].len()) - first
        });
        let arity = signature.map_or(Arity::Fixed, |signature| signature.arity);
        let is_counted = match arity {
            Arity::Fixed => args.len() == param_count,
            Arity::Variadic => args.len() >= param_count,
        };
        if !is_counted {
            let at = self.names.at(node);
            self.names.error(match arity {
                Arity::Fixed => SemaError::ArgumentCount {
                    expected: param_count,
                    found: args.len(),
                    at,
                },
                Arity::Variadic => SemaError::ArgumentCountLeast {
                    least: param_count,
                    found: args.len(),
                    at,
                },
            });
        }
        // What is reported says why nothing states an argument.
        if signature.is_err() || !is_counted {
            self.forget_args(instance);
        }
        let mark = self.stack.len();
        self.stack.extend(receiver);
        for nth in 0..args.len() {
            let mut arg = self.names.nth(args, nth);
            let mut param = signature.ok().and_then(|signature| {
                let params = &self.names.program.ty_lists[signature.params];
                params.get(index::to_usize(nth + first)).copied()
            });
            if let Node::Labeled { value, .. } = self.names.node(arg) {
                let at = self.names.at(arg);
                self.names.error(SemaError::LabeledArgument { at });
                (arg, param) = (value, None);
            }
            let expect = match (param, arity) {
                (Some(param), _) => Expect::Type(self.declared(param, instance)),
                // Past `...` an argument states its own type, held to the few a variadic
                // function takes once every type is known.
                (None, Arity::Variadic) => Expect::None,
                (None, Arity::Fixed) => Expect::Type(self.error),
            };
            let arg = self.argument(arg, expect);
            self.stack.push(arg);
        }
        let args = self.take_list(mark);
        let ty = match signature {
            Ok(signature) => self.declared(signature.ret, instance),
            Err(Reported(())) => self.error,
        };
        self.oblige(def, instance, node);
        let call = Expr::Call {
            callee: def,
            generics: instance,
            args,
        };
        self.push(call, ty, node)
    }

    /// `Point(x: 1, y: 2)`: a value of the struct `def`, with the generic arguments
    /// `written`.
    fn struct_value(
        &mut self,
        def: DefId,
        written: Written,
        args: NodeList,
        node: NodeId,
    ) -> ExprId {
        let Ok(adt_args) = self.item_args(def, written, node) else {
            self.arguments_alone(args);
            return self.error_expr(node);
        };
        let of = FieldsOf::Struct {
            def,
            args: adt_args,
        };
        let (inits, is_known) = self.inits(of, args, node);
        let ty = if is_known {
            self.names.intern(TyKind::Adt {
                def,
                args: adt_args,
            })
        } else {
            self.forget_args(adt_args);
            self.error
        };
        self.push(Expr::Struct { inits }, ty, node)
    }

    /// `Shape.Circle(r: 1.0)`: a value of the variant at `variant` of the enum `def`, with
    /// the generic arguments `written`, which sets its every field as a struct's value does.
    fn variant_value(
        &mut self,
        def: DefId,
        written: Written,
        variant: u32,
        args: NodeList,
        node: NodeId,
    ) -> ExprId {
        if !self.has_fields(def, variant) {
            let at = self.names.at(node);
            let of = FieldsOwner::Variant { def, variant };
            self.names.error(SemaError::VariantForm { of, at });
            self.arguments_alone(args);
            return self.error_expr(node);
        }
        let Ok(adt_args) = self.item_args(def, written, node) else {
            self.arguments_alone(args);
            return self.error_expr(node);
        };
        let ty = self.names.intern(TyKind::Adt {
            def,
            args: adt_args,
        });
        let (inits, is_known) = self.inits(FieldsOf::Variant { ty, variant }, args, node);
        if !is_known {
            self.forget_args(adt_args);
            return self.push(Expr::Variant { variant, inits }, self.error, node);
        }
        self.push(Expr::Variant { variant, inits }, ty, node)
    }

    /// The `Init`s of a value of a struct or a variant, `of`, each field set once by name, and
    /// whether its fields are known.
    fn inits(&mut self, of: FieldsOf, args: NodeList, node: NodeId) -> (IdList<Expr>, bool) {
        if let Some(ty) = self.positional_field(of) {
            let Some(arg) = self.positional_arg(args, node) else {
                self.arguments_alone(args);
                return (IdList::default(), false);
            };
            let value = self.expr(arg, Expect::Type(ty));
            let init = self.push(Expr::Init { field: 0, value }, ty, arg);
            let mark = self.stack.len();
            self.stack.push(init);
            return (self.take_list(mark), true);
        }
        let field_count = self.fields_len(of);
        let set_mark = self.set_fields.len();
        self.set_fields
            .resize(set_mark + index::to_usize(field_count.unwrap_or(0)), false);
        let mark = self.stack.len();
        // Whether every value says which field it is, so the fields left out are known.
        let mut is_labeled = true;
        for nth in 0..args.len() {
            let arg = self.names.nth(args, nth);
            let Node::Labeled { name, value } = self.names.node(arg) else {
                let at = self.names.at(arg);
                self.names.error(SemaError::UnlabeledField { at });
                self.expr(arg, Expect::Type(self.error));
                is_labeled = false;
                continue;
            };
            let Ok(field) = self.field_position(of, name) else {
                self.expr(value, Expect::Type(self.error));
                continue;
            };
            let ty = self.field_visible_ty(of, field, name).unwrap_or(self.error);
            let value = self.expr(value, Expect::Type(ty));
            if mem::replace(
                &mut self.set_fields[set_mark + index::to_usize(field)],
                true,
            ) {
                let at = self.names.at_token(name);
                self.names.error(SemaError::SetTwice { at });
                continue;
            }
            let init = self.push(Expr::Init { field, value }, ty, arg);
            self.stack.push(init);
        }
        if let Some(field_count) = field_count
            && is_labeled
        {
            for field in 0..field_count {
                if !self.set_fields[set_mark + index::to_usize(field)] {
                    let name = self.field_symbol(of, field);
                    let at = self.names.at(node);
                    self.names.error(SemaError::MissingField { name, at });
                }
            }
        }
        self.set_fields.truncate(set_mark);
        (self.take_list(mark), field_count.is_some())
    }

    /// Reports the arguments of a call of `.drop()` or `.move()`, which takes none.
    fn no_arguments(&mut self, args: NodeList, node: NodeId) {
        if !args.is_empty() {
            let at = self.names.at(node);
            self.names.error(SemaError::ArgumentCount {
                expected: 0,
                found: args.len(),
                at,
            });
        }
    }

    /// `value.drop()`: a place ends whatever its type, and a value in no place as it is. A
    /// must-close value ends by being closed alone.
    fn drop(&mut self, value: NodeId, args: NodeList, node: NodeId) -> ExprId {
        self.no_arguments(args, node);
        let value = self.place(value, Expect::None);
        let ty = self.ty(value);
        if self.names.program.is_must_close(ty) {
            let at = self.names.at(node);
            self.names.error(SemaError::DropMustClose { ty, at });
        }
        let value = match self.reach(value) {
            Some(reach) => self.ended(value, reach),
            None => value,
        };
        self.push(Expr::Drop(value), self.unit, node)
    }

    /// `place.move()`: the place ends whatever its type, and a value in no place is given
    /// away as it is, with no `.move()`.
    fn move_(&mut self, base: NodeId, args: NodeList, node: NodeId) -> ExprId {
        self.no_arguments(args, node);
        let place = self.place(base, Expect::None);
        if self.ty(place) == self.error {
            return self.error_expr(node);
        }
        let Some(reach) = self.reach(place) else {
            let at = self.names.at(base);
            self.names.error(SemaError::MoveOfValue { at });
            return self.error_expr(node);
        };
        self.ended(place, reach)
    }

    /// A place that `.move()` or `.drop()` ends, moved out of: one behind a reference is
    /// not the body's to end.
    fn ended(&mut self, place: ExprId, reach: Reach) -> ExprId {
        let (ty, node) = (self.ty(place), self.node(place));
        match reach {
            Reach::Owned => self.push(Expr::Move(place), ty, node),
            Reach::Borrowed(_) | Reach::Indexed | Reach::Captured(..) => {
                let at = self.names.at(node);
                self.names.error(match reach {
                    Reach::Indexed => SemaError::EndOfIndex { at },
                    Reach::Captured(binding, why) => self.out_of_capture(binding, why, at),
                    Reach::Borrowed(through) => SemaError::EndBehindReference { through, at },
                    Reach::Owned => unreachable!("matched above"),
                });
                self.tys[place] = self.error;
                place
            }
        }
    }
}
