use alloc::vec::Vec;

use collections::index;
use syntax::{IntType, Mutability, NodeId};

use crate::hir::Borrow;
use crate::mir::{
    Block, BlockId, Callee, Case, Mir, Operand, Place, Projection, Rvalue, Statement, Terminator,
};
use crate::program::Program;
use crate::program::def::{DefId, DefKind};
use crate::program::lang::LangItem;
use crate::program::trait_ref::TraitRef;
use crate::program::ty::{Arg, TyId, TyKind};
use crate::value::Value;
use crate::value::bin_op::BinOp;

/// Writes out each drop of a body whose types are known, of a value that may run a
/// destructor: its `Destroy` impl's `destroy`, given a `&mut` to the value, then each part
/// that may run one, in the order declared, as rustc's drop glue ends a value
/// ([reference: destructors](https://doc.rust-lang.org/reference/destructors.html)). A drop
/// of a value that runs none stays, and ends nothing.
///
/// The drop's block goes on to the blocks it is written as, which follow the body's own:
/// an enum's tells its variant by a switch on its tag, and an array's goes through its
/// values from the first in a loop.
pub(crate) struct Destroyer<'a> {
    program: &'a mut Program,
    mir: &'a mut Mir,
    /// The trait `Destroy`, whose impl a type's destructor is.
    trait_def: DefId,
    /// `Destroy`'s `destroy`, which a call names.
    destroy: DefId,
}

impl<'a> Destroyer<'a> {
    /// Writes out `mir`'s drops, where the program declares `Destroy`.
    pub(crate) fn run(program: &'a mut Program, mir: &'a mut Mir) {
        let Some(trait_def) = program.lang.get(LangItem::Destroy) else {
            return;
        };
        let name = program.symbols.intern("destroy");
        let Some(&destroy) = program.trait_items.get(&(trait_def, name)) else {
            unreachable!("a checked `Destroy` declares `destroy`");
        };
        let mut destroyer = Self {
            program,
            mir,
            trait_def,
            destroy,
        };
        // The blocks the drops add follow, and end in no `Drop` of their own.
        let block_count = destroyer.mir.blocks.len();
        for block in (0..block_count).map(BlockId::new) {
            let Block {
                terminator: Terminator::Drop { place, next },
                node,
                ..
            } = destroyer.mir.blocks[block]
            else {
                continue;
            };
            let ty = destroyer.mir.place_ty(destroyer.program, place);
            if destroyer.program.may_destroy(ty) {
                let first = destroyer.end(place, ty, next, node);
                destroyer.mir.blocks[block].terminator = Terminator::Goto(first);
            }
        }
    }

    /// The first block of the end of the value `place` holds, of the type `ty`, which goes
    /// on to `next`.
    fn end(&mut self, place: Place, ty: TyId, next: BlockId, node: NodeId) -> BlockId {
        // The parts, the last first, so the first runs first.
        let mut next = next;
        match self.program.types[ty] {
            TyKind::Adt { def, .. } if self.program.defs[def].kind == DefKind::Enum => {
                next = self.variants(place, ty, next, node);
            }
            TyKind::Adt { .. } | TyKind::Tuple(_) | TyKind::Closure(_) => {
                for field in (0..self.program.field_count(ty)).rev() {
                    let part = self.program.field_ty(ty, field);
                    if self.program.may_destroy(part) {
                        let at = self.mir.project(place, Projection::Field(field));
                        next = self.end(at, part, next, node);
                    }
                }
            }
            TyKind::Array { elem, len } => {
                let Value::Int { bits: len, .. } = self.program.types.values[len] else {
                    unreachable!("an array of a body that runs has a number of values");
                };
                if len > 0 {
                    let len = self.usize(len);
                    next = self.values(place, elem, len, next, node);
                }
            }
            // As many as the pointer it is behind says.
            TyKind::Slice(elem) => {
                let usize_ty = self.program.types.intern(TyKind::Int(IntType::Usize));
                let len = self.mir.push_local(usize_ty);
                let first = self.values(place, elem, Operand::Copy(len), next, node);
                let read = Statement::Assign(len, Rvalue::Len(place));
                next = self.mir.push_block(&[read], Terminator::Goto(first), node);
            }
            TyKind::Dyn(_) | TyKind::Fn(_) => {
                // No table says how to end what it is of where `core` declares no `drop_in_place`.
                if self.program.drop_in_place().is_none() {
                    return next;
                }
                // A `fn` held by value says where its closure is itself.
                let holder = if self.mir.is_behind(place) {
                    self.mir.holder(place)
                } else {
                    place
                };
                return self.erased(holder, next, node);
            }
            _ => unreachable!("a type that may run a destructor holds values"),
        }
        let TyKind::Adt { def, .. } = self.program.types[ty] else {
            return next;
        };
        if !self.program.has_destructor(def) {
            return next;
        }
        // The impl may be for some arguments alone.
        let generics = self.program.types.args.intern(&[Arg::Ty(ty)]);
        let goal = TraitRef {
            def: self.trait_def,
            args: generics,
        };
        if self.program.solve(goal, 0..0).is_err() {
            return next;
        }
        let reference = self.program.types.intern(TyKind::Ref {
            mutability: Mutability::Mutable,
            pointee: ty,
        });
        let unit = self.program.types.intern(TyKind::Unit);
        let to = self.mir.push_local(reference);
        let result = self.mir.push_local(unit);
        let lend = Statement::Assign(
            to,
            Rvalue::Ref {
                borrow: Borrow::Mutable,
                place,
            },
        );
        let args = self.mir.operands.intern(&[Operand::Move(to)]);
        let call = Terminator::Call {
            callee: Callee::Item {
                def: self.destroy,
                args: generics,
            },
            args,
            dest: result,
            next,
        };
        self.mir.push_block(&[lend], call, node)
    }

