use alloc::string::String;
use alloc::vec::Vec;
use core::fmt::{self, Write};
use core::ops::Range;

use collections::{Id, IdList, ListPool, SideTable, Table, index};
use syntax::{Mutability, NodeId, RangeLimits};

use crate::program::Program;
use crate::program::comptime_value::GlobalId;
use crate::program::def::DefId;
use crate::program::package::Symbol;
use crate::program::result_source::ResultSource;
use crate::program::ty::{ArgsId, PositionsId, TyId, TyKind};
use crate::value::ValueId;
use crate::value::bin_op::BinOp;
use crate::value::conversion::{Conversion, ConvertTy};
use crate::value::un_op::UnOp;

pub(crate) type ExprId = Id<Expr>;
pub(crate) type BindingId = Id<Binding>;
pub(crate) type PatId = Id<Pat>;

/// One function's body, with the type of everything in it. It lives from the check of the
/// body to its lowering.
#[derive(Debug)]
pub(crate) struct Hir {
    pub(crate) exprs: Table<Expr>,
    pub(crate) tys: SideTable<Expr, TyId>,
    /// Where each expression is written, in the tree of the function's file.
    pub(crate) nodes: SideTable<Expr, NodeId>,
    pub(crate) lists: ListPool<Expr>,
    /// The parameters first, in their order.
    pub(crate) bindings: Table<Binding>,
    pub(crate) pats: Table<Pat>,
    /// The type of the value each pattern matches.
    pub(crate) pat_tys: SideTable<Pat, TyId>,
    /// Where each pattern is written, in the tree of the function's file.
    pub(crate) pat_nodes: SideTable<Pat, NodeId>,
    pub(crate) pat_lists: ListPool<Pat>,
    pub(crate) param_count: u32,
    /// The body's block.
    pub(crate) root: ExprId,
    /// Each closure written in the body, in the order written.
    pub(crate) closures: Vec<ClosureBody>,
    /// What each closure captures, each one's a run in the order of its fields.
    pub(crate) captures: Vec<Capture>,
}

/// A closure's own body, whose expressions and bindings are among its function's.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct ClosureBody {
    pub(crate) def: DefId,
    /// Its own type, a struct of what it captures.
    pub(crate) ty: TyId,
    /// Its value.
    pub(crate) root: ExprId,
    /// The bindings of its parameters, in their order.
    pub(crate) params: Range<u32>,
    /// Its run of the body's `captures`.
    pub(crate) captures: Range<u32>,
    pub(crate) env: Env,
    pub(crate) ret: TyId,
    /// The parameters of its own that its `fn` type says `ret` depends on.
    pub(crate) result_from: Id<[ResultSource]>,
    /// The regions of `ret` that its `fn` type says are given.
    pub(crate) given: PositionsId,
}

/// How a closure's function is given its captures, as the closure is taken: `&fn`,
/// `&mut fn` or `fn`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Env {
    Shared,
    Mutable,
    /// By value: the closure is called once, and its function owns it.
    Owned,
}

/// A binding of the function a closure is written in, which the closure uses.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Capture {
    pub(crate) binding: BindingId,
    pub(crate) by: CaptureBy,
    /// Where the closure first names it.
    pub(crate) node: NodeId,
    /// What its field of the captures is named: the binding's own name, and for an effect
    /// its path, which no binding has.
    pub(crate) name: Symbol,
}

/// How a closure holds a binding it captures.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum CaptureBy {
    /// A `&` to it: the closure reads it.
    Ref,
    /// A `&mut` to it: the closure changes it, or what a `&mut` in it refers to.
    Mut,
    /// Its value, moved into the closure: `move`.
    Value,
}

/// How a reference lends its place.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Borrow {
    /// `&`: the place is read, and not changed, while the reference is used.
    Shared,
    /// `&mut`: nothing but the reference reaches the place while it is used.
    Mutable,
    /// A `&mut` lent to a call, a method's `self` or a `&mut` passed on, in two phases: as a
    /// `&` until the call, so its other arguments still read the place, and as a `&mut` from
    /// the call on, as rustc lends one
    /// ([two-phase borrows](https://rustc-dev-guide.rust-lang.org/borrow-check/two-phase-borrows.html)).
    TwoPhase,
}

