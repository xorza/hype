use alloc::string::String;
use alloc::vec::Vec;
use core::mem;

use hype_collections::{IdList, ListPool, SideTable, Table, index};
use hype_syntax::{
    BinaryOp, Mutability, Node, NodeId, NodeList, NumberLiteral, NumberType, Safety, Signedness,
    TokenId, TokenKind, UnaryOp, Visibility,
};

use crate::borrowck::Borrowck;
use crate::check::infer::InferTable;
use crate::check::operator::Operator;
use crate::hir::{Binding, BindingId, Borrow, Expr, ExprId, Hir, LogicOp};
use crate::mir::dataflow::{Dataflow, MovedUse};
use crate::mir::elaborate::Elaborator;
use crate::mir::lower::Lowerer;
use crate::mir::move_paths::MovePaths;
use crate::program::builtin::Builtin;
use crate::program::def::{Def, DefId, DefKind};
use crate::program::error::{Expected, SemaError};
use crate::program::manifest::UnsafeCode;
use crate::program::module::ModuleId;
use crate::program::package::Symbol;
use crate::program::reported::Reported;
use crate::program::ty::{LiteralKind, TyId, TyKind};
use crate::resolve::{Named, Resolver};
use crate::value::Value;
use crate::value::bin_op::{BinOp, Operands};
use crate::value::un_op::UnOp;

mod infer;
mod operator;

/// Checks the body of each function: builds its [`Hir`], from one with no error its `Mir`,
/// and holds that to what it moves. One body at a time: the tables below are the body's, and
/// start over with the next.
pub(crate) struct Checker<'p> {
    names: Resolver<'p>,
    /// Where each body is written as text once it is checked, for a test.
    hir_dump: Option<&'p mut String>,
    exprs: Table<Expr>,
    tys: SideTable<Expr, TyId>,
    /// Where each expression is written, in the tree of the function's file.
    nodes: SideTable<Expr, NodeId>,
    lists: ListPool<Expr>,
    bindings: Table<Binding>,
    /// Where each binding's name is written, by the binding's index.
    binding_tokens: Vec<TokenId>,
    /// The binding each name stands for at the place being checked, by the name's index.
    visible: Vec<Option<BindingId>>,
    /// What each declaration of an open block stood for before, to put back at the block's
    /// end.
    hidden: Vec<(Symbol, Option<BindingId>)>,
    infer: InferTable,
    /// The number literals of the statement being checked.
    literals: Vec<Literal>,
    /// The operands of `-` in the statement being checked whose type is not stated yet.
    negations: Vec<ExprId>,
    /// One per loop around the place being checked: whether a `break` leaves it.
    loops: Vec<bool>,
    /// How many `unsafe` blocks are around the place being checked.
    unsafe_depth: u32,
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
    /// What the borrows of a body break.
    borrow_errors: Vec<SemaError>,
    unit: TyId,
    bool: TyId,
    never: TyId,
    /// `&Str`, a string literal's.
    text_ref: TyId,
    error: TyId,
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

    /// What an operand takes from the place of an operator whose result has the operand's
    /// type.
    const fn operand(self) -> Self {
        match self.ty() {
            Some(ty) => Self::Type(ty),
            None => Self::None,
        }
    }
}

/// How a place an expression names is reached.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Reach {
    /// A binding, or a part of one: the body's own to give away.
    Owned,
    /// Through a reference: what is not copied stays where it is.
    Borrowed,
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

/// How long the lists of a statement were when it began.
#[derive(Debug, Clone, Copy)]
struct Marks {
    literals: usize,
    negations: usize,
}

