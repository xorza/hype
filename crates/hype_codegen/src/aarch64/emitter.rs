use alloc::vec::Vec;

use hype_collections::index;
use hype_link::{FunctionId, ImportId, SymbolRef};
use hype_sema::{
    BinOp, BlockId, Callee, Conversion, ConvertTy, InstanceId, Intrinsic, LocalId, Measure, Mir,
    Operand, PanicKind, Place, Program, Projection, Repr, Rvalue, Scalar, SecondWord, Statement,
    Step, Terminator, TyId, UnOp, Value,
};
use hype_syntax::{FloatType, IntType, NodeId, NumberType, Signedness};

use crate::aarch64::arguments::{Arg, ArgLoc, Arguments, Convention};
use crate::aarch64::assembler::{Assembler, Label};
use crate::aarch64::frame::{Frame, Home};
use crate::aarch64::inst::{
    BinaryOp, Cond, Extension, FloatOp, FloatSize, ImmOp, Inst, LoadKind, MulAddOp, Width,
};
use crate::aarch64::reg::{FpReg, Reg};
use crate::aarch64::runtime::System;
use crate::aarch64::symbols::{Item, Symbols};
use crate::error::CodegenError;

/// Writes the code of one function from its `Mir`, in one pass: a statement loads its
/// operands from their slots into `x9` and `x10`, computes, and stores the result, as
/// Ghuloum's compiler keeps every value on the stack. `x16` holds the address written to and
/// `x17` the address read from, where an instruction does not reach one from the stack
/// pointer, or a reference holds it. `x11` holds an offset past an instruction's reach, and
/// `x12` to `x14` what an index of an array or a slice needs on the way to a place.
#[derive(Debug)]
pub(crate) struct Emitter<'a> {
    pub(crate) program: &'a Program,
    pub(crate) instance: InstanceId,
    pub(crate) mir: &'a Mir,
    pub(crate) frame: &'a Frame,
    pub(crate) asm: &'a mut Assembler,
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
    checks: Vec<Check>,
}

/// A check that failed: the code after the function's last block that panics for it.
#[derive(Debug, Clone, Copy)]
struct Check {
    kind: PanicKind,
    /// The operation that is checked.
    node: NodeId,
    label: Label,
}

/// An address: a register and a number of bytes above it. Above the stack pointer they are
/// inside the frame, below 2^24; above another register, inside a value, whose size is
/// bounded.
#[derive(Debug, Clone, Copy)]
struct Mem {
    base: Reg,
    offset: u64,
}

impl Buffers {
    /// The buffer a frame is laid out with.
    pub(crate) const fn arguments(&mut self) -> &mut Arguments {
        &mut self.arguments
    }
}