impl From<Mutability> for Borrow {
    fn from(mutability: Mutability) -> Self {
        match mutability {
            Mutability::Shared => Self::Shared,
            Mutability::Mutable => Self::Mutable,
        }
    }
}

/// A name a body declares: a parameter, a `let` or a `mut`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Binding {
    pub(crate) name: Symbol,
    pub(crate) ty: TyId,
    pub(crate) mutability: Mutability,
    pub(crate) role: Role,
}

/// What a binding is to its body.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Role {
    /// A name the source declares.
    Named,
    /// The argument that a closure's parameter takes apart by a pattern, whose text is its name in an
    /// error. No name in the source reaches it.
    Pattern,
    /// What the body was passed for an effect, or made of the value of a `with`: a `&` to the
    /// implementation, or its pair, copied to each call that uses the effect. No name in the
    /// source reaches it, nor the next.
    Effect(DefId),
    /// The value of a `with`, which lives as long as the block.
    Implementation(DefId),
}

/// A binding as a dump names it: `n`, then `n#1` and `n#2` for the bindings after it that
/// take the name, as rustc's hygiene dump tells one `x` from another by a number after `#`. One
/// that a pattern takes apart is `_`.
struct BindingName<'a> {
    name: &'a str,
    /// How many bindings declared before it in the body have its name.
    earlier_count: usize,
}