impl<'p> Checker<'p> {
    pub(crate) fn new(mut names: Resolver<'p>, hir_dump: Option<&'p mut String>) -> Self {
        let unit = names.intern(TyKind::Unit);
        let bool = names.intern(TyKind::Bool);
        let never = names.intern(TyKind::Never);
        let text = names.intern(TyKind::Str);
        let text_ref = names.reference(Mutability::Shared, text);
        let error = names.intern(TyKind::Error);
        Self {
            names,
            hir_dump,
            exprs: Table::new(),
            tys: SideTable::new(),
            nodes: SideTable::new(),
            lists: ListPool::new(),
            bindings: Table::new(),
            binding_tokens: Vec::new(),
            visible: Vec::new(),
            hidden: Vec::new(),
            infer: InferTable::default(),
            literals: Vec::new(),
            negations: Vec::new(),
            loops: Vec::new(),
            unsafe_depth: 0,
            ret: unit,
            stack: Vec::new(),
            set_fields: Vec::new(),
            text: String::new(),
            moved_uses: Vec::new(),
            borrow_errors: Vec::new(),
            unit,
            bool,
            never,
            text_ref,
            error,
        }
    }

    /// Checks every function of the program.
    pub(crate) fn run(mut self) {
        for def in self.names.program.defs.ids() {
            if matches!(
                self.names.program.defs[def].kind,
                DefKind::Fn | DefKind::ExternFn
            ) {
                self.function(def);
            }
        }
    }