impl Emitter<'_> {
    /// How far apart the stack's pages are touched as a frame grows: the smallest page an
    /// aarch64 kernel runs, so no step is over the pages that guard the stack's end.
    const PROBE_STEP: u32 = 4096;
    /// The bytes the caller's frame pointer and the address to return to take.
    const RECORD_SIZE: u32 = 16;
    /// The most bytes of a struct copied by an instruction for each 8 of them; a longer one
    /// is copied by a loop.
    const COPY_UNROLLED_MAX: u64 = 64;

    /// The operands of an operation and its result.
    const LHS: Reg = Reg::X9;
    const RHS: Reg = Reg::X10;
    const TEMP: Reg = Reg::X11;
    /// The address written to, and the address read from.
    const TO: Reg = Reg::X16;
    const FROM: Reg = Reg::X17;
    /// A position of an array or a slice, the distance between two of its values, and the
    /// number of values of the slice a place is, once it reaches one.
    const INDEX: Reg = Reg::X12;
    const STRIDE: Reg = Reg::X14;
    const LEN: Reg = Reg::X13;

    pub(crate) fn emit(mut self) -> Result<(), CodegenError> {
        let Self { program, mir, .. } = self;
        self.buffers.blocks.clear();
        self.buffers.checks.clear();
        for _ in mir.blocks.ids() {
            let label = self.asm.label();
            self.buffers.blocks.push(label);
        }

        self.prologue();
        for (id, block) in mir.blocks.ids().zip(&mir.blocks) {
            self.buffers.current = id.index();
            self.asm.bind(self.block(id));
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

        // Each check's failure: the line it prints, then the routine that never returns.
        for nth in 0..self.buffers.checks.len() {
            let Check { kind, node, label } = self.buffers.checks[nth];
            self.asm.bind(label);
            let at = program.location(program.instance(self.instance).def, node);
            let line = self.symbols.panic_line(program, kind, at);
            self.asm.address_of(Reg::X0, SymbolRef::Datum(line.datum));
            self.asm.mov_imm(Reg::X1, u64::from(line.len));
            let panic = self.symbols.function(Item::Panic);
            self.asm.jump(SymbolRef::Function(panic));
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
        self.asm.push(Inst::StpPre {
            rt: Reg::FP,
            rt2: Reg::LR,
            base: Reg::SP,
            offset: -16,
        });
        self.asm.offset(ImmOp::Add, Reg::FP, Reg::SP, 0);
        self.grow();
        if let Some(result) = self.frame.result() {
            self.store(Width::X, Reg::X8, Self::slot(result));
        }

        let (params, _) = program.signature_types(self.instance);
        self.buffers
            .arguments
            .assign(program, params, Convention::Aapcs, 0);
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
                        self.asm.mov_imm(Self::LHS, layout.align);
                        self.store(Width::X, Self::LHS, to);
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
    fn param(&mut self, size: u64, loc: ArgLoc, to: Mem) {
        let value = match loc {
            ArgLoc::Gp(reg) => reg,
            ArgLoc::Fp(reg, size) => {
                self.asm.push(Inst::FmovFromFp {
                    size,
                    rd: Self::LHS,
                    rn: reg,
                });
                Self::LHS
            }
            ArgLoc::Stack(offset) => {
                // Above this frame and the two registers saved over it.
                let offset = u64::from(Self::in_frame(offset) + Self::RECORD_SIZE);
                let base = Reg::FP;
                self.load(LoadKind::X, Self::LHS, Mem { base, offset });
                Self::LHS
            }
        };
        self.store(Width::of(size), value, to);
    }

    /// Moves the stack pointer down by the frame's size, and writes to every page on the way
    /// where that is more than one: the write that leaves the stack is in the pages that
    /// guard its end, and ends the program, where a step over them would write to another
    /// mapping.
    fn grow(&mut self) {
        let size = self.frame.size();
        if size == 0 {
            return;
        }
        if size + Self::RECORD_SIZE <= Self::PROBE_STEP {
            // The two registers saved are a write at the top of this page's worth.
            self.asm.offset(ImmOp::Sub, Reg::SP, Reg::SP, size);
            return;
        }
        let touch = Inst::Store {
            width: Width::X,
            rt: Reg::ZR,
            base: Reg::SP,
            offset: 0,
        };
        let (steps, rest) = (size / Self::PROBE_STEP, size % Self::PROBE_STEP);
        if steps > 0 {
            let counter = Self::TO;
            self.asm.mov_imm(counter, u64::from(steps));
            let step = self.asm.label();
            self.asm.bind(step);
            self.asm
                .offset(ImmOp::Sub, Reg::SP, Reg::SP, Self::PROBE_STEP);
            self.asm.push(touch);
            self.asm.push(Inst::Imm {
                op: ImmOp::Subs,
                rd: counter,
                rn: counter,
                imm: 1,
            });
            self.asm.branch_if(Cond::Ne, step);
        }
        if rest > 0 {
            self.asm.offset(ImmOp::Sub, Reg::SP, Reg::SP, rest);
            self.asm.push(touch);
        }
    }

    /// Where the second scalar of a pair at `mem` is: inside the pair, whose size is two
    /// words.
    const fn second(mem: Mem) -> Mem {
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
    fn slot(offset: u32) -> Mem {
        let base = Reg::SP;
        let offset = u64::from(offset);
        Mem { base, offset }
    }

    /// The offset of an address where a load or a store of `width` takes it as it is.
    fn scaled(mem: Mem, width: Width) -> Option<u32> {
        let offset = u32::try_from(mem.offset).ok();
        offset.filter(|&offset| Inst::is_scaled(offset, width))
    }

    /// A load from an address. Where the instruction does not reach it, the register loaded
    /// holds the address first.
    fn load(&mut self, kind: LoadKind, rt: Reg, mem: Mem) {
        let (base, offset) = if let Some(offset) = Self::scaled(mem, kind.width()) {
            (mem.base, offset)
        } else {
            self.address(rt, mem);
            (rt, 0)
        };
        self.asm.push(Inst::Load {
            kind,
            rt,
            base,
            offset,
        });
    }

    /// A store to an address. Where the instruction does not reach it, `x16` holds the
    /// address first.
    fn store(&mut self, width: Width, rt: Reg, mem: Mem) {
        let (base, offset) = if let Some(offset) = Self::scaled(mem, width) {
            (mem.base, offset)
        } else {
            assert_ne!(rt, Self::TO, "the address would replace the value");
            self.address(Self::TO, mem);
            (Self::TO, 0)
        };
        self.asm.push(Inst::Store {
            width,
            rt,
            base,
            offset,
        });
    }

    /// `rd` is an address. An offset past what an `add` reaches is of a value the frame does
    /// not hold, so above another register than the stack pointer, and goes through `x11`.
    fn address(&mut self, rd: Reg, mem: Mem) {
        let Mem { base, offset } = mem;
        match u32::try_from(offset)
            .ok()
            .filter(|&offset| offset < Inst::IMM_END)
        {
            Some(0) if base == rd => {}
            Some(offset) => self.asm.offset(ImmOp::Add, rd, base, offset),
            None => {
                assert_ne!(base, Reg::SP, "a frame is inside an `add`'s reach");
                self.asm.mov_imm(Self::TEMP, offset);
                self.asm.binary(BinaryOp::Add, rd, base, Self::TEMP);
            }
        }
    }

    /// Where a place is, and the type of what it holds. `scratch` holds the address of what
    /// a reference on the way refers to, of a struct that is a parameter, which is in its
    /// caller's copy, and of a value of an array; `x13` the number of values of a slice the
    /// place is. Each index is inside what it indexes, as the `Assert` before it holds.
    fn place(&mut self, place: Place, scratch: Reg) -> (Mem, TyId) {
        let Self { program, mir, .. } = *self;
        let mut mem = match self.frame.home(place.local) {
            Home::Direct(at) => Self::slot(at),
            Home::Indirect(at) => {
                self.load(LoadKind::X, scratch, Self::slot(at));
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
                        self.load(LoadKind::X, Self::LEN, Self::second(mem));
                    }
                    ty = program.pointee(ty);
                    self.load(LoadKind::X, scratch, mem);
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
                    self.load(LoadKind::X, Self::LEN, self.local_slot(end));
                    let len = Self::LEN;
                    self.asm.binary(BinaryOp::Sub, len, len, Self::INDEX);
                    ty = mir.place_ty(program, place);
                }
            }
        }
        (mem, ty)
    }

    /// The address `scratch` holds of the value of the type `elem` at the position a local
    /// holds, `x12` after, of the array or the slice at `mem`.
    fn advance(&mut self, mem: Mem, position: LocalId, elem: TyId, scratch: Reg) -> Mem {
        self.load(LoadKind::X, Self::INDEX, self.local_slot(position));
        self.address(scratch, mem);
        self.asm.mov_imm(Self::STRIDE, self.program.stride(elem));
        self.asm.push(Inst::MulAdd {
            op: MulAddOp::Madd,
            rd: scratch,
            rn: Self::INDEX,
            rm: Self::STRIDE,
            ra: scratch,
        });
        Mem {
            base: scratch,
            offset: 0,
        }
    }

    /// The slot of a local that is no parameter: an index's position.
    fn local_slot(&self, local: LocalId) -> Mem {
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
    fn load_scalar(&mut self, scalar: Scalar, rt: Reg, mem: Mem) {
        let extension = match scalar {
            Scalar::Unit => return,
            Scalar::Int(ty) => Self::extension(ty),
            Scalar::Bool | Scalar::Char | Scalar::Float(_) | Scalar::Pointer => Extension::Zero,
        };
        self.load(LoadKind::of(scalar.size(), extension), rt, mem);
    }

    fn store_scalar(&mut self, scalar: Scalar, rt: Reg, mem: Mem) {
        if scalar != Scalar::Unit {
            self.store(Width::of(scalar.size()), rt, mem);
        }
    }

    /// `rt` holds an operand that is a scalar, which is returned.
    fn operand(&mut self, operand: Operand, rt: Reg) -> Scalar {
        match operand {
            Operand::Const(value) => {
                let value = self.program.value(value);
                if value.scalar() != Scalar::Unit {
                    self.asm.mov_imm(rt, value.bits());
                }
                value.scalar()
            }
            Operand::Global(_) => unreachable!("a comptime value of bytes fits no register"),
            Operand::Copy(place) | Operand::Move(place) => {
                let (mem, ty) = self.place(place, Self::FROM);
                let scalar = self.scalar(ty);
                self.load_scalar(scalar, rt, mem);
                scalar
            }
        }
    }

    /// `regs` hold the two scalars of an operand that is a pair, and are returned with what
    /// each holds.
    fn pair(&mut self, operand: Operand, regs: [Reg; 2]) -> [(Scalar, Reg); 2] {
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
            Operand::Global(_) => unreachable!("a comptime value of bytes is no pair"),
            Operand::Copy(place) | Operand::Move(place) => {
                let (mem, ty) = self.place(place, Self::FROM);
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
    fn store_pair(&mut self, regs: [(Scalar, Reg); 2], to: Mem) {
        let [(first, first_reg), (second, second_reg)] = regs;
        self.store_scalar(first, first_reg, to);
        self.store_scalar(second, second_reg, Self::second(to));
    }

    /// `x17` holds the address of an operand that is a struct.
    fn operand_address(&mut self, operand: Operand) {
        match operand {
            Operand::Const(_) => unreachable!("a struct is no constant"),
            Operand::Global(global) => {
                let datum = self.symbols.global(self.program, global);
                self.asm.address_of(Self::FROM, SymbolRef::Datum(datum));
            }
            Operand::Copy(place) | Operand::Move(place) => {
                let (mem, _) = self.place(place, Self::FROM);
                self.address(Self::FROM, mem);
            }
        }
    }

    /// Writes an operand of the type `ty` to a place, `inside` bytes into it.
    fn write(&mut self, place: Place, inside: u64, ty: TyId, operand: Operand) {
        let to = |emitter: &mut Self| {
            let (Mem { base, offset }, _) = emitter.place(place, Self::TO);
            // Inside the value, whose size is bounded.
            let offset = offset + inside;
            Mem { base, offset }
        };
        match self.program.repr(ty) {
            Repr::Scalar(scalar) => {
                self.operand(operand, Self::LHS);
                let to = to(self);
                self.store_scalar(scalar, Self::LHS, to);
            }
            Repr::Pair(..) => {
                let regs = self.pair(operand, [Self::LHS, Self::RHS]);
                let to = to(self);
                self.store_pair(regs, to);
            }
            Repr::Aggregate => {
                self.operand_address(operand);
                let to = to(self);
                self.address(Self::TO, to);
                self.copy(self.size(ty));
            }
        }
    }

    fn size(&self, ty: TyId) -> u64 {
        let layout = self.program.layout(ty);
        layout
            .expect("a type of a checked body has its layout")
            .size
    }

    /// Copies `size` bytes from the address in `x17` to the one in `x16`, which do not
    /// overlap unless they are equal. Both registers, `x9` and `x10` are lost.
    fn copy(&mut self, size: u64) {
        let (to, from, data) = (Self::TO, Self::FROM, Self::RHS);
        let chunk = |emitter: &mut Self, width: Width, offset: u32| {
            let (kind, rt) = (
                LoadKind::of(u64::from(width.bytes()), Extension::Zero),
                data,
            );
            let base = from;
            emitter.asm.push(Inst::Load {
                kind,
                rt,
                base,
                offset,
            });
            let base = to;
            emitter.asm.push(Inst::Store {
                width,
                rt,
                base,
                offset,
            });
        };
        let (words, rest) = (size / 8, size % 8);
        // Where the bytes after the words start, from the two addresses.
        let mut offset = 0;
        if size <= Self::COPY_UNROLLED_MAX {
            for _ in 0..words {
                chunk(self, Width::X, offset);
                offset += 8;
            }
        } else {
            let (counter, step) = (Self::LHS, self.asm.label());
            self.asm.mov_imm(counter, words);
            self.asm.bind(step);
            chunk(self, Width::X, 0);
            for (op, rd) in [(ImmOp::Add, from), (ImmOp::Add, to), (ImmOp::Subs, counter)] {
                let (rn, imm) = (rd, if rd == counter { 1 } else { 8 });
                self.asm.push(Inst::Imm { op, rd, rn, imm });
            }
            self.asm.branch_if(Cond::Ne, step);
        }
        for width in [Width::W, Width::H, Width::B] {
            if rest & u64::from(width.bytes()) != 0 {
                chunk(self, width, offset);
                offset += width.bytes();
            }
        }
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
            // The tag, then the variant's fields: the bytes of the others stay as they were.
            Rvalue::Variant {
                ty,
                variant,
                fields,
            } => {
                let tag = Scalar::Int(program.tag(ty));
                self.asm.mov_imm(Self::LHS, u64::from(variant));
                let (to, _) = self.place(place, Self::TO);
                self.store_scalar(tag, Self::LHS, to);
                for (nth, &operand) in (0..).zip(mir.operands(fields)) {
                    let field = program.variant_field_slot(ty, variant, nth);
                    self.write(place, field.offset, field.ty, operand);
                }
                return;
            }
            Rvalue::Discriminant(of) => {
                let (from, ty) = self.place(of, Self::FROM);
                let tag = Scalar::Int(program.tag(ty));
                self.load_scalar(tag, Self::LHS, from);
                tag
            }
            Rvalue::Binary { op, lhs, rhs } => {
                let scalar = self.operand(lhs, Self::LHS);
                self.operand(rhs, Self::RHS);
                self.binary(op, scalar, node);
                if op.is_comparison() {
                    Scalar::Bool
                } else {
                    scalar
                }
            }
            Rvalue::Unary { op, operand } => {
                let scalar = self.operand(operand, Self::LHS);
                self.unary(op, scalar, node);
                scalar
            }
            Rvalue::Convert {
                conversion,
                operand,
                to,
            } => {
                let from = ConvertTy::of(self.operand(operand, Self::LHS));
                let from = from.expect("a conversion takes a number or a `char`, as it is checked");
                self.convert(conversion, from, to, node)
            }
            Rvalue::Ref { place: lent, .. } => {
                let (mem, _) = self.place(lent, Self::FROM);
                self.address(Self::LHS, mem);
                match program.repr(mir.place_ty(program, place)) {
                    Repr::Pair(..) => {
                        // Its number of values after where it is.
                        self.asm.offset(ImmOp::Add, Self::RHS, Self::LEN, 0);
                        let (to, _) = self.place(place, Self::TO);
                        self.store_pair(Self::slice_pair(), to);
                        return;
                    }
                    Repr::Scalar(_) | Repr::Aggregate => Scalar::Pointer,
                }
            }
            Rvalue::Len(of) => {
                let ty = mir.place_ty(program, of);
                if let Some(len) = program.array_len(ty) {
                    self.asm.mov_imm(Self::LHS, len);
                } else {
                    self.place(of, Self::FROM);
                    self.asm.offset(ImmOp::Add, Self::LHS, Self::LEN, 0);
                }
                Scalar::Int(IntType::Usize)
            }
            Rvalue::Erase { operand, ty } => {
                let (Operand::Copy(reference) | Operand::Move(reference)) = operand else {
                    unreachable!("a reference made a `dyn`'s is no constant");
                };
                let pointee = program.pointee(mir.place_ty(program, reference));
                let table = self.symbols.table(program, program.vtable(pointee, ty));
                self.operand(operand, Self::LHS);
                self.asm.address_of(Self::RHS, SymbolRef::Datum(table));
                let (to, _) = self.place(place, Self::TO);
                let table = Scalar::Int(IntType::Usize);
                self.store_pair([(Scalar::Pointer, Self::LHS), (table, Self::RHS)], to);
                return;
            }
            // Where the closure is, and its table.
            Rvalue::Own { place: closure, ty } => {
                let closure_ty = mir.place_ty(program, closure);
                let table = self.symbols.table(program, program.vtable(closure_ty, ty));
                let (mem, _) = self.place(closure, Self::FROM);
                self.address(Self::LHS, mem);
                self.asm.address_of(Self::RHS, SymbolRef::Datum(table));
                let (to, _) = self.place(place, Self::TO);
                let table = Scalar::Int(IntType::Usize);
                self.store_pair([(Scalar::Pointer, Self::LHS), (table, Self::RHS)], to);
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
                        let (from, _) = self.place(from, Self::FROM);
                        self.load_scalar(Scalar::Pointer, Self::LHS, from);
                        Scalar::Pointer
                    }
                    _ => self.operand(operand, Self::LHS),
                }
            }
            Rvalue::Parts { pointer, len } => {
                self.operand(pointer, Self::LHS);
                self.operand(len, Self::RHS);
                let (to, _) = self.place(place, Self::TO);
                self.store_pair(Self::slice_pair(), to);
                return;
            }
            // A pointer is its address.
            Rvalue::Address(operand) => {
                self.operand(operand, Self::LHS);
                Scalar::Int(IntType::Usize)
            }
            // The bytes between them, a whole number of values, divided by a value's.
            Rvalue::Distance { pointer, origin } => {
                let (Operand::Copy(of) | Operand::Move(of)) = pointer else {
                    unreachable!("a pointer is no constant");
                };
                let pointee = program.pointee(mir.place_ty(program, of));
                self.operand(pointer, Self::LHS);
                self.operand(origin, Self::RHS);
                self.asm
                    .binary(BinaryOp::Sub, Self::LHS, Self::LHS, Self::RHS);
                self.asm.mov_imm(Self::STRIDE, program.stride(pointee));
                self.asm
                    .binary(BinaryOp::Sdiv, Self::LHS, Self::LHS, Self::STRIDE);
                Scalar::Int(IntType::Isize)
            }
            // Moved by its count of values: `madd` adds the product to it and `msub` takes it
            // away.
            Rvalue::Offset {
                step,
                pointer,
                count,
            } => {
                let (Operand::Copy(of) | Operand::Move(of)) = pointer else {
                    unreachable!("a pointer is no constant");
                };
                let pointee = program.pointee(mir.place_ty(program, of));
                self.operand(pointer, Self::LHS);
                self.operand(count, Self::RHS);
                self.asm.mov_imm(Self::STRIDE, program.stride(pointee));
                let op = match step {
                    Step::Forward => MulAddOp::Madd,
                    Step::Back => MulAddOp::Msub,
                };
                self.asm.push(Inst::MulAdd {
                    op,
                    rd: Self::LHS,
                    rn: Self::RHS,
                    rm: Self::STRIDE,
                    ra: Self::LHS,
                });
                Scalar::Pointer
            }
            Rvalue::MeasureOf {
                measure,
                pointer,
                ty,
            } => {
                let [_, (_, second)] = self.pair(pointer, [Self::LHS, Self::RHS]);
                match (program.second_word(ty), measure) {
                    (SecondWord::Count(elem), Measure::Size) => {
                        self.asm.mov_imm(Self::STRIDE, elem.size);
                        self.asm.mov_imm(Self::LHS, 0);
                        self.asm.push(Inst::MulAdd {
                            op: MulAddOp::Madd,
                            rd: Self::LHS,
                            rn: second,
                            rm: Self::STRIDE,
                            ra: Self::LHS,
                        });
                    }
                    (SecondWord::Count(elem), Measure::Align) => {
                        self.asm.mov_imm(Self::LHS, elem.align);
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
                        self.load_scalar(Scalar::Int(IntType::Usize), Self::LHS, word);
                    }
                }
                Scalar::Int(IntType::Usize)
            }
            Rvalue::Measure { measure, ty } => {
                let layout = program.layout(ty);
                let layout = layout.expect("a type of a checked body has its layout");
                self.asm.mov_imm(
                    Self::LHS,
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
                self.operand(reference, Self::LHS);
                let len = program.array_len(array);
                let len = len.expect("an array states its number of values");
                self.asm.mov_imm(Self::RHS, len);
                let (to, _) = self.place(place, Self::TO);
                self.store_pair(Self::slice_pair(), to);
                return;
            }
        };
        let (to, _) = self.place(place, Self::TO);
        self.store_scalar(scalar, Self::LHS, to);
    }

    /// A reference to a slice as `x9` and `x10` hold it: where it is, and its number of
    /// values.
    const fn slice_pair() -> [(Scalar, Reg); 2] {
        [
            (Scalar::Pointer, Self::LHS),
            (Scalar::Int(IntType::Usize), Self::RHS),
        ]
    }

    /// Branches to the code that panics where a condition holds.
    fn check(&mut self, cond: Cond, kind: PanicKind, node: NodeId) {
        // An operation with two checks of one kind, as a product has, writes one after the
        // other, and they share the code.
        let checks = &mut self.buffers.checks;
        let label = match checks.last() {
            Some(check) if check.kind == kind && check.node == node => check.label,
            _ => {
                let label = self.asm.label();
                checks.push(Check { kind, node, label });
                label
            }
        };
        self.asm.branch_if(cond, label);
    }

    /// Panics unless `x9` is a value of an integer type narrower than a register: unless
    /// extending its low bits as the type says gives it back.
    fn check_fits(&mut self, ty: IntType, node: NodeId) {
        let (value, extended) = (Self::LHS, Self::TEMP);
        self.asm.push(Inst::extend(
            Self::extension(ty),
            extended,
            value,
            ty.bits(),
        ));
        self.asm.push(Inst::cmp(extended, value));
        self.check(Cond::Ne, PanicKind::Overflow, node);
    }

    /// `x9 = x9` of the type `from` as one of `to`, or whether it fits, as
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
            (_, NumberType::Float(_)) => false,
        };
        match conversion {
            Conversion::Fits if is_checked => {
                let (unfit, done) = (self.asm.label(), self.asm.label());
                self.fits(from, to, Unfit::Branch(unfit));
                self.asm.mov_imm(Self::LHS, 1);
                self.asm.branch(done);
                self.asm.bind(unfit);
                self.asm.mov_imm(Self::LHS, 0);
                self.asm.bind(done);
                return Scalar::Bool;
            }
            Conversion::Fits => {
                self.asm.mov_imm(Self::LHS, 1);
                return Scalar::Bool;
            }
            Conversion::Exact if is_checked => {
                let kind = match to {
                    ConvertTy::Char => PanicKind::NotChar,
                    ConvertTy::Number(_) => PanicKind::Overflow,
                };
                self.fits(from, to, Unfit::Panic(kind, node));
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
        let value = Self::LHS;
        match (from, to) {
            (NumberType::Int(_), NumberType::Int(to)) => {
                // A number that fits is held as `to` holds it already; one that wraps keeps
                // the low bits.
                if conversion == Conversion::Wrapping && to.bits() < 64 {
                    let extension = Self::extension(to);
                    self.asm
                        .push(Inst::extend(extension, value, value, to.bits()));
                }
                Scalar::Int(to)
            }
            (NumberType::Int(from), NumberType::Float(to)) => {
                let size = FloatSize::from(to);
                self.asm.push(Inst::IntToFloat {
                    extension: Self::extension(from),
                    size,
                    rd: FpReg::V0,
                    rn: value,
                });
                self.asm.push(Inst::FmovFromFp {
                    size,
                    rd: value,
                    rn: FpReg::V0,
                });
                Scalar::Float(to)
            }
            (NumberType::Float(from), NumberType::Int(to)) => {
                let size = FloatSize::from(from);
                let (rd, rn) = (FpReg::V0, value);
                self.asm.push(Inst::FmovToFp { size, rd, rn });
                // The integer is held extended to 64 bits, as these give it.
                self.asm.push(Inst::FloatToInt {
                    extension: Self::extension(to),
                    size,
                    rd: value,
                    rn: FpReg::V0,
                });
                Scalar::Int(to)
            }
            (NumberType::Float(from), NumberType::Float(to)) => {
                if from != to {
                    let (size, rd, rn) = (FloatSize::from(from), FpReg::V0, value);
                    self.asm.push(Inst::FmovToFp { size, rd, rn });
                    let to_size = FloatSize::from(to);
                    self.asm.push(Inst::Fcvt {
                        to: to_size,
                        rd,
                        rn: rd,
                    });
                    self.asm.push(Inst::FmovFromFp {
                        size: to_size,
                        rd: value,
                        rn: rd,
                    });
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

    /// Goes where `unfit` says unless `x9`, a number of `from`, is one of `to`: an integer
    /// that `to` holds, a float that is no NaN whose whole part `to` holds, or a
    /// character's.
    fn fits(&mut self, from: NumberType, to: ConvertTy, unfit: Unfit) {
        let (value, temp) = (Self::LHS, Self::TEMP);
        let ConvertTy::Number(to) = to else {
            // Past the last character, as a number below zero is too when read unsigned.
            self.asm.mov_imm(temp, u64::from(char::MAX));
            self.asm.push(Inst::cmp(value, temp));
            self.unfit_if(Cond::Hi, unfit);
            // The surrogates: 0x800 numbers from 0xD800.
            self.asm.offset(ImmOp::Sub, temp, value, 0xD800);
            self.asm.push(Inst::cmp_imm(temp, 0x800));
            self.unfit_if(Cond::Lo, unfit);
            return;
        };
        match (from, to) {
            (NumberType::Int(from), NumberType::Int(to)) => {
                let is_wide_unsigned =
                    from.bits() == 64 && from.signedness() == Signedness::Unsigned;
                if is_wide_unsigned && to.signedness() == Signedness::Signed {
                    // Past `i64`, which `to` extends like `from` alone below it.
                    self.asm.push(Inst::cmp_imm(value, 0));
                    self.unfit_if(Cond::Lt, unfit);
                }
                if to.bits() < 64 {
                    let extension = Self::extension(to);
                    self.asm
                        .push(Inst::extend(extension, temp, value, to.bits()));
                    self.asm.push(Inst::cmp(temp, value));
                    self.unfit_if(Cond::Ne, unfit);
                } else if from.signedness() == Signedness::Signed {
                    // To `u64`: below zero.
                    self.asm.push(Inst::cmp_imm(value, 0));
                    self.unfit_if(Cond::Lt, unfit);
                }
            }
            (NumberType::Float(from), NumberType::Int(to)) => {
                let size = FloatSize::from(from);
                let (number, bound) = (FpReg::V0, FpReg::V1);
                self.asm.push(Inst::FmovToFp {
                    size,
                    rd: number,
                    rn: value,
                });
                // A NaN is unordered with itself.
                self.asm.push(Inst::Fcmp {
                    size,
                    rn: number,
                    rm: number,
                });
                self.unfit_if(Cond::Vs, unfit);
                let width = i32::from(to.bits());
                let (past, least, below) = match to.signedness() {
                    // `x <= -2^(w-1) - 1` drops past the least where a float holds that
                    // bound; where it does not, a float below the least is a whole number
                    // below it.
                    Signedness::Signed if width <= Self::precision(from) => {
                        (pow2(width - 1), -pow2(width - 1) - 1.0, Cond::Ls)
                    }
                    Signedness::Signed => (pow2(width - 1), -pow2(width - 1), Cond::Mi),
                    Signedness::Unsigned => (pow2(width), -1.0, Cond::Ls),
                };
                for (bound_value, cond) in [(past, Cond::Ge), (least, below)] {
                    self.asm.mov_imm(temp, float_bits(from, bound_value));
                    self.asm.push(Inst::FmovToFp {
                        size,
                        rd: bound,
                        rn: temp,
                    });
                    self.asm.push(Inst::Fcmp {
                        size,
                        rn: number,
                        rm: bound,
                    });
                    self.unfit_if(cond, unfit);
                }
            }
            (_, NumberType::Float(_)) => unreachable!("every number is a float's"),
        }
    }

    /// The bits of a float's significand, the one before its point among them: the widest
    /// whole numbers it holds all of.
    const fn precision(ty: FloatType) -> i32 {
        match ty {
            FloatType::F32 => 24,
            FloatType::F64 => 53,
        }
    }

    /// Goes where `unfit` says where `cond` holds.
    fn unfit_if(&mut self, cond: Cond, unfit: Unfit) {
        match unfit {
            Unfit::Panic(kind, node) => self.check(cond, kind, node),
            Unfit::Branch(label) => self.asm.branch_if(cond, label),
        }
    }

    /// What an integer type's sign picks.
    fn by_sign<T>(ty: IntType, signed: T, unsigned: T) -> T {
        match ty.signedness() {
            Signedness::Signed => signed,
            Signedness::Unsigned => unsigned,
        }
    }

    fn extension(ty: IntType) -> Extension {
        Self::by_sign(ty, Extension::Sign, Extension::Zero)
    }

    /// `x9 = x9 op x10`, each held as `scalar` is.
    fn binary(&mut self, op: BinOp, scalar: Scalar, node: NodeId) {
        match scalar {
            Scalar::Int(ty) => self.binary_int(op, ty, node),
            Scalar::Char => self.binary_int(op, Scalar::CHAR_NUMBER, node),
            Scalar::Float(ty) => self.binary_float(op, ty),
            Scalar::Bool => {
                let cond = match op {
                    BinOp::Eq => Cond::Eq,
                    BinOp::Ne => Cond::Ne,
                    _ => unreachable!("{op:?} takes no `bool`"),
                };
                self.asm.push(Inst::cmp(Self::LHS, Self::RHS));
                self.asm.push(Inst::Cset {
                    rd: Self::LHS,
                    cond,
                });
            }
            Scalar::Pointer | Scalar::Unit => unreachable!("no operator takes {scalar:?}"),
        }
    }

    /// An integer is held extended to 64 bits as its type says, so an operation on 64 bits
    /// gives the exact result of a narrower type, which is then held to the type's range.
    fn binary_int(&mut self, op: BinOp, ty: IntType, node: NodeId) {
        let (lhs, rhs, temp) = (Self::LHS, Self::RHS, Self::TEMP);
        let is_signed = ty.signedness() == Signedness::Signed;
        let is_full = ty.bits() == 64;
        let signed = |signed: Cond, unsigned: Cond| Self::by_sign(ty, signed, unsigned);
        match op {
            BinOp::Add | BinOp::Sub if is_full => {
                // The flags say whether 64 bits held the result: the overflow of a signed
                // one, the carry of an unsigned sum and the borrow of an unsigned difference.
                let (op, carry) = match op {
                    BinOp::Add => (BinaryOp::Adds, Cond::Hs),
                    _ => (BinaryOp::Subs, Cond::Lo),
                };
                self.asm.binary(op, lhs, lhs, rhs);
                self.check(signed(Cond::Vs, carry), PanicKind::Overflow, node);
            }
            BinOp::Add | BinOp::Sub => {
                let op = match op {
                    BinOp::Add => BinaryOp::Add,
                    _ => BinaryOp::Sub,
                };
                self.asm.binary(op, lhs, lhs, rhs);
                self.check_fits(ty, node);
            }
            BinOp::Mul => {
                // The product has 128 bits: the high half must be what extends the low one.
                self.asm.push(Inst::MulAdd {
                    op: MulAddOp::Madd,
                    rd: temp,
                    rn: lhs,
                    rm: rhs,
                    ra: Reg::ZR,
                });
                if is_signed {
                    self.asm.binary(BinaryOp::Smulh, rhs, lhs, rhs);
                    self.asm.push(Inst::sign_of(lhs, temp));
                    self.asm.push(Inst::cmp(rhs, lhs));
                } else {
                    self.asm.binary(BinaryOp::Umulh, rhs, lhs, rhs);
                    self.asm.push(Inst::cmp_imm(rhs, 0));
                }
                self.check(Cond::Ne, PanicKind::Overflow, node);
                self.asm.push(Inst::mov(lhs, temp));
                if !is_full {
                    self.check_fits(ty, node);
                }
            }
            BinOp::Div | BinOp::Rem => {
                self.asm.push(Inst::cmp_imm(rhs, 0));
                self.check(Cond::Eq, PanicKind::DivisionByZero, node);
                let divide = Self::by_sign(ty, BinaryOp::Sdiv, BinaryOp::Udiv);
                if op == BinOp::Rem {
                    // The least value by -1 gives a quotient that wraps or is too wide, and
                    // the remainder 0 from either.
                    self.asm.binary(divide, temp, lhs, rhs);
                    self.asm.push(Inst::MulAdd {
                        op: MulAddOp::Msub,
                        rd: lhs,
                        rn: temp,
                        rm: rhs,
                        ra: lhs,
                    });
                } else if is_signed && is_full {
                    // The least value by -1 is the one quotient 64 bits do not hold:
                    // `rhs + 1` is zero, and then `lhs - 1` overflows.
                    self.asm.push(Inst::Imm {
                        op: ImmOp::Adds,
                        rd: Reg::ZR,
                        rn: rhs,
                        imm: 1,
                    });
                    self.asm.push(Inst::Ccmp {
                        rn: lhs,
                        imm: 1,
                        nzcv: 0,
                        cond: Cond::Eq,
                    });
                    self.check(Cond::Vs, PanicKind::Overflow, node);
                    self.asm.binary(divide, lhs, lhs, rhs);
                } else {
                    self.asm.binary(divide, lhs, lhs, rhs);
                    if is_signed {
                        self.check_fits(ty, node);
                    }
                }
            }
            BinOp::Shl | BinOp::Shr => {
                // A count below zero is, read without its sign, past every width.
                self.asm.push(Inst::cmp_imm(rhs, u32::from(ty.bits())));
                self.check(Cond::Hs, PanicKind::Overflow, node);
                if op == BinOp::Shl {
                    self.asm.binary(BinaryOp::Lsl, lhs, lhs, rhs);
                    if !is_full {
                        // The bits shifted out of the type are dropped.
                        let extension = Self::extension(ty);
                        self.asm.push(Inst::extend(extension, lhs, lhs, ty.bits()));
                    }
                } else {
                    let shift = Self::by_sign(ty, BinaryOp::Asr, BinaryOp::Lsr);
                    self.asm.binary(shift, lhs, lhs, rhs);
                }
            }
            BinOp::AddWrapping | BinOp::SubWrapping | BinOp::MulWrapping => {
                // The low 64 bits of the result are the 64 bits' own, then the type's.
                match op {
                    BinOp::AddWrapping => self.asm.binary(BinaryOp::Add, lhs, lhs, rhs),
                    BinOp::SubWrapping => self.asm.binary(BinaryOp::Sub, lhs, lhs, rhs),
                    _ => self.asm.push(Inst::MulAdd {
                        op: MulAddOp::Madd,
                        rd: lhs,
                        rn: lhs,
                        rm: rhs,
                        ra: Reg::ZR,
                    }),
                }
                if !is_full {
                    let extension = Self::extension(ty);
                    self.asm.push(Inst::extend(extension, lhs, lhs, ty.bits()));
                }
            }
            BinOp::BitAnd | BinOp::BitXor | BinOp::BitOr => {
                let op = match op {
                    BinOp::BitAnd => BinaryOp::And,
                    BinOp::BitXor => BinaryOp::Eor,
                    _ => BinaryOp::Orr,
                };
                self.asm.binary(op, lhs, lhs, rhs);
            }
            BinOp::Eq | BinOp::Ne | BinOp::Lt | BinOp::Le | BinOp::Gt | BinOp::Ge => {
                let cond = match op {
                    BinOp::Eq => Cond::Eq,
                    BinOp::Ne => Cond::Ne,
                    BinOp::Lt => signed(Cond::Lt, Cond::Lo),
                    BinOp::Le => signed(Cond::Le, Cond::Ls),
                    BinOp::Gt => signed(Cond::Gt, Cond::Hi),
                    _ => signed(Cond::Ge, Cond::Hs),
                };
                self.asm.push(Inst::cmp(lhs, rhs));
                self.asm.push(Inst::Cset { rd: lhs, cond });
            }
        }
    }

    /// A float is held as its bits, and computed with in `v0` and `v1`.
    fn binary_float(&mut self, op: BinOp, ty: FloatType) {
        let size = FloatSize::from(ty);
        let (rd, rn, rm) = (FpReg::V0, FpReg::V0, FpReg::V1);
        for (fp, gp) in [(rn, Self::LHS), (rm, Self::RHS)] {
            self.asm.push(Inst::FmovToFp {
                size,
                rd: fp,
                rn: gp,
            });
        }
        let op = match op {
            BinOp::Add => FloatOp::Add,
            BinOp::Sub => FloatOp::Sub,
            BinOp::Mul => FloatOp::Mul,
            BinOp::Div => FloatOp::Div,
            BinOp::Eq | BinOp::Ne | BinOp::Lt | BinOp::Le | BinOp::Gt | BinOp::Ge => {
                // The conditions that are false of a comparison with a NaN, but `!=`.
                let cond = match op {
                    BinOp::Eq => Cond::Eq,
                    BinOp::Ne => Cond::Ne,
                    BinOp::Lt => Cond::Mi,
                    BinOp::Le => Cond::Ls,
                    BinOp::Gt => Cond::Gt,
                    _ => Cond::Ge,
                };
                self.asm.push(Inst::Fcmp { size, rn, rm });
                self.asm.push(Inst::Cset {
                    rd: Self::LHS,
                    cond,
                });
                return;
            }
            BinOp::Rem
            | BinOp::Shl
            | BinOp::Shr
            | BinOp::BitAnd
            | BinOp::BitXor
            | BinOp::BitOr
            | BinOp::AddWrapping
            | BinOp::SubWrapping
            | BinOp::MulWrapping => unreachable!("{op:?} takes no float"),
        };
        self.asm.push(Inst::Float {
            op,
            size,
            rd,
            rn,
            rm,
        });
        self.asm.push(Inst::FmovFromFp {
            size,
            rd: Self::LHS,
            rn: rd,
        });
    }

    /// `x9 = op x9`.
    fn unary(&mut self, op: UnOp, scalar: Scalar, node: NodeId) {
        let value = Self::LHS;
        match (op, scalar) {
            (UnOp::Neg, Scalar::Int(ty)) => {
                let is_full = ty.bits() == 64;
                let op = if is_full {
                    BinaryOp::Subs
                } else {
                    BinaryOp::Sub
                };
                self.asm.binary(op, value, Reg::ZR, value);
                if is_full {
                    // As a difference from zero: a signed one overflows, an unsigned one
                    // borrows.
                    let cond = Self::by_sign(ty, Cond::Vs, Cond::Lo);
                    self.check(cond, PanicKind::Overflow, node);
                } else {
                    self.check_fits(ty, node);
                }
            }
            (UnOp::Not, Scalar::Int(ty)) => {
                self.asm.binary(BinaryOp::Orn, value, Reg::ZR, value);
                // The bits above an unsigned type's are zero again; a signed one's are still
                // its sign.
                if ty.signedness() == Signedness::Unsigned && ty.bits() < 64 {
                    self.asm
                        .push(Inst::extend(Extension::Zero, value, value, ty.bits()));
                }
            }
            (UnOp::Not, Scalar::Bool) => {
                self.asm.push(Inst::cmp_imm(value, 0));
                self.asm.push(Inst::Cset {
                    rd: value,
                    cond: Cond::Eq,
                });
            }
            (UnOp::Neg, Scalar::Float(ty)) => {
                let size = FloatSize::from(ty);
                let (rd, rn) = (FpReg::V0, value);
                self.asm.push(Inst::FmovToFp { size, rd, rn });
                let rn = rd;
                self.asm.push(Inst::Fneg { size, rd, rn });
                let rd = value;
                self.asm.push(Inst::FmovFromFp { size, rd, rn });
            }
            (UnOp::Neg, Scalar::Bool)
            | (UnOp::Not, Scalar::Float(_))
            | (_, Scalar::Char | Scalar::Pointer | Scalar::Unit) => {
                unreachable!("{op:?} takes no {scalar:?}")
            }
        }
    }

    /// The end of a block, written at `node`.
    fn terminator(&mut self, terminator: Terminator, node: NodeId) -> Result<(), CodegenError> {
        let Self { program, mir, .. } = *self;
        match terminator {
            // No type has a destructor yet: a value that ends calls nothing.
            Terminator::Goto(block) | Terminator::Drop { next: block, .. } => self.goto(block),
            Terminator::Switch {
                value,
                cases,
                otherwise,
            } => {
                let (value_reg, case_reg) = (Self::LHS, Self::RHS);
                self.operand(value, value_reg);
                for case in mir.cases(cases) {
                    match u32::try_from(case.value) {
                        Ok(value) if value < 1 << 12 => {
                            self.asm.push(Inst::cmp_imm(value_reg, value));
                        }
                        _ => {
                            self.asm.mov_imm(case_reg, case.value);
                            self.asm.push(Inst::cmp(value_reg, case_reg));
                        }
                    }
                    self.asm.branch_if(Cond::Eq, self.block(case.target));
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
                    Some(Intrinsic::Syscall) => self.syscall(mir.operands(args), dest)?,
                    Some(Intrinsic::StartData) => self.start_data(dest),
                    _ => self.call(callee, mir.operands(args), dest)?,
                }
                self.goto(next);
            }
            Terminator::Assert { cond, kind, next } => {
                self.operand(cond, Self::LHS);
                self.asm.push(Inst::cmp_imm(Self::LHS, 0));
                self.check(Cond::Eq, kind, node);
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
                        self.load_scalar(Scalar::Float(float), Self::LHS, Self::slot(at));
                        self.asm.push(Inst::FmovToFp {
                            size: FloatSize::from(float),
                            rd: FpReg::V0,
                            rn: Self::LHS,
                        });
                    }
                    Repr::Scalar(scalar) => self.load_scalar(scalar, Reg::X0, Self::slot(at)),
                    Repr::Pair(first, second) => {
                        self.load_scalar(first, Reg::X0, Self::slot(at));
                        self.load_scalar(second, Reg::X1, Self::second(Self::slot(at)));
                    }
                    Repr::Aggregate => {
                        // To where the caller asked for it, when nothing more reads this
                        // frame.
                        let to = self.frame.result();
                        let to = to.expect("a struct is returned to an address");
                        self.address(Self::FROM, Self::slot(at));
                        self.load(LoadKind::X, Self::TO, Self::slot(to));
                        self.copy(self.size(ty));
                    }
                }
                self.asm.offset(ImmOp::Add, Reg::SP, Reg::FP, 0);
                self.asm.push(Inst::LdpPost {
                    rt: Reg::FP,
                    rt2: Reg::LR,
                    base: Reg::SP,
                    offset: 16,
                });
                self.asm.push(Inst::Ret);
            }
        }
        Ok(())
    }

    /// `start_data`: where the words are that the program's start wrote.
    fn start_data(&mut self, dest: Place) {
        let words = self.symbols.start_data();
        self.asm.address_of(Reg::X0, SymbolRef::Datum(words));
        let (to, _) = self.place(dest, Self::TO);
        self.store_scalar(Scalar::Pointer, Reg::X0, to);
    }

    /// A system call of Linux: its number in `x8` and the six words after it from `x0` on,
    /// as the kernel takes them on aarch64
    /// ([syscall(2)](https://man7.org/linux/man-pages/man2/syscall.2.html)), and its result
    /// from `x0` where `dest` is. macOS is asked through its library alone.
    fn syscall(&mut self, args: &[Operand], dest: Place) -> Result<(), CodegenError> {
        if self.system == System::Macos {
            return Err(CodegenError::NoSyscall {
                caller: self.instance,
            });
        }
        let (number, words) = args.split_first().expect("a system call has a number");
        for (nth, &word) in (0..).zip(words) {
            self.operand(word, Reg::x(nth));
        }
        self.operand(*number, Reg::X8);
        self.asm.push(Inst::Svc);
        let (to, _) = self.place(dest, Self::TO);
        self.store_scalar(Scalar::Int(IntType::Isize), Reg::X0, to);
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
            Target::Import(_) => Convention::Apple,
            Target::Function(_) | Target::Slot(_) => Convention::Aapcs,
        };
        let variadic = index::from_usize(args.len() - params.len());
        self.buffers
            .arguments
            .assign(program, params, convention, variadic);
        for (nth, &operand) in args.iter().enumerate() {
            // A value on the stack takes its own bytes, which Apple's rule packs.
            let (value, loc, width) = match self.buffers.arguments.args()[nth] {
                Arg::None => continue,
                Arg::Pair([(_, first), (_, second)]) => {
                    let regs =
                        [(first, Self::LHS), (second, Self::RHS)].map(|(loc, scratch)| match loc {
                            ArgLoc::Gp(reg) => reg,
                            ArgLoc::Fp(..) | ArgLoc::Stack(_) => scratch,
                        });
                    self.pair(operand, regs);
                    for (loc, reg) in [first, second].into_iter().zip(regs) {
                        if let ArgLoc::Stack(offset) = loc {
                            self.store(Width::X, reg, Self::slot(Self::in_frame(offset)));
                        }
                    }
                    continue;
                }
                Arg::Scalar(scalar, loc) => {
                    let value = match loc {
                        ArgLoc::Gp(reg) => reg,
                        ArgLoc::Fp(..) | ArgLoc::Stack(_) => Self::LHS,
                    };
                    // A function of a table is given the first word of the reference to the
                    // `dyn`, or of the `fn`: where its closure is, which it takes by
                    // reference or as its own copy.
                    if nth == 0
                        && let Target::Slot(_) = target
                    {
                        self.pair(operand, [value, Self::TEMP]);
                    } else {
                        self.operand(operand, value);
                    }
                    (value, loc, Width::of(scalar.size()))
                }
                Arg::Variadic(offset) => {
                    let scalar = self.operand(operand, Self::LHS);
                    let width = Width::of(scalar.size());
                    self.store(width, Self::LHS, Self::slot(Self::in_frame(offset)));
                    continue;
                }
                Arg::Copied {
                    copy_at,
                    size,
                    pointer,
                } => {
                    let copy = Self::slot(self.frame.copies() + Self::in_frame(copy_at));
                    self.operand_address(operand);
                    self.address(Self::TO, copy);
                    self.copy(size);
                    let value = match pointer {
                        ArgLoc::Gp(reg) => reg,
                        ArgLoc::Fp(..) | ArgLoc::Stack(_) => Self::LHS,
                    };
                    self.address(value, copy);
                    (value, pointer, Width::X)
                }
            };
            match loc {
                ArgLoc::Gp(_) => {}
                ArgLoc::Fp(reg, size) => {
                    self.asm.push(Inst::FmovToFp {
                        size,
                        rd: reg,
                        rn: value,
                    });
                }
                ArgLoc::Stack(offset) => {
                    self.store(width, value, Self::slot(Self::in_frame(offset)));
                }
            }
        }

        let result = program.repr(ret);
        if result == Repr::Aggregate {
            // The callee writes the result there as it returns, when it reads nothing more.
            let (to, _) = self.place(dest, Reg::X8);
            self.address(Reg::X8, to);
        }
        match target {
            Target::Function(function) => self.asm.call(SymbolRef::Function(function)),
            Target::Import(import) => self.asm.call_import(import),
            // The table's address, the second word of the first argument, then the distance
            // in its slot to the function, added to it.
            Target::Slot(slot) => {
                let [_, (_, table)] = self.pair(args[0], [Self::LHS, Self::TEMP]);
                let offset = u64::from(Symbols::SLOTS + slot * Symbols::SLOT_SIZE);
                self.load(
                    LoadKind::Sw,
                    Self::TO,
                    Mem {
                        base: table,
                        offset,
                    },
                );
                self.asm.push(Inst::Binary {
                    op: BinaryOp::Add,
                    rd: Self::TO,
                    rn: table,
                    rm: Self::TO,
                });
                self.asm.push(Inst::Blr { rn: Self::TO });
            }
        }
        let scalar = match result {
            Repr::Scalar(scalar) => scalar,
            Repr::Pair(first, second) => {
                let (to, _) = self.place(dest, Self::TO);
                self.store_pair([(first, Reg::X0), (second, Reg::X1)], to);
                return Ok(());
            }
            Repr::Aggregate => return Ok(()),
        };
        let value = match scalar {
            Scalar::Unit => return Ok(()),
            Scalar::Float(ty) => {
                self.asm.push(Inst::FmovFromFp {
                    size: FloatSize::from(ty),
                    rd: Self::LHS,
                    rn: FpReg::V0,
                });
                Self::LHS
            }
            Scalar::Int(ty) if is_extern && ty.bits() < 64 => {
                // Foreign code leaves the bits above a result's type unspecified.
                let extension = Self::extension(ty);
                self.asm
                    .push(Inst::extend(extension, Reg::X0, Reg::X0, ty.bits()));
                Reg::X0
            }
            Scalar::Int(_) | Scalar::Bool | Scalar::Char | Scalar::Pointer => Reg::X0,
        };
        let (to, _) = self.place(dest, Self::TO);
        self.store_scalar(scalar, value, to);
        Ok(())
    }
}

/// Where a number that a conversion's type does not hold goes.
#[derive(Debug, Clone, Copy)]
enum Unfit {
    /// To the panic of the operation at the node.
    Panic(PanicKind, NodeId),
    /// To the label, as `checked_from` asks whether it fits.
    Branch(Label),
}

/// `2^exponent`, which a float holds exactly for the exponents of an integer's width.
fn pow2(exponent: i32) -> f64 {
    debug_assert!((0..=64).contains(&exponent));
    f64::from_bits(u64::try_from(1023 + exponent).expect("a positive exponent") << 52)
}

/// The bits of `value` as a float of the type `ty` holds them, which holds it exactly.
fn float_bits(ty: FloatType, value: f64) -> u64 {
    match ty {
        FloatType::F32 => {
            #[expect(
                clippy::cast_possible_truncation,
                reason = "the bound is a whole number an `f32` holds exactly"
            )]
            let narrow = value as f32;
            debug_assert_eq!(f64::from(narrow), value);
            u64::from(narrow.to_bits())
        }
        FloatType::F64 => value.to_bits(),
    }
}

/// What a call jumps to.
#[derive(Debug, Clone, Copy)]
enum Target {
    Function(FunctionId),
    /// A function of macOS's library.
    Import(ImportId),
    /// The function in this slot of the table that the second word of the first argument, a
    /// reference to a `dyn`, is the address of.
    Slot(u32),
}