impl fmt::Display for BindingName<'_> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.name)?;
        if self.earlier_count > 0 {
            write!(f, "#{}", self.earlier_count)?;
        }
        Ok(())
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Expr {
    Literal(ValueId),
    /// A binding read, or written where it is assigned.
    Binding(BindingId),
    /// `let` and `mut`: what the pattern binds starts with the value. The pattern matches
    /// every value.
    Let {
        pat: PatId,
        value: ExprId,
    },
    /// A call of `callee` with the arguments of its generic parameters, `generics`.
    Call {
        callee: DefId,
        generics: ArgsId,
        args: IdList<Self>,
    },
    /// A call of the closure a `fn`, `callee`, holds or a `&fn` or a `&mut fn` refers to.
    CallFn {
        callee: ExprId,
        args: IdList<Self>,
    },
    /// A closure, a struct of what it captures, given where a `fn` is taken by value: the
    /// `fn` keeps it where it is made.
    Own(ExprId),
    /// A struct value, a tuple's, or a closure's of what it captures. `inits` are `Init`s in
    /// the order written, one a field.
    Struct {
        inits: IdList<Self>,
    },
    /// A value of the variant at the position `variant` of its enum, `inits` as a struct's.
    Variant {
        variant: u32,
        inits: IdList<Self>,
    },
    /// `field` is the field's position in its struct, tuple or variant.
    Init {
        field: u32,
        value: ExprId,
    },
    Field {
        base: ExprId,
        field: u32,
    },
    /// The data of a `comptime` binding, where it is named.
    Global(GlobalId),
    /// The constant `def` of an `impl` block, where it is named with arguments that hold a parameter
    /// of the body: what it computes is known in an instance alone.
    Constant {
        def: DefId,
        generics: ArgsId,
    },
    /// `[a, b, c]`: an array of the values in the order written.
    Array {
        items: IdList<Self>,
    },
    /// `base[index]`: the value of an array or a slice at the position `index`, a `usize`.
    Index {
        base: ExprId,
        index: ExprId,
    },
    /// `base[start..end]`: the values of an array or a slice from `start`, or its first, up to
    /// `end`, or its last: a slice, which is borrowed or indexed.
    Slice {
        base: ExprId,
        start: Option<ExprId>,
        end: Option<ExprId>,
        limits: RangeLimits,
    },
    /// The number of values of the array or the slice the place holds, a `usize`.
    Len(ExprId),
    /// A `&Array[T, N]` or a `&mut Array[T, N]` taken where its place states a `&[T]` or a
    /// `&mut [T]`: a reference to a slice of every value of the array. Or a `&T` or a
    /// `&mut T` taken where its place states a `&dyn Trait` or a `&mut dyn Trait` that `T`
    /// implements. Or a `&` or a `&mut` to a closure taken where its place states a `&fn`
    /// or a `&mut fn`.
    Unsize(ExprId),
    /// A `fn`, a reference or a `Box`, whose type says what the one its place states does not,
    /// `+ Send` or `+ Sync`, or that it takes any reference where that one takes a type
    /// parameter's: the value itself.
    Unmark(ExprId),
    /// What an operation takes as its `self`, a `&` or a `&mut`, of what the body has for the
    /// effect: an implementation is reached by one operation at a time, so it lends nothing.
    Implementation(ExprId),
    /// A reference or a pointer taken where its place states a pointer to what it refers to:
    /// the pointer.
    Pointer(ExprId),
    Unary {
        op: UnOp,
        operand: ExprId,
    },
    /// `a.mul_add(b, c)` of floats: `a * b + c`, rounded once.
    MulAdd([ExprId; 3]),
    /// A number of one type as one of the type `to`, or whether it fits it.
    Convert {
        conversion: Conversion,
        value: ExprId,
        to: ConvertTy,
    },
    Binary {
        op: BinOp,
        lhs: ExprId,
        rhs: ExprId,
    },
    /// `scrutinee is pat`: whether the pattern matches, of a scrutinee as a `match`'s. What it
    /// binds holds after an `&&` and in what its condition guards. `rest` matches what `pat` does
    /// not, for what is taken apart to end by.
    Is {
        scrutinee: ExprId,
        pat: PatId,
        rest: PatId,
    },
    /// `&&` and `||`: `rhs` is evaluated only where `lhs` does not decide.
    Logic {
        op: LogicOp,
        lhs: ExprId,
        rhs: ExprId,
    },
    /// `place = value`, or `place op= value` with an operator.
    Assign {
        op: Option<BinOp>,
        place: ExprId,
        value: ExprId,
    },
    /// `&place` or `&mut place`, written or what a method call lends its receiver as.
    Ref {
        borrow: Borrow,
        place: ExprId,
    },
    /// `*reference`, written or what a field or a method reached through a reference goes
    /// through.
    Deref(ExprId),
    /// A value given away out of the place it is in, which holds none after it: `place.move()`,
    /// or a place that is returned, dropped or taken by a method as its `self`.
    Move(ExprId),
    /// `value.drop()`
    Drop(ExprId),
    Block {
        stmts: IdList<Self>,
        tail: Option<ExprId>,
    },
    If {
        cond: ExprId,
        then: ExprId,
        otherwise: Option<ExprId>,
    },
    /// A `comptime if` or a `comptime match`: the `nth` of `branches` is the one compiled, and
    /// every one that is here is checked, its moves and its borrows among it. One with no `else`
    /// ends with a `()`.
    Chosen {
        branches: IdList<Self>,
        nth: u32,
    },
    While {
        cond: ExprId,
        body: ExprId,
    },
    Loop {
        body: ExprId,
    },
    /// `arms` are `Arm`s, in the order written. Where the scrutinee is a place, the arms
    /// read it, and copy what they bind; anything else, a value or a place given with
    /// `.move()`, an arm takes apart.
    Match {
        scrutinees: IdList<Self>,
        arms: IdList<Self>,
    },
    /// An arm of a `match`: `value` is what the match is where the patterns, one for each
    /// scrutinee, match and `guard` holds. The guard reads what they bind, and takes nothing.
    Arm {
        pats: IdList<Pat>,
        guard: Option<ExprId>,
        value: ExprId,
    },
    /// `defer call`: the call is made where the block it is in exits, but by a panic.
    Defer(ExprId),
    Break,
    Continue,
    Return(Option<ExprId>),
    /// Where an error is already reported.
    Error,
}