    /// The end of a value whose type a `dyn` or a `fn` hides, where `holder` says it is: the
    /// function of its table that ends one.
    fn erased(&mut self, holder: Place, next: BlockId, node: NodeId) -> BlockId {
        let args = self.mir.operands.intern(&[Operand::Copy(holder)]);
        let unit = self.program.types.intern(TyKind::Unit);
        let no_params = self.program.types.lists.intern(&[]);
        let call = Terminator::Call {
            callee: self
                .program
                .virtual_callee(no_params, unit, Program::DROP_SLOT),
            args,
            dest: self.mir.push_local(unit),
            next,
        };
        self.mir.push_block(&[], call, node)
    }

    /// The `usize` `bits`.
    fn usize(&mut self, bits: u64) -> Operand {
        let value = Value::Int {
            ty: IntType::Usize,
            bits,
        };
        Operand::Const(self.program.types.values.intern(value))
    }

    /// The end of each part of the variant an enum, `ty`, holds in `place`, after a switch on
    /// its tag: a variant none of whose parts may run a destructor goes on to `next`.
    fn variants(&mut self, place: Place, ty: TyId, next: BlockId, node: NodeId) -> BlockId {
        let mut cases = Vec::new();
        for variant in 0..index::from_usize(self.program.variants_of(ty).len()) {
            let fields = self.program.variants_of(ty)[index::to_usize(variant)]
                .fields
                .clone();
            let mut first = next;
            for field in (0..fields.end - fields.start).rev() {
                let part = self.program.variant_field_ty(ty, variant, field);
                if self.program.may_destroy(part) {
                    let at = self
                        .mir
                        .project(place, Projection::VariantField { variant, field });
                    first = self.end(at, part, first, node);
                }
            }
            if first != next {
                cases.push(Case {
                    value: u64::from(variant),
                    target: first,
                });
            }
        }
        if cases.is_empty() {
            return next;
        }
        let tag = self.mir.push_local(self.program.position_ty(ty));
        let read = Statement::Assign(tag, Rvalue::Discriminant(place));
        let switch = Terminator::Switch {
            value: Operand::Copy(tag),
            cases: self.mir.cases.intern(&cases),
            otherwise: next,
        };
        self.mir.push_block(&[read], switch, node)
    }

    /// The end of each of the `len` values of the array or the slice `place` holds, of the type `elem`,
    /// from the first: a loop over a position below `len`.
    fn values(
        &mut self,
        place: Place,
        elem: TyId,
        len: Operand,
        next: BlockId,
        node: NodeId,
    ) -> BlockId {
        let usize_ty = self.program.types.intern(TyKind::Int(IntType::Usize));
        let bool_ty = self.program.types.intern(TyKind::Bool);
        let [zero, one] = [0, 1].map(|bits| self.usize(bits));
        let at = self.mir.push_local(usize_ty);
        let is_below = self.mir.push_local(bool_ty);
        // The test's block is written first, with no way on yet: each other one leads there.
        let test = self.mir.push_block(&[], Terminator::Goto(next), node);
        let step = Statement::Assign(
            at,
            Rvalue::Binary {
                op: BinOp::Add,
                lhs: Operand::Copy(at),
                rhs: one,
            },
        );
        let step = self.mir.push_block(&[step], Terminator::Goto(test), node);
        let value = self.mir.project(place, Projection::Index(at.local));
        let body = self.end(value, elem, step, node);
        let compare = Statement::Assign(
            is_below,
            Rvalue::Binary {
                op: BinOp::Lt,
                lhs: Operand::Copy(at),
                rhs: len,
            },
        );
        let start = self.mir.statements.len();
        self.mir.statements.push(compare);
        self.mir.nodes.push(node);
        let test_block = &mut self.mir.blocks[test];
        test_block.statements = index::from_usize(start)..index::from_usize(start + 1);
        test_block.terminator = Terminator::Switch {
            value: Operand::Copy(is_below),
            cases: self.mir.cases.intern(&[Case {
                value: 1,
                target: body,
            }]),
            otherwise: next,
        };
        let begin = Statement::Assign(at, Rvalue::Use(zero));
        self.mir.push_block(&[begin], Terminator::Goto(test), node)
    }
}
