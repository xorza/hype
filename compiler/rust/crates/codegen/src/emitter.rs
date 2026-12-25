use alloc::vec::Vec;

use collections::index;
use link::{FunctionId, ImportId, SymbolRef};
use sema::{
    BinOp, BlockId, Callee, Conversion, ConvertTy, HiddenTag, InstanceId, Intrinsic, LocalId,
    Measure, Mir, Operand, PanicKind, Place, Program, Projection, Repr, Rvalue, Scalar, SecondWord,
    Spare, Statement, Step, Tag, TagValue, Terminator, TyId, Value,
};
use syntax::{FloatType, IntType, NodeId, NumberType, Signedness};

use crate::arguments::{Arg, ArgLoc, Arguments};
use crate::checks::{Check, Checks};
use crate::code::Label;
use crate::error::CodegenError;
use crate::extension::Extension;
use crate::frame::{Frame, Home};
use crate::macro_assembler::{MacroAssembler, Mem};
use crate::symbols::{Item, Symbols};
use crate::system::System;
use crate::width::Width;

/// Writes the code of one function from its `Mir`, in one pass: a statement loads its
/// operands from their slots into `LHS` and `RHS`, computes, and stores the result, as
/// Ghuloum's compiler keeps every value on the stack. What it asks of the architecture is
/// `M`'s, whose registers each have one part.
#[derive(Debug)]
pub(crate) struct Emitter<'a, M> {
    pub(crate) program: &'a Program,
    pub(crate) instance: InstanceId,
    pub(crate) mir: &'a Mir,
    pub(crate) frame: &'a Frame,
    pub(crate) asm: &'a mut M,
    pub(crate) symbols: &'a mut Symbols,
    pub(crate) buffers: &'a mut Buffers,
    /// What the program runs on, which decides what an external function is.
    pub(crate) system: System,
}

/// What an emitter fills for one function and the next one fills again.
#[derive(Debug, Default)]
pub(crate) struct Buffers {
    arguments: Arguments,
    /// The label of each block, by its index.
    blocks: Vec<Label>,
    /// The index of the block being written.
    current: u32,
    checks: Checks,
}

impl Buffers {
    /// The buffer a frame is laid out with.
    pub(crate) const fn arguments(&mut self) -> &mut Arguments {
        &mut self.arguments
    }
}