/// What a value is matched against, in a `let` or an arm of a `match`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Pat {
    /// `_`
    Wild,
    /// A name: it matches anything, and binds it.
    Binding(BindingId),
    /// A name behind a reference: it matches anything, and binds a reference to it.
    Lent {
        binding: BindingId,
        mutability: Mutability,
    },
    /// A reference, whose value the pattern inside matches.
    Deref(PatId),
    /// A number or a `bool`: an expression of the body, the `Literal` the value equals.
    Literal(ExprId),
    /// A string literal, whose text the `Str` equals, as `callee`, the `Eq.eq` of `generics`,
    /// a `Str`, finds.
    Text {
        text: ValueId,
        callee: DefId,
        generics: ArgsId,
    },
    /// A struct's, a tuple's or `()`'s fields: a pattern each, in the order of the type's
    /// fields.
    Fields(IdList<Self>),
    /// The variant at the position `variant` of its enum, a pattern for each of its fields in
    /// their order.
    Variant { variant: u32, fields: IdList<Self> },
    /// `A | B`: the sides in the order written, each binding the same bindings.
    Or(IdList<Self>),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum LogicOp {
    And,
    Or,
}

impl Hir {
    /// Whether nothing in the body stands where an error is reported, so every expression
    /// and binding has its type. `ret` is what the function returns.
    pub(crate) fn is_whole(&self, program: &Program, ret: TyId) -> bool {
        let is_known = |&ty: &TyId| {
            debug_assert!(!program.types.facts(ty).names_value);
            program.types[ty] != TyKind::Error && !program.is_broken(ty)
        };
        is_known(&ret)
            && self.tys.iter().all(is_known)
            && self.pat_tys.iter().all(is_known)
            && self.bindings.iter().all(|binding| is_known(&binding.ty))
            && self.exprs.iter().all(|&expr| expr != Expr::Error)
    }

    /// Appends the body of the function `def` as text: its path, parameters and result, then
    /// a line an expression with its type, what it holds indented under it.
    pub(crate) fn dump(&self, program: &Program, def: DefId, ret: TyId, out: &mut String) {
        let written = "a `String` takes every write";
        write!(out, "{}(", program.def_path(def)).expect(written);
        for (nth, binding) in (0..self.param_count).zip(&self.bindings) {
            if nth > 0 {
                out.push_str(", ");
            }
            if binding.mutability == Mutability::Mutable {
                out.push_str("mut ");
            }
            let name = &program.symbols[binding.name];
            write!(out, "{name}: {}", program.ty_name(binding.ty)).expect(written);
        }
        writeln!(out, ") -> {}", program.ty_name(ret)).expect(written);
        self.dump_expr(program, self.root, "", 1, out);
        for closure in &self.closures {
            write!(out, "{}(", program.def_path(closure.def)).expect(written);
            for (nth, binding) in closure.params.clone().enumerate() {
                if nth > 0 {
                    out.push_str(", ");
                }
                let binding = BindingId::new(binding);
                let name = self.binding_name(program, binding);
                let ty = program.ty_name(self.bindings[binding].ty);
                write!(out, "{name}: {ty}").expect(written);
            }
            writeln!(out, ") -> {}", program.ty_name(closure.ret)).expect(written);
            let captures =
                index::to_usize(closure.captures.start)..index::to_usize(closure.captures.end);
            if !captures.is_empty() {
                out.push_str("  captures");
                for (nth, capture) in self.captures[captures].iter().enumerate() {
                    let by = match capture.by {
                        CaptureBy::Ref => "&",
                        CaptureBy::Mut => "&mut ",
                        CaptureBy::Value => "",
                    };
                    let separator = if nth == 0 { " " } else { ", " };
                    let name = self.binding_name(program, capture.binding);
                    write!(out, "{separator}{by}{name}").expect(written);
                }
                out.push('\n');
            }
            self.dump_expr(program, closure.root, "", 1, out);
        }
    }