    fn function(&mut self, def: DefId) {
        let Def { kind, node, .. } = self.names.program.defs[def];
        self.names.enter_function(def);
        // What is reported from here on is wrong with this function.
        let error_count = self.names.program.errors.len();
        let Node::Fn {
            safety,
            name,
            params,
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
        match (kind, body) {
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
        if kind == DefKind::ExternFn && self.is_unsafe_refused() {
            let at = self.names.at_token(name);
            self.names.error(SemaError::UnsafeRefused { at });
        }
        let Ok(signature) = self.names.signature(def) else {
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
            // What the body's value holds is the last statement there is.
            self.settle(Marks {
                literals: 0,
                negations: 0,
            });
            // Every literal has its type by now, so no type is a variable past this.
            for expr in self.exprs.ids() {
                self.tys[expr] = self.resolved(self.tys[expr]);
                debug_assert!(!matches!(self.kind(self.tys[expr]), TyKind::Infer(_)));
            }
            for binding in self.bindings.ids() {
                self.bindings[binding].ty = self.resolved(self.bindings[binding].ty);
            }
            let hir = Hir {
                exprs: mem::take(&mut self.exprs),
                tys: mem::take(&mut self.tys),
                nodes: mem::take(&mut self.nodes),
                lists: mem::take(&mut self.lists),
                bindings: mem::take(&mut self.bindings),
                param_count: params.len(),
                root,
            };
            // Only a body with nothing wrong goes on: one with an error says less than was
            // written.
            let program = &*self.names.program;
            if program.errors.len() == error_count && hir.is_whole(program, signature.ret) {
                let program = &mut *self.names.program;
                if let Some(out) = self.hir_dump.as_deref_mut() {
                    hir.dump(program, def, signature.ret, out);
                }
                let lowered = Lowerer::run(program, &hir, signature.ret);
                // A body that neither moves nor ends a value has nothing to hold it to.
                let flow =
                    MovePaths::has_ends(&lowered.mir).then(|| Dataflow::run(program, &lowered.mir));
                if let Some(flow) = &flow {
                    flow.uses_after_moves(&lowered, &mut self.moved_uses);
                }
                // Borrows are checked on the body as lowered, as rustc checks them before it
                // elaborates drops: what elaboration decides is drops alone, which no borrow
                // reads while no type has a destructor.
                let file = program.def_file(def);
                Borrowck::run(program, &lowered, signature, file, &mut self.borrow_errors);
                // A body with something wrong is not run.
                if self.moved_uses.is_empty() && self.borrow_errors.is_empty() {
                    let mir = match &flow {
                        Some(flow) => Elaborator::run(program, lowered.mir, flow),
                        None => lowered.mir,
                    };
                    program.mirs.insert(def, mir);
                }
                for MovedUse { used, moved } in self.moved_uses.drain(..) {
                    let (at, moved) = (self.names.at(used), self.names.at(moved));
                    self.names.error(SemaError::UseAfterMove { at, moved });
                }
                self.names.program.errors.append(&mut self.borrow_errors);
            }
        }
        self.leave(0);
        self.bindings = Table::new();
        self.binding_tokens.clear();
        self.infer.clear();
        debug_assert!(self.literals.is_empty());
        debug_assert!(self.negations.is_empty());
        debug_assert!(self.loops.is_empty());
        debug_assert!(self.stack.is_empty());
        debug_assert!(self.set_fields.is_empty());
        debug_assert_eq!(self.unsafe_depth, 0);
    }

    /// Whether an `extern` function takes a value of the type, called as C calls a function:
    /// with what a register holds. A type that is an error passes, as its error is reported.
    fn is_passed_in_a_register(&self, ty: TyId) -> bool {
        match self.kind(ty) {
            TyKind::Bool | TyKind::Int(_) | TyKind::Float(_) | TyKind::Error => true,
            TyKind::Unit
            | TyKind::Never
            | TyKind::Str
            | TyKind::Adt { .. }
            | TyKind::Ref { .. } => false,
            TyKind::Infer(_) => unreachable!("a signature states its types"),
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

    /// The type `ty` stands for now, what it refers to with it.
    fn resolved(&mut self, ty: TyId) -> TyId {
        let ty = self.infer.resolve(&self.names.program.types, ty);
        let TyKind::Ref {
            mutability,
            pointee,
        } = self.kind(ty)
        else {
            return ty;
        };
        let inner = self.resolved(pointee);
        if inner == pointee {
            ty
        } else {
            self.names.reference(mutability, inner)
        }
    }

    /// The type of an expression, as far as it is known now.
    fn ty(&mut self, expr: ExprId) -> TyId {
        self.resolved(self.tys[expr])
    }

    fn kind(&self, ty: TyId) -> TyKind {
        self.names.program.types[ty]
    }

    fn binding_named(&self, name: Symbol) -> Option<BindingId> {
        *self.visible.get(index::to_usize(name.index()))?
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
        if self.names.declarable(token).is_err() {
            return binding;
        }
        let slot = index::to_usize(name.index());
        if slot >= self.visible.len() {
            self.visible.resize(slot + 1, None);
        }
        self.hidden
            .push((name, self.visible[slot].replace(binding)));
        binding
    }

    /// Ends the blocks opened since `hidden` was `mark` long.
    fn leave(&mut self, mark: usize) {
        while self.hidden.len() > mark {
            let (name, before) = self.hidden.pop().expect("longer than the mark");
            self.visible[index::to_usize(name.index())] = before;
        }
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
    fn reach(&self, mut expr: ExprId) -> Option<Reach> {
        let mut is_field = false;
        loop {
            match self.exprs[expr] {
                Expr::Binding(_) => return Some(Reach::Owned),
                Expr::Deref(_) => return Some(Reach::Borrowed),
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
        if self.names.program.is_copy(ty) {
            return expr;
        }
        let at = self.names.at(node);
        let error = match (reach, expect) {
            (Reach::Borrowed, _) => SemaError::MoveOutOfReference { at },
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
        match self.reach(expr) {
            Some(Reach::Owned) if !self.names.program.is_copy(ty) => {
                self.push(Expr::Move(expr), ty, node)
            }
            Some(Reach::Borrowed) if !self.names.program.is_copy(ty) => {
                let at = self.names.at(node);
                self.names.error(SemaError::MoveOutOfReference { at });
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
                if self.fits(found, expected) {
                    return expr;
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
                _ => SemaError::UnusedResult {
                    at: self.names.at(at),
                },
            },
        };
        self.names.error(error);
        self.tys[expr] = self.error;
        expr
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

    /// Whether two types, both resolved, are one: what a reference refers to is of exactly
    /// the type it states, where a value of `Never` is taken as any. A literal's type that
    /// is not stated yet becomes the other.
    fn is_same(&mut self, found: TyId, expected: TyId) -> bool {
        if found == expected {
            return true;
        }
        let takes = |var: LiteralKind, ty: TyKind| match (var, ty) {
            (LiteralKind::Int, TyKind::Int(_)) | (LiteralKind::Float, TyKind::Float(_)) => true,
            (_, TyKind::Infer(other)) => other.kind == var,
            _ => false,
        };
        match (self.kind(found), self.kind(expected)) {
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
            _ => false,
        }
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
            Node::Name => self.name(node),
            Node::Block { statements } => self.block(statements, node, expect),
            Node::Unsafe { body } => self.unsafe_block(body, node, expect),
            Node::If {
                condition,
                then,
                otherwise,
            } => self.if_else(condition, then, otherwise, node, expect),
            Node::While { condition, body } => {
                let cond = self.expr(condition, Expect::Type(self.bool));
                let (body, _) = self.loop_body(body);
                self.push(Expr::While { cond, body }, self.unit, node)
            }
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
            Node::Field { base, name } => self.field(base, name, node),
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
                    LiteralKind::Float
                } else {
                    LiteralKind::Int
                };
                let stated = expect.ty().map(|ty| self.resolved(ty));
                match (kind, stated.map(|ty| (ty, self.kind(ty)))) {
                    (LiteralKind::Int, Some((ty, TyKind::Int(_))))
                    | (LiteralKind::Float, Some((ty, TyKind::Float(_)))) => ty,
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
    }

    fn name(&mut self, node: NodeId) -> ExprId {
        let token = self.names.first_token(node);
        let name = self.names.symbol(token);
        if let Some(binding) = self.binding_named(name) {
            return self.push(Expr::Binding(binding), self.bindings[binding].ty, node);
        }
        match self.names.name(token) {
            Ok(named) => self.named_value(named, node),
            Err(Reported(())) => self.error_expr(node),
        }
    }

    /// A name that is no binding, written at `node` where a value is.
    fn named_value(&mut self, named: Named, node: NodeId) -> ExprId {
        match named {
            Named::Def(def) => match self.names.program.defs[def].kind {
                // A function is a value from the batch that brings closures.
                DefKind::Fn | DefKind::ExternFn => return self.unsupported(node),
                DefKind::Struct => {}
                // Reported where it is declared.
                DefKind::Enum | DefKind::Trait | DefKind::Effect | DefKind::Comptime => {
                    return self.error_expr(node);
                }
            },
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
        if self.binding_named(name).is_some() {
            return None;
        }
        self.names.imported_module(name)
    }

    fn block(&mut self, statements: NodeList, node: NodeId, expect: Expect) -> ExprId {
        let scope = self.hidden.len();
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
        self.leave(scope);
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
            Node::ComptimeLet { .. } | Node::Defer { .. } => self.unsupported(node),
            _ => self.expr(node, Expect::Discard),
        };
        self.settle(marks);
        statement
    }

    fn let_(&mut self, pattern: NodeId, ty: Option<NodeId>, value: NodeId, node: NodeId) -> ExprId {
        let stated = ty.map(|ty| self.names.ty(ty, Visibility::Private));
        let value = self.expr(value, stated.map_or(Expect::None, Expect::Type));
        let ty = stated.unwrap_or(self.tys[value]);
        let (name, mutability) = match self.names.node(pattern) {
            Node::Name => (self.names.first_token(pattern), Mutability::Shared),
            Node::MutBind { name } => (name, Mutability::Mutable),
            _ => return self.unsupported(pattern),
        };
        let binding = self.declare(name, ty, mutability);
        self.push(Expr::Let { binding, value }, self.unit, node)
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
        let then_ty = self.ty(then);
        let is_typed = !matches!(self.kind(then_ty), TyKind::Never | TyKind::Error);
        // With nothing stated, the first branch that has a type states it.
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
        let expr = Expr::If {
            cond,
            then,
            otherwise: Some(otherwise),
        };
        self.push(expr, ty, node)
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
        if let Some(has_break) = self.loops.last_mut() {
            *has_break |= jump == Expr::Break;
        } else {
            let at = self.names.at(node);
            self.names.error(SemaError::OutsideLoop { at });
        }
        self.push(jump, self.never, node)
    }

    fn return_(&mut self, value: Option<NodeId>, node: NodeId) -> ExprId {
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
        let value = self.place(operand, expect.operand());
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
            (UnOp::Not, TyKind::Infer(var)) => var.kind == LiteralKind::Int,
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
                    TyKind::Ref { pointee, .. } => Expect::Type(pointee),
                    // What is reported states nothing, and takes everything.
                    TyKind::Error => Expect::Type(ty),
                    _ => Expect::None,
                }
            }
            None => Expect::None,
        };
        let place = self.place(operand, hint);
        if mutability == Mutability::Mutable {
            self.changeable(place, Change::Borrow);
        }
        let pointee = self.ty(place);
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
                    expect.operand()
                };
                // An operator reads its operands where they stand: none takes a value that is
                // not copied yet.
                let left = self.place(lhs, hint);
                let left_ty = self.ty(left);
                // The operand beside it states a literal's type.
                let beside = match self.kind(left_ty) {
                    TyKind::Never => hint,
                    _ => Expect::Type(left_ty),
                };
                let right = self.place(rhs, beside);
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
            Operator::Range => self.unsupported(node),
        }
    }

    /// The operands' type where the operator takes it, and the error type where it is
    /// reported for not being taken.
    fn operand(&mut self, op: BinOp, ty: TyId, operand: NodeId) -> TyId {
        let is_taken = match (op.operands(), self.kind(ty)) {
            (_, TyKind::Never | TyKind::Error | TyKind::Int(_))
            | (Operands::Numbers | Operands::Equal, TyKind::Float(_) | TyKind::Infer(_))
            | (Operands::Equal, TyKind::Bool) => true,
            (Operands::Integers, TyKind::Infer(var)) => var.kind == LiteralKind::Int,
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
        self.changeable(place, Change::Assign);
        let mut ty = self.ty(place);
        if let Some(op) = op {
            ty = self.operand(op, ty, lhs);
        }
        let value = self.expr(rhs, Expect::Type(ty));
        self.push(Expr::Assign { op, place, value }, self.unit, node)
    }

    /// Reports what is changed where it cannot be: a binding that is not `mut` or a field
    /// of one, what a `&` leads to, and, assigned to, what is no place.
    fn changeable(&mut self, place: ExprId, change: Change) {
        let at = self.names.at(self.node(place));
        let mut expr = place;
        // Past a `&mut` only that reference is read, so what holds it needs no `mut` and is
        // no place: no `&` may stand on the way to it still.
        let mut is_through_mut = false;
        let binding = loop {
            match self.exprs[expr] {
                Expr::Field { base, .. } => expr = base,
                Expr::Deref(reference) => {
                    let ty = self.ty(reference);
                    match self.kind(ty) {
                        TyKind::Ref {
                            mutability: Mutability::Mutable,
                            ..
                        } => (is_through_mut, expr) = (true, reference),
                        TyKind::Ref {
                            mutability: Mutability::Shared,
                            ..
                        } => {
                            self.names.error(SemaError::BehindShared { at });
                            return;
                        }
                        other => unreachable!("a {other:?} is read through"),
                    }
                }
                Expr::Binding(binding) if !is_through_mut => break binding,
                Expr::Binding(_) | Expr::Error => return,
                _ => {
                    if change == Change::Assign && !is_through_mut {
                        self.names.error(SemaError::NotAPlace { at });
                    }
                    return;
                }
            }
        };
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

    fn field(&mut self, base: NodeId, name: TokenId, node: NodeId) -> ExprId {
        if let Some(module) = self.module_before_dot(base) {
            return match self.names.member(module, name) {
                Ok(def) => self.named_value(Named::Def(def), node),
                Err(Reported(())) => self.error_expr(node),
            };
        }
        if self.names.token_text(name) == "move" {
            return self.unsupported(node);
        }
        let base = self.place(base, Expect::None);
        let base = self.through_references(base);
        let ty = self.ty(base);
        let field = match self.kind(ty) {
            TyKind::Adt { def } => self
                .field_index(def, name)
                .and_then(|field| Ok((field, self.field_ty(def, field, name)?))),
            TyKind::Error => Err(Reported(())),
            _ => {
                let at = self.names.at_token(name);
                Err(self.names.error(SemaError::NoField { ty, at }))
            }
        };
        match field {
            Ok((field, ty)) => self.push(Expr::Field { base, field }, ty, node),
            Err(Reported(())) => self.error_expr(node),
        }
    }

    /// The position in a struct of the field named at `name`.
    fn field_index(&mut self, owner: DefId, name: TokenId) -> Result<u32, Reported> {
        self.names.struct_fields(owner)?;
        let symbol = self.names.symbol(name);
        if let Some(&field) = self.names.program.field_indices.get(&(owner, symbol)) {
            return Ok(field);
        }
        let ty = self.names.intern(TyKind::Adt { def: owner });
        let at = self.names.at_token(name);
        Err(self.names.error(SemaError::NoField { ty, at }))
    }

    /// The type of a struct's field, which the module being checked may name, at `name`.
    fn field_ty(&mut self, owner: DefId, field: u32, name: TokenId) -> Result<TyId, Reported> {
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
        Ok(field.ty)
    }

    fn call(&mut self, callee: NodeId, args: NodeList, node: NodeId) -> ExprId {
        let named = match self.names.node(callee) {
            Node::Field { base, name } => {
                if let Some(module) = self.module_before_dot(base) {
                    self.names.member(module, name).map(Named::Def)
                } else if self.names.token_text(name) == "drop" {
                    return self.drop(base, args, node);
                } else if self.names.token_text(name) == "move" {
                    return self.move_(base, args, node);
                } else if let Some(owner) = self.type_before_dot(base, callee) {
                    // A method too, its `self` the first argument: the dot is short for this.
                    owner
                        .and_then(|owner| self.method_named(owner, name))
                        .map(Named::Def)
                } else {
                    return self.method_call(base, name, args, node);
                }
            }
            Node::Name => {
                let token = self.names.first_token(callee);
                let name = self.names.symbol(token);
                if self.binding_named(name).is_some() {
                    self.expected(Expected::Function, callee);
                    Err(Reported(()))
                } else {
                    self.names.name(token)
                }
            }
            _ => Err(self.names.unsupported(callee)),
        };
        match named {
            Ok(Named::Def(def)) => match self.names.program.defs[def].kind {
                DefKind::Fn | DefKind::ExternFn => {
                    return self.call_function(def, None, args, node);
                }
                DefKind::Struct => return self.struct_value(def, args, node),
                // Reported where it is declared.
                DefKind::Enum | DefKind::Trait | DefKind::Effect | DefKind::Comptime => {}
            },
            Ok(Named::Builtin(Builtin::Unchecked)) => {
                self.names.unsupported(callee);
            }
            Ok(Named::Module(_) | Named::Builtin(_)) => self.expected(Expected::Function, callee),
            Err(Reported(())) => {}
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

    /// The struct that stands before the dot of the callee `callee`, where a type does and
    /// no value: a name that is no binding, or a member of a module. Anything else such a
    /// name stands for has no function to call, and is reported.
    fn type_before_dot(&mut self, base: NodeId, callee: NodeId) -> Option<Result<DefId, Reported>> {
        let named = match self.names.node(base) {
            Node::Name => {
                let token = self.names.first_token(base);
                let name = self.names.symbol(token);
                if self.binding_named(name).is_some() {
                    return None;
                }
                self.names.name(token)
            }
            Node::Field { base, name } => {
                let module = self.module_before_dot(base)?;
                self.names.member(module, name).map(Named::Def)
            }
            _ => return None,
        };
        Some(named.and_then(|named| match named {
            Named::Def(def) => match self.names.program.defs[def].kind {
                DefKind::Struct => Ok(def),
                DefKind::Fn | DefKind::ExternFn => Err(self.names.unsupported(callee)),
                // Reported where it is declared.
                DefKind::Enum | DefKind::Trait | DefKind::Effect | DefKind::Comptime => {
                    Err(Reported(()))
                }
            },
            // The language's types get their functions from the library.
            Named::Module(_) | Named::Builtin(_) => Err(self.names.unsupported(callee)),
        }))
    }

    /// The function of the struct `owner` that is named at `name`, which the module being
    /// checked may call.
    fn method_named(&mut self, owner: DefId, name: TokenId) -> Result<DefId, Reported> {
        let symbol = self.names.symbol(name);
        let at = self.names.at_token(name);
        let Some(&def) = self.names.program.methods.get(&(owner, symbol)) else {
            let ty = self.names.intern(TyKind::Adt { def: owner });
            return Err(self.names.error(SemaError::NoMethod { ty, at }));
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
        let at = self.names.at_token(name);
        let method = match self.kind(ty) {
            TyKind::Adt { def } => self.method_named(def, name),
            TyKind::Error => Err(Reported(())),
            _ => Err(self.names.error(SemaError::NoMethod { ty, at })),
        };
        let method = method.and_then(|def| {
            let signature = self.names.signature(def)?;
            if signature.has_receiver {
                return Ok((def, signature));
            }
            let declared = self.names.program.def_location(def);
            Err(self.names.error(SemaError::NoReceiver { at, declared }))
        });
        let Ok((def, signature)) = method else {
            self.arguments_alone(args);
            return self.error_expr(node);
        };
        let this = self.names.program.ty_lists[signature.params][0];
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
        self.call_function(def, Some(receiver), args, node)
    }

    /// A call of the function `def` with the arguments written, after `receiver` where it
    /// is a method called on one.
    fn call_function(
        &mut self,
        def: DefId,
        receiver: Option<ExprId>,
        args: NodeList,
        node: NodeId,
    ) -> ExprId {
        if self.names.program.defs[def].kind == DefKind::ExternFn && self.unsafe_depth == 0 {
            let at = self.names.at(node);
            self.names.error(SemaError::UnsafeCall { at });
        }
        let signature = self.names.signature(def);
        // A method's `self` is no argument that is written.
        let first = u32::from(receiver.is_some());
        let param_count = signature.map_or(args.len(), |signature| {
            index::from_usize(self.names.program.ty_lists[signature.params].len()) - first
        });
        if args.len() != param_count {
            let at = self.names.at(node);
            self.names.error(SemaError::ArgumentCount {
                expected: param_count,
                found: args.len(),
                at,
            });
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
            let arg = self.argument(arg, Expect::Type(param.unwrap_or(self.error)));
            self.stack.push(arg);
        }
        let args = self.take_list(mark);
        let ty = signature.map_or(self.error, |signature| signature.ret);
        self.push(Expr::Call { callee: def, args }, ty, node)
    }

    fn struct_value(&mut self, def: DefId, args: NodeList, node: NodeId) -> ExprId {
        let fields = self.names.struct_fields(def);
        let field_count = fields.as_ref().map_or(0, ExactSizeIterator::len);
        let set_mark = self.set_fields.len();
        self.set_fields.resize(set_mark + field_count, false);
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
            let Ok(field) = self.field_index(def, name) else {
                self.expr(value, Expect::Type(self.error));
                continue;
            };
            let ty = self.field_ty(def, field, name).unwrap_or(self.error);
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
        if let Ok(fields) = &fields
            && is_labeled
        {
            for (nth, field) in fields.clone().enumerate() {
                if !self.set_fields[set_mark + nth] {
                    let name = self.names.program.fields[index::to_usize(field)].name;
                    let at = self.names.at(node);
                    self.names.error(SemaError::MissingField { name, at });
                }
            }
        }
        self.set_fields.truncate(set_mark);
        let inits = self.take_list(mark);
        let ty = match fields {
            Ok(_) => self.names.intern(TyKind::Adt { def }),
            Err(Reported(())) => self.error,
        };
        self.push(Expr::Struct { inits }, ty, node)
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

    /// `value.drop()`: a place ends whatever its type, and a value in no place as it is.
    fn drop(&mut self, value: NodeId, args: NodeList, node: NodeId) -> ExprId {
        self.no_arguments(args, node);
        let value = self.place(value, Expect::None);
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
            Reach::Borrowed => {
                let at = self.names.at(node);
                self.names.error(SemaError::EndBehindReference { at });
                self.tys[place] = self.error;
                place
            }
        }
    }
}