impl<M: MacroAssembler> Emitter<'_, M> {
    pub(crate) fn emit(mut self) -> Result<(), CodegenError> {
        let Self { program, mir, .. } = self;
        self.buffers.blocks.clear();
        self.buffers.checks.clear();
        for _ in mir.blocks.ids() {
            let label = self.asm.code_mut().label();
            self.buffers.blocks.push(label);
        }

        self.prologue();
        for (id, block) in mir.blocks.ids().zip(&mir.blocks) {
            self.buffers.current = id.index();
            let label = self.block(id);
            self.asm.code_mut().bind(label);
            for statement in block.statements.clone() {
                let node = mir.nodes[index::to_usize(statement)];
                // A local has its slot of the frame for the whole call.
                if let Statement::Assign(place, rvalue) = mir.statements[index::to_usize(statement)]
                {
                    self.assign(place, rvalue, node);
                }
            }
            self.terminator(block.terminator, block.node)?;
        }

        let def = program.instance(self.instance).def;
        // Each check's failure: the line it prints, then the routine that never returns.
        for &Check { kind, node, label } in self.buffers.checks.list() {
            self.asm.code_mut().bind(label);
            let at = program.location(def, node);
            let line = self.symbols.panic_line(program, kind, at);
            self.asm
                .address_of(M::HYPE.integers[0], SymbolRef::Datum(line.datum));
            self.asm.mov_imm(M::HYPE.integers[1], u64::from(line.len));
            let panic = self.symbols.function(Item::Panic);
            self.asm.call(SymbolRef::Function(panic));
        }
        Ok(())
    }

    fn block(&self, block: BlockId) -> Label {
        self.buffers.blocks[index::to_usize(block.index())]
    }

    /// Goes on at a block: by a branch, unless it is the one written next.
    fn goto(&mut self, block: BlockId) {
        if block.index() != self.buffers.current + 1 {
            self.asm.branch(self.block(block));
        }
    }

    /// The frame is made and every parameter is in its slot.
    fn prologue(&mut self) {
        let Self { program, mir, .. } = *self;
        self.asm.enter(self.frame.size());
        if let Some(result) = self.frame.result() {
            self.asm
                .store(Width::X, M::RESULT_ADDRESS, Self::slot(result));
        }

        let (params, _) = program.signature_types(self.instance);
        self.buffers.arguments.assign(program, params, &M::HYPE, 0);
        for nth in 0..mir.param_count {
            let (Home::Direct(at) | Home::Indirect(at)) = self.frame.home(Mir::param(nth));
            let to = Self::slot(at);
            match self.buffers.arguments.args()[index::to_usize(nth)] {
                Arg::None => {
                    // An effect's implementation of no bytes is passed no address: the
                    // reference is to where one could be.
                    let ty = mir.locals[Mir::param(nth)].ty;
                    if program.repr(ty) == Repr::Scalar(Scalar::Pointer) {
                        let layout = program.layout(program.pointee(ty));
                        let layout = layout.expect("a type of a checked body has its layout");
                        self.asm.mov_imm(M::LHS, layout.align);
                        self.asm.store(Width::X, M::LHS, to);
                    }
                }
                Arg::Scalar(scalar, loc) => self.param(scalar.size(), loc, to),
                Arg::Pair([(first, first_loc), (second, second_loc)]) => {
                    self.param(first.size(), first_loc, to);
                    self.param(second.size(), second_loc, Self::second(to));
                }
                Arg::Copied { pointer, .. } => self.param(8, pointer, to),
                Arg::Variadic(_) => unreachable!("no function of the program's own is variadic"),
            }
        }
    }

    /// Stores `size` bytes a parameter passed at `loc` to its slot.
    fn param(&mut self, size: u64, loc: ArgLoc, to: Mem<M::Reg>) {
        let value = match loc {
            ArgLoc::Integer(nth) => M::HYPE.integers[usize::from(nth)],
            ArgLoc::Float(nth, ty) => {
                self.asm.float_from_argument(nth, ty);
                M::LHS
            }
            ArgLoc::Stack(offset) => {
                // Above this frame and the two registers saved over it.
                let offset = u64::from(Self::in_frame(offset) + Frame::RECORD_SIZE);
                self.load_word(
                    M::LHS,
                    Mem {
                        base: M::FP,
                        offset,
                    },
                );
                M::LHS
            }
        };
        self.asm.store(Width::of(size), value, to);
    }

    /// Where the second scalar of a pair at `mem` is: inside the pair, whose size is two
    /// words.
    const fn second(mem: Mem<M::Reg>) -> Mem<M::Reg> {
        Mem {
            base: mem.base,
            offset: mem.offset + Repr::PAIR_SECOND,
        }
    }

    /// An offset the frame's bound holds below 2^24.
    fn in_frame(offset: u64) -> u32 {
        let offset = u32::try_from(offset).ok();
        let offset = offset.filter(|&offset| offset <= Frame::SIZE_MAX);
        offset.expect("an offset of a frame that was laid out is inside it")
    }

    /// The slot at a number of bytes above the stack pointer.
    fn slot(offset: u32) -> Mem<M::Reg> {
        let base = M::SP;
        let offset = u64::from(offset);
        Mem { base, offset }
    }

    /// Loads the 8 bytes at an address.
    fn load_word(&mut self, rd: M::Reg, mem: Mem<M::Reg>) {
        self.asm.load(Width::X, Extension::Zero, rd, mem);
    }

    /// Where a place is, and the type of what it holds. `scratch` holds the address of what
    /// a reference on the way refers to, of a struct that is a parameter, which is in its
    /// caller's copy, and of a value of an array; `LEN` the number of values of a slice the
    /// place is. Each index is inside what it indexes, as the `Assert` before it holds.
    fn place(&mut self, place: Place, scratch: M::Reg) -> (Mem<M::Reg>, TyId) {
        let Self { program, mir, .. } = *self;
        let mut mem = match self.frame.home(place.local) {
            Home::Direct(at) => Self::slot(at),
            Home::Indirect(at) => {
                self.load_word(scratch, Self::slot(at));
                let base = scratch;
                Mem { base, offset: 0 }
            }
        };
        let mut ty = mir.locals[place.local].ty;
        for &projection in mir.projection(place) {
            match projection {
                Projection::Field(field) => {
                    let field = program.field_slot(ty, field);
                    // Inside a value, whose size is bounded.
                    mem.offset += field.offset;
                    ty = field.ty;
                }
                Projection::VariantField { variant, field } => {
                    let field = program.variant_field_slot(ty, variant, field);
                    mem.offset += field.offset;
                    ty = field.ty;
                }
                Projection::Deref => {
                    if let Repr::Pair(..) = program.repr(ty) {
                        self.load_word(M::LEN, Self::second(mem));
                    }
                    ty = program.pointee(ty);
                    self.load_word(scratch, mem);
                    let base = scratch;
                    mem = Mem { base, offset: 0 };
                }
                Projection::Index(index) => {
                    ty = program.elem(ty);
                    mem = self.advance(mem, index, ty, scratch);
                }
                Projection::Range { start, end } => {
                    let elem = program.elem(ty);
                    mem = self.advance(mem, start, elem, scratch);
                    self.load_word(M::LEN, self.local_slot(end));
                    self.asm.sub(M::LEN, M::INDEX);
                    ty = program.range_ty(ty);
                }
            }
        }
        (mem, ty)
    }

    /// The address `scratch` holds of the value of the type `elem` at the position a local
    /// holds, `INDEX` after, of the array or the slice at `mem`.
    fn advance(
        &mut self,
        mem: Mem<M::Reg>,
        position: LocalId,
        elem: TyId,
        scratch: M::Reg,
    ) -> Mem<M::Reg> {
        self.load_word(M::INDEX, self.local_slot(position));
        self.asm.address(scratch, mem);
        let stride = self.program.stride(elem);
        self.asm.step(Step::Forward, scratch, M::INDEX, stride);
        Mem {
            base: scratch,
            offset: 0,
        }
    }

    /// The slot of a local that is no parameter: an index's position.
    fn local_slot(&self, local: LocalId) -> Mem<M::Reg> {
        let Home::Direct(at) = self.frame.home(local) else {
            unreachable!("a position is a local of its own, which is no parameter");
        };
        Self::slot(at)
    }

    /// How a value held as a scalar is.
    fn scalar(&self, ty: TyId) -> Scalar {
        match self.program.repr(ty) {
            Repr::Scalar(scalar) => scalar,
            Repr::Pair(..) | Repr::Aggregate => {
                unreachable!("a pair or a struct is no operand of an operation")
            }
        }
    }

    /// The load that fills a register with a scalar from its slot, extended as its type
    /// says.
    fn load_scalar(&mut self, scalar: Scalar, rt: M::Reg, mem: Mem<M::Reg>) {
        let extension = match scalar {
            Scalar::Unit => return,
            Scalar::Int(ty) => Extension::from(ty),
            Scalar::Bool | Scalar::Char | Scalar::Float(_) | Scalar::Pointer => Extension::Zero,
        };
        self.asm.load(Width::of(scalar.size()), extension, rt, mem);
    }

    fn store_scalar(&mut self, scalar: Scalar, rt: M::Reg, mem: Mem<M::Reg>) {
        if scalar != Scalar::Unit {
            self.asm.store(Width::of(scalar.size()), rt, mem);
        }
    }

    /// `LHS` is the position of the variant that the enum at `from`, with a tag hidden in it, holds:
    /// what [`HiddenTag::variant`] gives.
    fn hidden_variant(&mut self, tag: HiddenTag, from: Mem<M::Reg>, node: NodeId) {
        let word = Scalar::Int(IntType::Usize);
        let Spare { offset, scalar, .. } = tag.spare;
        let from = Mem {
            offset: from.offset + offset,
            ..from
        };
        let width = Width::of(scalar.size());
        self.asm.load(width, Extension::Zero, M::LHS, from);
        self.asm.mov_imm(M::RHS, tag.spare.first);
        if tag.variant_count == 2 {
            let op = if tag.holder == 0 {
                BinOp::Eq
            } else {
                BinOp::Ne
            };
            self.asm.binary(op, word, self.buffers.checks.at(node));
            return;
        }
        let [is_holder, end] = [(); 2].map(|()| self.asm.code_mut().label());
        // One below the first is past every other, as it wraps.
        self.asm
            .binary(BinOp::SubWrapping, word, self.buffers.checks.at(node));
        self.asm.mov(M::FROM, M::LHS);
        self.asm.mov_imm(M::RHS, u64::from(tag.variant_count) - 1);
        self.asm
            .binary(BinOp::Lt, word, self.buffers.checks.at(node));
        self.asm.branch_if_zero(is_holder);
        self.asm.mov(M::LHS, M::FROM);
        self.asm.mov_imm(M::RHS, u64::from(tag.holder) + 1);
        self.asm
            .binary(BinOp::AddWrapping, word, self.buffers.checks.at(node));
        self.asm.mov_imm(M::RHS, u64::from(tag.variant_count));
        self.asm
            .binary(BinOp::Rem, word, self.buffers.checks.at(node));
        self.asm.branch(end);
        self.asm.code_mut().bind(is_holder);
        self.asm.mov_imm(M::LHS, u64::from(tag.holder));
        self.asm.code_mut().bind(end);
    }

    /// `rt` holds an operand that is a scalar, which is returned.
    fn operand(&mut self, operand: Operand, rt: M::Reg) -> Scalar {
        match operand {
            Operand::Const(value) => {
                let value = self.program.value(value);
                if value.scalar() != Scalar::Unit {
                    self.asm.mov_imm(rt, value.bits());
                }
                value.scalar()
            }
            Operand::Copy(place) | Operand::Move(place) => {
                let (mem, ty) = self.place(place, M::FROM);
                let scalar = self.scalar(ty);
                self.load_scalar(scalar, rt, mem);
                scalar
            }
        }
    }

    /// `regs` hold the two scalars of an operand that is a pair, and are returned with what
    /// each holds.
    fn pair(&mut self, operand: Operand, regs: [M::Reg; 2]) -> [(Scalar, M::Reg); 2] {
        match operand {
            Operand::Const(value) => {
                let Value::Str(text) = self.program.value(value) else {
                    unreachable!("a pair that is a constant is a string literal's `&Str`");
                };
                let text = self.symbols.text(self.program, text);
                self.asm.address_of(regs[0], SymbolRef::Datum(text.datum));
                self.asm.mov_imm(regs[1], u64::from(text.len));
                let len = Scalar::Int(IntType::Usize);
                [(Scalar::Pointer, regs[0]), (len, regs[1])]
            }
            Operand::Copy(place) | Operand::Move(place) => {
                let (mem, ty) = self.place(place, M::FROM);
                let Repr::Pair(first, second) = self.program.repr(ty) else {
                    unreachable!("the operand is a pair");
                };
                self.load_scalar(first, regs[0], mem);
                self.load_scalar(second, regs[1], Self::second(mem));
                [(first, regs[0]), (second, regs[1])]
            }
        }
    }

    /// Stores a pair `regs` hold, as [`Emitter::pair`] returns it.
    fn store_pair(&mut self, regs: [(Scalar, M::Reg); 2], to: Mem<M::Reg>) {
        let [(first, first_reg), (second, second_reg)] = regs;
        // A store that does not reach its place makes the address in `TO`, which the second is told by.
        let to = if to.base == M::TO {
            self.asm.address(M::TO, to);
            Mem {
                base: M::TO,
                offset: 0,
            }
        } else {
            to
        };
        self.store_scalar(first, first_reg, to);
        self.store_scalar(second, second_reg, Self::second(to));
    }

    /// `FROM` holds the address of an operand that is a struct.
    fn operand_address(&mut self, operand: Operand) {
        match operand {
            Operand::Const(_) => unreachable!("a struct is no constant"),
            Operand::Copy(place) | Operand::Move(place) => {
                let (mem, _) = self.place(place, M::FROM);
                self.asm.address(M::FROM, mem);
            }
        }
    }

    /// Writes an operand of the type `ty` to a place, `inside` bytes into it.
    fn write(&mut self, place: Place, inside: u64, ty: TyId, operand: Operand) {
        let to = |emitter: &mut Self| {
            let (Mem { base, offset }, _) = emitter.place(place, M::TO);
            // Inside the value, whose size is bounded.
            let offset = offset + inside;
            Mem { base, offset }
        };
        match self.program.repr(ty) {
            Repr::Scalar(scalar) => {
                self.operand(operand, M::LHS);
                let to = to(self);
                self.store_scalar(scalar, M::LHS, to);
            }
            Repr::Pair(..) => {
                let regs = self.pair(operand, [M::LHS, M::RHS]);
                let to = to(self);
                self.store_pair(regs, to);
            }
            Repr::Aggregate => {
                self.operand_address(operand);
                let to = to(self);
                self.asm.address(M::TO, to);
                self.asm.copy(self.size(ty));
            }
        }
    }

    fn size(&self, ty: TyId) -> u64 {
        let layout = self.program.layout(ty);
        layout
            .expect("a type of a checked body has its layout")
            .size
    }

    fn assign(&mut self, place: Place, rvalue: Rvalue, node: NodeId) {
        let Self { program, mir, .. } = *self;
        let scalar = match rvalue {
            Rvalue::Use(operand) => {
                let ty = mir.place_ty(program, place);
                self.write(place, 0, ty, operand);
                return;
            }
            Rvalue::Aggregate { ty, fields } => {
                for (nth, &operand) in (0..).zip(mir.operands(fields)) {
                    let field = program.field_slot(ty, nth);
                    self.write(place, field.offset, field.ty, operand);
                }
                return;
            }
            // The first, then what is written copied after itself, twice as much each time.
            Rvalue::Repeat { ty, value } => {
                let elem = program.field_slot(ty, 0).ty;
                let size = self.size(ty);
                if size > 0 {
                    self.write(place, 0, elem, value);
                }
                let mut written = program.stride(elem);
                while written < size {
                    let next = written.min(size - written);
                    let (from, _) = self.place(place, M::TO);
                    self.asm.address(M::FROM, from);
                    let (Mem { base, offset }, _) = self.place(place, M::TO);
                    // Inside the value, whose size is bounded.
                    let offset = offset + written;
                    self.asm.address(M::TO, Mem { base, offset });
                    self.asm.copy(next);
                    written += next;
                }
                return;
            }
            // The bytes of the other variants' fields stay as they were.
            Rvalue::Variant {
                ty,
                variant,
                fields,
            } => {
                if let Some(TagValue {
                    offset,
                    scalar,
                    number,
                }) = program.tag(ty).value(variant)
                {
                    self.asm.mov_imm(M::LHS, number);
                    let (mut to, _) = self.place(place, M::TO);
                    to.offset += offset;
                    self.store_scalar(scalar, M::LHS, to);
                }
                for (nth, &operand) in (0..).zip(mir.operands(fields)) {
                    let field = program.variant_field_slot(ty, variant, nth);
                    self.write(place, field.offset, field.ty, operand);
                }
                return;
            }
            Rvalue::Discriminant(of) => {
                let (from, ty) = self.place(of, M::FROM);
                match program.tag(ty) {
                    Tag::Stated { ty: tag, offset } => {
                        let from = Mem {
                            offset: from.offset + offset,
                            ..from
                        };
                        self.load_scalar(Scalar::Int(tag), M::LHS, from);
                    }
                    Tag::Hidden(tag) => self.hidden_variant(tag, from, node),
                }
                Scalar::Int(program.position(ty))
            }
            Rvalue::Binary { op, lhs, rhs } => {
                let scalar = self.operand(lhs, M::LHS);
                self.operand(rhs, M::RHS);
                let site = self.buffers.checks.at(node);
                self.asm.binary(op, scalar, site);
                if op.is_comparison() {
                    Scalar::Bool
                } else {
                    scalar
                }
            }
            Rvalue::Unary { op, operand } => {
                let scalar = self.operand(operand, M::LHS);
                let site = self.buffers.checks.at(node);
                self.asm.unary(op, scalar, site);
                scalar
            }
            Rvalue::MulAdd([a, b, c]) => {
                let scalar = self.operand(a, M::LHS);
                self.operand(b, M::RHS);
                self.operand(c, M::FROM);
                let Scalar::Float(ty) = scalar else {
                    unreachable!("it takes floats, and no {scalar:?}");
                };
                self.asm.mul_add(ty);
                scalar
            }
            Rvalue::Convert {
                conversion,
                operand,
                to,
            } => {
                let from = ConvertTy::of(self.operand(operand, M::LHS));
                let from = from.expect("a conversion takes a number or a `char`, as it is checked");
                self.convert(conversion, from, to, node)
            }
            Rvalue::Ref { place: lent, .. } => {
                let (mem, _) = self.place(lent, M::FROM);
                self.asm.address(M::LHS, mem);
                match program.repr(mir.place_ty(program, place)) {
                    Repr::Pair(..) => {
                        // Its number of values after where it is.
                        self.asm.mov(M::RHS, M::LEN);
                        let (to, _) = self.place(place, M::TO);
                        self.store_pair(Self::slice_pair(), to);
                        return;
                    }
                    Repr::Scalar(_) | Repr::Aggregate => Scalar::Pointer,
                }
            }
            Rvalue::Len(of) => {
                let ty = mir.place_ty(program, of);
                if let Some(len) = program.array_len(ty) {
                    self.asm.mov_imm(M::LHS, len);
                } else {
                    self.place(of, M::FROM);
                    self.asm.mov(M::LHS, M::LEN);
                }
                Scalar::Int(IntType::Usize)
            }
            Rvalue::Erase { operand, ty } => {
                let (Operand::Copy(reference) | Operand::Move(reference)) = operand else {
                    unreachable!("a reference made a `dyn`'s is no constant");
                };
                let pointee = program.pointee(mir.place_ty(program, reference));
                if let Some(slot) = program.upcast_slot(pointee, ty) {
                    self.pair(operand, [M::LHS, M::TABLE]);
                    self.asm.slot(Symbols::slot_offset(slot));
                    self.asm.mov(M::RHS, M::TO);
                } else {
                    let table = self.symbols.table(program, program.vtable(pointee, ty));
                    self.operand(operand, M::LHS);
                    self.asm.address_of(M::RHS, SymbolRef::Datum(table));
                }
                let (to, _) = self.place(place, M::TO);
                let table = Scalar::Int(IntType::Usize);
                self.store_pair([(Scalar::Pointer, M::LHS), (table, M::RHS)], to);
                return;
            }
            // Where the closure is, and its table.
            Rvalue::Own { place: closure, ty } => {
                let closure_ty = mir.place_ty(program, closure);
                let table = self.symbols.table(program, program.vtable(closure_ty, ty));
                let (mem, _) = self.place(closure, M::FROM);
                self.asm.address(M::LHS, mem);
                self.asm.address_of(M::RHS, SymbolRef::Datum(table));
                let (to, _) = self.place(place, M::TO);
                let table = Scalar::Int(IntType::Usize);
                self.store_pair([(Scalar::Pointer, M::LHS), (table, M::RHS)], to);
                return;
            }
            Rvalue::Pointer(operand) | Rvalue::Cast(operand) | Rvalue::FromAddress(operand) => {
                let ty = mir.place_ty(program, place);
                if let Repr::Pair(..) = program.repr(ty) {
                    self.write(place, 0, ty, operand);
                    return;
                }
                match operand {
                    // The first word of a reference of two.
                    Operand::Copy(from) | Operand::Move(from)
                        if matches!(program.repr(mir.place_ty(program, from)), Repr::Pair(..)) =>
                    {
                        let (from, _) = self.place(from, M::FROM);
                        self.load_scalar(Scalar::Pointer, M::LHS, from);
                        Scalar::Pointer
                    }
                    _ => self.operand(operand, M::LHS),
                }
            }
            Rvalue::Parts { pointer, len } => {
                self.operand(pointer, M::LHS);
                self.operand(len, M::RHS);
                let (to, _) = self.place(place, M::TO);
                self.store_pair(Self::slice_pair(), to);
                return;
            }
            // A pointer is its address.
            Rvalue::Address(operand) => {
                self.operand(operand, M::LHS);
                Scalar::Int(IntType::Usize)
            }
            // The bytes between them, a whole number of values, divided by a value's.
            Rvalue::Distance { pointer, origin } => {
                let (Operand::Copy(of) | Operand::Move(of)) = pointer else {
                    unreachable!("a pointer is no constant");
                };
                let pointee = program.pointee(mir.place_ty(program, of));
                self.operand(pointer, M::LHS);
                self.operand(origin, M::RHS);
                self.asm.distance(program.stride(pointee));
                Scalar::Int(IntType::Isize)
            }
            // Moved by its count of values.
            Rvalue::Offset {
                step,
                pointer,
                count,
            } => {
                let (Operand::Copy(of) | Operand::Move(of)) = pointer else {
                    unreachable!("a pointer is no constant");
                };
                let pointee = program.pointee(mir.place_ty(program, of));
                self.operand(pointer, M::LHS);
                self.operand(count, M::RHS);
                self.asm.step(step, M::LHS, M::RHS, program.stride(pointee));
                Scalar::Pointer
            }
            Rvalue::MeasureOf {
                measure,
                pointer,
                ty,
            } => {
                let [_, (_, second)] = self.pair(pointer, [M::LHS, M::RHS]);
                match (program.second_word(ty), measure) {
                    (SecondWord::Count(elem), Measure::Size) => {
                        self.asm.multiple(second, elem.size);
                    }
                    (SecondWord::Count(elem), Measure::Align) => {
                        self.asm.mov_imm(M::LHS, elem.align);
                    }
                    (SecondWord::Table, measure) => {
                        let offset = match measure {
                            Measure::Size => Symbols::SIZE,
                            Measure::Align => Symbols::ALIGN,
                        };
                        let word = Mem {
                            base: second,
                            offset,
                        };
                        self.load_scalar(Scalar::Int(IntType::Usize), M::LHS, word);
                    }
                }
                Scalar::Int(IntType::Usize)
            }
            Rvalue::LendConstant { .. } => {
                unreachable!("a body that runs names what each constant computed")
            }
            Rvalue::Lend(global) => {
                let datum = self.symbols.global(program, global);
                self.asm.address_of(M::LHS, SymbolRef::Datum(datum));
                Scalar::Pointer
            }
            Rvalue::Measure { measure, ty } => {
                let layout = program.layout(ty);
                let layout = layout.expect("a type of a checked body has its layout");
                self.asm.mov_imm(
                    M::LHS,
                    match measure {
                        Measure::Size => layout.size,
                        Measure::Align => layout.align,
                    },
                );
                Scalar::Int(IntType::Usize)
            }
            Rvalue::Unsize(reference) => {
                let (Operand::Copy(array) | Operand::Move(array)) = reference else {
                    unreachable!("a reference to an array is no constant");
                };
                let array = program.pointee(mir.place_ty(program, array));
                self.operand(reference, M::LHS);
                let len = program.array_len(array);
                let len = len.expect("an array states its number of values");
                self.asm.mov_imm(M::RHS, len);
                let (to, _) = self.place(place, M::TO);
                self.store_pair(Self::slice_pair(), to);
                return;
            }
        };
        let (to, _) = self.place(place, M::TO);
        self.store_scalar(scalar, M::LHS, to);
    }

    /// A reference to a slice as `LHS` and `RHS` hold it: where it is, and its number of
    /// values.
    const fn slice_pair() -> [(Scalar, M::Reg); 2] {
        [
            (Scalar::Pointer, M::LHS),
            (Scalar::Int(IntType::Usize), M::RHS),
        ]
    }

    /// `LHS = LHS` of the type `from` as one of `to`, or whether it fits, as
    /// `conversion` says: the result as it is held.
    fn convert(
        &mut self,
        conversion: Conversion,
        from: ConvertTy,
        to: ConvertTy,
        node: NodeId,
    ) -> Scalar {
        let from = from.number();
        let is_checked = match (from, to.number()) {
            _ if to == ConvertTy::Char => true,
            (NumberType::Int(from), NumberType::Int(to)) => !Self::holds(to, from),
            (NumberType::Float(_), NumberType::Int(_)) => true,
            (NumberType::Float(FloatType::F64), NumberType::Float(FloatType::F32)) => true,
            (_, NumberType::Float(_)) => false,
        };
        match conversion {
            Conversion::Fits if is_checked => {
                let (unfit, done) = (self.asm.code_mut().label(), self.asm.code_mut().label());
                self.asm.fits(from, to, unfit);
                self.asm.mov_imm(M::LHS, 1);
                self.asm.branch(done);
                self.asm.code_mut().bind(unfit);
                self.asm.mov_imm(M::LHS, 0);
                self.asm.code_mut().bind(done);
                return Scalar::Bool;
            }
            Conversion::Fits => {
                self.asm.mov_imm(M::LHS, 1);
                return Scalar::Bool;
            }
            Conversion::Exact if is_checked => {
                let kind = match to {
                    ConvertTy::Char => PanicKind::NotChar,
                    ConvertTy::Number(_) => PanicKind::Overflow,
                };
                let mut site = self.buffers.checks.at(node);
                let unfit = site.label(self.asm.code_mut(), kind);
                self.asm.fits(from, to, unfit);
            }
            Conversion::Exact => {}
            Conversion::Wrapping => debug_assert!(
                matches!(
                    (from, to.number()),
                    (NumberType::Int(_), NumberType::Int(_))
                ),
                "`wrapping_from` takes integers alone, as it is checked"
            ),
        }
        let ConvertTy::Number(to) = to else {
            return Scalar::Char;
        };
        match (from, to) {
            (NumberType::Int(_), NumberType::Int(to)) => {
                // A number that fits is held as `to` holds it already; one that wraps keeps
                // the low bits.
                if conversion == Conversion::Wrapping && to.bits() < 64 {
                    self.asm.extend(to, M::LHS);
                }
                Scalar::Int(to)
            }
            (NumberType::Int(from), NumberType::Float(to)) => {
                self.asm.int_to_float(from, to);
                Scalar::Float(to)
            }
            (NumberType::Float(from), NumberType::Int(to)) => {
                self.asm.float_to_int(from, to);
                Scalar::Int(to)
            }
            (NumberType::Float(from), NumberType::Float(to)) => {
                if from != to {
                    self.asm.float_to_float(from, to);
                }
                Scalar::Float(to)
            }
        }
    }

    /// Whether every number of `from` is one of `to`.
    const fn holds(to: IntType, from: IntType) -> bool {
        match (from.signedness(), to.signedness()) {
            (Signedness::Signed, Signedness::Signed)
            | (Signedness::Unsigned, Signedness::Unsigned) => to.bits() >= from.bits(),
            (Signedness::Unsigned, Signedness::Signed) => to.bits() > from.bits(),
            (Signedness::Signed, Signedness::Unsigned) => false,
        }
    }

    /// The end of a block, written at `node`.
    fn terminator(&mut self, terminator: Terminator, node: NodeId) -> Result<(), CodegenError> {
        let Self { program, mir, .. } = *self;
        match terminator {
            // A drop that is left ends a value whose type has nothing to run.
            Terminator::Goto(block) | Terminator::Drop { next: block, .. } => self.goto(block),
            Terminator::Switch {
                value,
                cases,
                otherwise,
            } => {
                self.operand(value, M::LHS);
                for case in mir.cases(cases) {
                    self.asm
                        .branch_if_equal(case.value, self.block(case.target));
                }
                self.goto(otherwise);
            }
            Terminator::Call {
                callee,
                args,
                dest,
                next,
            } => {
                let program = self.program;
                let intrinsic = match callee {
                    Callee::Instance(called) => program.intrinsic_of(called),
                    _ => None,
                };
                match intrinsic {
                    Some(
                        intrinsic @ (Intrinsic::Syscall | Intrinsic::Clone | Intrinsic::CloneChild),
                    ) => {
                        let run = match (intrinsic, callee) {
                            (
                                Intrinsic::Clone | Intrinsic::CloneChild,
                                Callee::Instance(callee),
                            ) => Some(Symbols::runtime(program, callee, intrinsic)?),
                            _ => None,
                        };
                        self.syscall(mir.operands(args), dest, run)?;
                    }
                    Some(Intrinsic::ThreadEntry) => {
                        let Callee::Instance(callee) = callee else {
                            unreachable!("an intrinsic is an instance");
                        };
                        let run = Symbols::runtime(program, callee, Intrinsic::ThreadEntry)?;
                        self.thread_entry(dest, run)?;
                    }
                    Some(Intrinsic::StartData) => self.start_data(dest),
                    Some(
                        fixed @ (Intrinsic::RandomWord
                        | Intrinsic::FaultEntry
                        | Intrinsic::SignalReturn),
                    ) => {
                        let word = match fixed {
                            Intrinsic::RandomWord => Intrinsic::FIXED_WORD,
                            _ => 0,
                        };
                        self.asm.mov_imm(M::LHS, word);
                        let (to, ty) = self.place(dest, M::TO);
                        self.store_scalar(self.scalar(ty), M::LHS, to);
                    }
                    Some(
                        atomic @ (Intrinsic::AtomicLoad
                        | Intrinsic::AtomicStore
                        | Intrinsic::AtomicSwap
                        | Intrinsic::AtomicCompareSwap),
                    ) => self.atomic(atomic, mir.operands(args), dest),
                    _ => self.call(callee, mir.operands(args), dest)?,
                }
                self.goto(next);
            }
            Terminator::Assert { cond, kind, next } => {
                self.operand(cond, M::LHS);
                let mut site = self.buffers.checks.at(node);
                let failed = site.label(self.asm.code_mut(), kind);
                self.asm.branch_if_zero(failed);
                self.goto(next);
            }
            Terminator::Return => {
                let result = Mir::RESULT;
                let Home::Direct(at) = self.frame.home(result) else {
                    unreachable!("the result is no parameter");
                };
                let ty = mir.locals[result].ty;
                match program.repr(ty) {
                    Repr::Scalar(Scalar::Float(float)) => {
                        self.load_scalar(Scalar::Float(float), M::LHS, Self::slot(at));
                        self.asm.float_to_result(float);
                    }
                    Repr::Scalar(scalar) => self.load_scalar(scalar, M::RESULTS[0], Self::slot(at)),
                    Repr::Pair(first, second) => {
                        self.load_scalar(first, M::RESULTS[0], Self::slot(at));
                        self.load_scalar(second, M::RESULTS[1], Self::second(Self::slot(at)));
                    }
                    Repr::Aggregate => {
                        // To where the caller asked for it, when nothing more reads this
                        // frame.
                        let to = self.frame.result();
                        let to = to.expect("a struct is returned to an address");
                        self.asm.address(M::FROM, Self::slot(at));
                        self.load_word(M::TO, Self::slot(to));
                        self.asm.copy(self.size(ty));
                    }
                }
                self.asm.leave();
            }
        }
        Ok(())
    }

    /// `start_data`: where the words are that the program's start wrote.
    fn start_data(&mut self, dest: Place) {
        let words = self.symbols.start_data();
        self.asm.address_of(M::RESULTS[0], SymbolRef::Datum(words));
        let (to, _) = self.place(dest, M::TO);
        self.store_scalar(Scalar::Pointer, M::RESULTS[0], to);
    }

    /// `thread_entry`: where a thread starts that runs `run`.
    fn thread_entry(&mut self, dest: Place, run: InstanceId) -> Result<(), CodegenError> {
        if self.system == System::Linux {
            return Err(CodegenError::NoThreadEntry {
                caller: self.instance,
            });
        }
        let entry = self.symbols.function(Item::ThreadEntry(run));
        self.asm.address_of(M::LHS, SymbolRef::Function(entry));
        let (to, _) = self.place(dest, M::TO);
        self.store_scalar(Scalar::Int(IntType::Usize), M::LHS, to);
        Ok(())
    }

    /// `atomic_load`, or another of the four, of `args`, whose first is where.
    fn atomic(&mut self, atomic: Intrinsic, args: &[Operand], dest: Place) {
        self.operand(args[0], M::TO);
        match atomic {
            Intrinsic::AtomicLoad => self.asm.atomic_load(),
            Intrinsic::AtomicStore => {
                self.operand(args[1], M::LHS);
                self.asm.atomic_store();
                return;
            }
            Intrinsic::AtomicSwap => {
                self.operand(args[1], M::LHS);
                self.asm.atomic_swap();
            }
            _ => {
                self.operand(args[1], M::LHS);
                self.operand(args[2], M::RHS);
                self.asm.atomic_compare_swap();
            }
        }
        let (to, ty) = self.place(dest, M::TO);
        self.store_scalar(self.scalar(ty), M::LHS, to);
    }

    /// A system call of Linux, whose result goes where `dest` is. The other systems are asked
    /// through their libraries alone. A call that starts a thread or a child runs `run`
    /// in it.
    fn syscall(
        &mut self,
        args: &[Operand],
        dest: Place,
        run: Option<InstanceId>,
    ) -> Result<(), CodegenError> {
        if self.system != System::Linux {
            return Err(CodegenError::NoSyscall {
                caller: self.instance,
            });
        }
        let (number, words) = args.split_first().expect("a system call has a number");
        for (reg, &word) in M::SYSCALL_WORDS.into_iter().zip(words) {
            self.operand(word, reg);
        }
        self.operand(*number, M::SYSCALL_NUMBER);
        self.asm.syscall();
        if let Some(run) = run {
            let run = self.symbols.function(Item::Instance(run));
            self.asm.run_thread(SymbolRef::Function(run));
        }
        let (to, _) = self.place(dest, M::TO);
        self.store_scalar(Scalar::Int(IntType::Isize), M::RESULTS[0], to);
        Ok(())
    }

    /// A call: every argument where it travels, then the result where `dest` is.
    fn call(&mut self, callee: Callee, args: &[Operand], dest: Place) -> Result<(), CodegenError> {
        let program = self.program;
        let is_extern = matches!(callee, Callee::Instance(callee) if program.is_extern(callee));
        let (target, (params, ret)) = match callee {
            Callee::Instance(callee) => {
                let target = match self.symbols.callee(program, callee, self.system)? {
                    SymbolRef::Function(function) => Target::Function(function),
                    SymbolRef::Import(import) => Target::Import(import),
                    SymbolRef::Datum(_) => unreachable!("a call reaches a function"),
                };
                (target, program.signature_types(callee))
            }
            Callee::Virtual { params, ret, slot } => {
                (Target::Slot(slot), (program.ty_list(params), ret))
            }
            Callee::Item { .. } | Callee::Fn(_) => {
                unreachable!("a call of a body that runs is of its instance")
            }
        };
        let convention = match target {
            Target::Import(_) => {
                M::external(self.system).expect("an import is of a library that is linked")
            }
            Target::Function(_) | Target::Slot(_) => M::HYPE,
        };
        let variadic = index::from_usize(args.len() - params.len());
        self.buffers
            .arguments
            .assign(program, params, &convention, variadic);
        for (nth, &operand) in args.iter().enumerate() {
            // A value on the stack takes its own bytes, which an external function's rule
            // may pack.
            let (value, loc, width) = match self.buffers.arguments.args()[nth] {
                Arg::None => continue,
                Arg::Pair([(_, first), (_, second)]) => {
                    let regs =
                        [(first, M::LHS), (second, M::RHS)].map(|(loc, scratch)| match loc {
                            ArgLoc::Integer(nth) => convention.integers[usize::from(nth)],
                            ArgLoc::Float(..) | ArgLoc::Stack(_) => scratch,
                        });
                    self.pair(operand, regs);
                    for (loc, reg) in [first, second].into_iter().zip(regs) {
                        if let ArgLoc::Stack(offset) = loc {
                            self.asm
                                .store(Width::X, reg, Self::slot(Self::in_frame(offset)));
                        }
                    }
                    continue;
                }
                Arg::Scalar(scalar, loc) => {
                    let value = match loc {
                        ArgLoc::Integer(nth) => convention.integers[usize::from(nth)],
                        ArgLoc::Float(..) | ArgLoc::Stack(_) => M::LHS,
                    };
                    // A function of a table is given the first word of the reference to the
                    // `dyn`, or of the `fn`: where its closure is, which it takes by
                    // reference or as its own copy.
                    if nth == 0
                        && let Target::Slot(_) = target
                    {
                        self.pair(operand, [value, M::TABLE]);
                    } else {
                        self.operand(operand, value);
                    }
                    (value, loc, Width::of(scalar.size()))
                }
                Arg::Variadic(ArgLoc::Integer(nth)) => {
                    let scalar = self.operand(operand, M::LHS);
                    self.asm.mov(convention.integers[usize::from(nth)], M::LHS);
                    if let Scalar::Float(ty) = scalar {
                        self.asm.float_to_argument(nth, ty);
                    }
                    continue;
                }
                Arg::Variadic(loc) => {
                    let scalar = self.operand(operand, M::LHS);
                    (M::LHS, loc, Width::of(scalar.size()))
                }
                Arg::Copied {
                    copy_at,
                    size,
                    pointer,
                } => {
                    let copy = Self::slot(self.frame.copies() + Self::in_frame(copy_at));
                    self.operand_address(operand);
                    self.asm.address(M::TO, copy);
                    self.asm.copy(size);
                    let value = match pointer {
                        ArgLoc::Integer(nth) => convention.integers[usize::from(nth)],
                        ArgLoc::Float(..) | ArgLoc::Stack(_) => M::LHS,
                    };
                    self.asm.address(value, copy);
                    (value, pointer, Width::X)
                }
            };
            match loc {
                ArgLoc::Integer(_) => {}
                ArgLoc::Float(nth, ty) => self.asm.float_to_argument(nth, ty),
                ArgLoc::Stack(offset) => {
                    self.asm
                        .store(width, value, Self::slot(Self::in_frame(offset)));
                }
            }
        }

        let result = program.repr(ret);
        if result == Repr::Aggregate {
            // The callee writes the result there as it returns, when it reads nothing more.
            let (to, _) = self.place(dest, M::RESULT_ADDRESS);
            self.asm.address(M::RESULT_ADDRESS, to);
        }
        match target {
            Target::Function(function) => self.asm.call(SymbolRef::Function(function)),
            Target::Import(import) => self.asm.call_import(import),
            // The table's address, the second word of the first argument, then the distance
            // in its slot to the function, added to it.
            Target::Slot(slot) => {
                self.pair(args[0], [M::LHS, M::TABLE]);
                self.asm.call_slot(Symbols::slot_offset(slot));
            }
        }
        let scalar = match result {
            Repr::Scalar(scalar) => scalar,
            Repr::Pair(first, second) => {
                let (to, _) = self.place(dest, M::TO);
                self.store_pair([(first, M::RESULTS[0]), (second, M::RESULTS[1])], to);
                return Ok(());
            }
            Repr::Aggregate => return Ok(()),
        };
        let value = match scalar {
            Scalar::Unit => return Ok(()),
            Scalar::Float(ty) => {
                self.asm.float_from_result(ty);
                M::LHS
            }
            Scalar::Int(ty) if is_extern && ty.bits() < 64 => {
                // Foreign code leaves the bits above a result's type unspecified.
                self.asm.extend(ty, M::RESULTS[0]);
                M::RESULTS[0]
            }
            Scalar::Int(_) | Scalar::Bool | Scalar::Char | Scalar::Pointer => M::RESULTS[0],
        };
        let (to, _) = self.place(dest, M::TO);
        self.store_scalar(scalar, value, to);
        Ok(())
    }
}

/// What a call jumps to.
#[derive(Debug, Clone, Copy)]
enum Target {
    Function(FunctionId),
    /// A function of the system's library.
    Import(ImportId),
    /// The function in this slot of the table that the second word of the first argument, a
    /// reference to a `dyn`, is the address of.
    Slot(u32),
}