    fn binding_name<'a>(&self, program: &'a Program, id: BindingId) -> BindingName<'a> {
        let name = |id| {
            let Binding { name, role, .. } = self.bindings[id];
            match role {
                Role::Pattern => "_",
                Role::Named | Role::Effect(_) | Role::Implementation(_) => &program.symbols[name],
            }
        };
        let earlier = self.bindings.ids().take_while(|&earlier| earlier != id);
        BindingName {
            name: name(id),
            earlier_count: earlier.filter(|&earlier| name(earlier) == name(id)).count(),
        }
    }

    /// `label` says what the expression is to the one it is under, where its place does not.
    fn dump_expr(
        &self,
        program: &Program,
        expr: ExprId,
        label: &str,
        depth: usize,
        out: &mut String,
    ) {
        let written = "a `String` takes every write";
        write!(out, "{:width$}{label}", "", width = depth * 2).expect(written);
        let binding = |binding: BindingId| self.binding_name(program, binding);
        // What the expression holds, in the order it is evaluated.
        let mut children: [(&str, Option<ExprId>); 3] = [("", None); 3];
        let mut list = IdList::default();
        // What is written after the list.
        let mut after = IdList::default();
        // A pattern written under the line, before the children, and an arm's.
        let mut pat_line = None;
        let mut pat_lines = IdList::default();
        // The variant whose fields `list` sets.
        let mut variant_of = None;
        match self.exprs[expr] {
            Expr::Literal(value) => write!(out, "Literal {}", program.value_text(value)),
            Expr::Global(global) => {
                let def = program.globals[global].def;
                let def = def.expect("a name's data is a binding's");
                write!(out, "Comptime {}", program.def_path(def))
            }
            Expr::Constant { def, generics } => {
                let (path, args) = (program.def_path(def), program.args_text(generics));
                write!(out, "Comptime {path}{args}")
            }
            Expr::Binding(id) => write!(out, "Binding {}", binding(id)),
            // One that binds a name alone is written as its name.
            Expr::Let { pat, value } => {
                children[0] = ("", Some(value));
                if let Pat::Binding(id) = self.pats[pat] {
                    let mutability = match self.bindings[id].mutability {
                        Mutability::Shared => "",
                        Mutability::Mutable => "mut ",
                    };
                    write!(out, "Let {mutability}{}", binding(id))
                } else {
                    pat_line = Some(pat);
                    out.write_str("Let")
                }
            }
            Expr::Call {
                callee,
                generics,
                args,
            } => {
                list = args;
                let generics = program.args_text(generics);
                write!(out, "Call {}{generics}", program.item_name(callee))
            }
            Expr::CallFn { callee, args } => {
                children[0] = ("", Some(callee));
                list = args;
                out.write_str("CallFn")
            }
            Expr::Own(closure) => {
                children[0] = ("", Some(closure));
                out.write_str("Own")
            }
            Expr::Struct { inits } => {
                list = inits;
                out.write_str(match program.types[self.tys[expr]] {
                    TyKind::Tuple(_) => "Tuple",
                    TyKind::Closure(_) => "Closure",
                    _ => "Struct",
                })
            }
            Expr::Variant { variant, inits } => {
                list = inits;
                variant_of = Some(variant);
                let ty = self.tys[expr];
                write!(out, "Variant {}", program.variant_name(ty, variant))
            }
            Expr::Match { scrutinees, arms } => {
                list = arms;
                after = scrutinees;
                out.write_str("Match")
            }
            Expr::Arm { pats, guard, value } => {
                pat_lines = pats;
                children[0] = ("guard: ", guard);
                children[1] = ("", Some(value));
                out.write_str("Arm")
            }
            Expr::Defer(call) => {
                children[0] = ("", Some(call));
                out.write_str("Defer")
            }
            // Under its struct value, which prints it.
            Expr::Init { .. } => unreachable!("an `Init` stands in a struct value alone"),
            Expr::Field { base, field } => {
                children[0] = ("", Some(base));
                write!(out, "Field {}", program.field_name(self.tys[base], field))
            }
            Expr::Array { items } => {
                list = items;
                out.write_str("Array")
            }
            Expr::Index { base, index } => {
                children[0] = ("", Some(base));
                children[1] = ("index: ", Some(index));
                out.write_str("Index")
            }
            Expr::Slice {
                base,
                start,
                end,
                limits,
            } => {
                children[0] = ("", Some(base));
                children[1] = ("start: ", start);
                let end_label = match limits {
                    RangeLimits::HalfOpen => "end: ",
                    RangeLimits::Closed => "last: ",
                };
                children[2] = (end_label, end);
                out.write_str("Slice")
            }
            Expr::Unsize(reference) => {
                children[0] = ("", Some(reference));
                out.write_str("Unsize")
            }
            Expr::Unmark(value) => {
                children[0] = ("", Some(value));
                out.write_str("Unmark")
            }
            Expr::Implementation(effect) => {
                children[0] = ("", Some(effect));
                out.write_str("Implementation")
            }
            Expr::Pointer(reference) => {
                children[0] = ("", Some(reference));
                out.write_str("Pointer")
            }
            Expr::Len(of) => {
                children[0] = ("", Some(of));
                out.write_str("Len")
            }
            Expr::Unary { op, operand } => {
                children[0] = ("", Some(operand));
                write!(out, "{op:?}")
            }
            Expr::MulAdd(floats) => {
                children = floats.map(|float| ("", Some(float)));
                out.write_str("MulAdd")
            }
            Expr::Convert {
                conversion,
                value,
                to,
            } => {
                children[0] = ("", Some(value));
                write!(out, "Convert {conversion:?} to {to}")
            }
            Expr::Binary { op, lhs, rhs } => {
                children[0] = ("", Some(lhs));
                children[1] = ("", Some(rhs));
                write!(out, "{op:?}")
            }
            Expr::Is { scrutinee, pat, .. } => {
                pat_line = Some(pat);
                children[0] = ("", Some(scrutinee));
                out.write_str("Is")
            }
            Expr::Logic { op, lhs, rhs } => {
                children[0] = ("", Some(lhs));
                children[1] = ("", Some(rhs));
                write!(out, "{op:?}")
            }
            Expr::Assign { op, place, value } => {
                children[0] = ("", Some(place));
                children[1] = ("", Some(value));
                match op {
                    Some(op) => write!(out, "Assign {op:?}"),
                    None => out.write_str("Assign"),
                }
            }
            Expr::Ref { borrow, place } => {
                children[0] = ("", Some(place));
                out.write_str(match borrow {
                    Borrow::Shared => "Ref",
                    Borrow::Mutable | Borrow::TwoPhase => "Ref mut",
                })
            }
            Expr::Deref(reference) => {
                children[0] = ("", Some(reference));
                out.write_str("Deref")
            }
            Expr::Move(place) => {
                children[0] = ("", Some(place));
                out.write_str("Move")
            }
            Expr::Drop(value) => {
                children[0] = ("", Some(value));
                out.write_str("Drop")
            }
            Expr::Block { stmts, tail } => {
                list = stmts;
                children[0] = ("value: ", tail);
                out.write_str("Block")
            }
            Expr::If {
                cond,
                then,
                otherwise,
            } => {
                children[0] = ("cond: ", Some(cond));
                children[1] = ("then: ", Some(then));
                children[2] = ("else: ", otherwise);
                out.write_str("If")
            }
            Expr::Chosen { branches, nth } => {
                list = branches;
                write!(out, "Chosen {nth}")
            }
            Expr::While { cond, body } => {
                children[0] = ("cond: ", Some(cond));
                children[1] = ("body: ", Some(body));
                out.write_str("While")
            }
            Expr::Loop { body } => {
                children[0] = ("", Some(body));
                out.write_str("Loop")
            }
            Expr::Break => out.write_str("Break"),
            Expr::Continue => out.write_str("Continue"),
            Expr::Return(value) => {
                children[0] = ("", value);
                out.write_str("Return")
            }
            Expr::Error => unreachable!("a body with an error is not written"),
        }
        .expect(written);
        // A `let` shows the type its binding has; the statement's own is always `()`.
        let ty = match self.exprs[expr] {
            Expr::Let { pat, .. } => self.pat_tys[pat],
            _ => self.tys[expr],
        };
        writeln!(out, ": {}", program.ty_name(ty)).expect(written);
        for &pat in pat_line.iter().chain(&self.pat_lists[pat_lines]) {
            self.dump_pat(program, pat, "", depth + 1, out);
        }
        for &item in &self.lists[list] {
            if let Expr::Init { field, value } = self.exprs[item] {
                let name = match variant_of {
                    Some(variant) => {
                        program.variant_fields(self.tys[expr], variant)[index::to_usize(field)].name
                    }
                    None => program.field_symbol(self.tys[expr], field),
                };
                let label = alloc::format!("{}: ", &program.symbols[name]);
                self.dump_expr(program, value, &label, depth + 1, out);
            } else {
                self.dump_expr(program, item, "", depth + 1, out);
            }
        }
        for &item in &self.lists[after] {
            self.dump_expr(program, item, "", depth + 1, out);
        }
        for (label, child) in children {
            if let Some(child) = child {
                self.dump_expr(program, child, label, depth + 1, out);
            }
        }
    }

    /// A pattern and what it holds, as [`dump_expr`](Self::dump_expr) writes an expression:
    /// `label` names the field it is the pattern of.
    fn dump_pat(&self, program: &Program, pat: PatId, label: &str, depth: usize, out: &mut String) {
        let written = "a `String` takes every write";
        write!(out, "{:width$}{label}", "", width = depth * 2).expect(written);
        let ty = self.pat_tys[pat];
        let mut list = IdList::default();
        let mut variant_of = None;
        let mut behind = None;
        match self.pats[pat] {
            Pat::Wild => out.write_str("Wild"),
            Pat::Binding(id) => {
                let mutability = match self.bindings[id].mutability {
                    Mutability::Shared => "",
                    Mutability::Mutable => "mut ",
                };
                write!(
                    out,
                    "Binding {mutability}{}",
                    self.binding_name(program, id)
                )
            }
            Pat::Lent {
                binding,
                mutability,
            } => {
                let reference = match mutability {
                    Mutability::Shared => "&",
                    Mutability::Mutable => "&mut ",
                };
                let name = self.binding_name(program, binding);
                write!(out, "Binding {reference}{name}")
            }
            Pat::Deref(pat) => {
                behind = Some(pat);
                out.write_str("Deref")
            }
            Pat::Literal(literal) => {
                let Expr::Literal(value) = self.exprs[literal] else {
                    unreachable!("a literal pattern's expression is a literal");
                };
                write!(out, "Literal {}", program.value_text(value))
            }
            Pat::Text { text, .. } => write!(out, "Literal {}", program.value_text(text)),
            Pat::Fields(fields) => {
                list = fields;
                out.write_str(match program.types[ty] {
                    TyKind::Tuple(_) => "Tuple",
                    TyKind::Unit => "Unit",
                    _ => "Struct",
                })
            }
            Pat::Variant { variant, fields } => {
                list = fields;
                variant_of = Some(variant);
                write!(out, "Variant {}", program.variant_name(ty, variant))
            }
            Pat::Or(sides) => {
                list = sides;
                out.write_str("Or")
            }
        }
        .expect(written);
        writeln!(out, ": {}", program.ty_name(ty)).expect(written);
        if let Some(pat) = behind {
            self.dump_pat(program, pat, "", depth + 1, out);
        }
        for (nth, &item) in self.pat_lists[list].iter().enumerate() {
            let nth = index::from_usize(nth);
            let name = match (self.pats[pat], variant_of) {
                (Pat::Or(_), _) => None,
                (_, Some(variant)) => {
                    Some(program.variant_fields(ty, variant)[index::to_usize(nth)].name)
                }
                (_, None) if program.types[ty] == TyKind::Never => None,
                (_, None) => Some(program.field_symbol(ty, nth)),
            };
            let label = match name {
                Some(name) => alloc::format!("{}: ", &program.symbols[name]),
                None => String::new(),
            };
            self.dump_pat(program, item, &label, depth + 1, out);
        }
    }
}
