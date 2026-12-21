use alloc::vec::Vec;
use core::fmt;

use hyperion_collections::index;
use hyperion_source::Location;
use hyperion_syntax::{FloatType, IntType, NodeId};

use crate::def::{DefId, DefKind};
use crate::int;
use crate::layout::Layout;
use crate::memory::{AllocationId, Full, Memory, Pointer};
use crate::mir::{BlockId, Mir, Operand, Place, Projection, Rvalue, Statement, Terminator};
use crate::program::Program;
use crate::ty::{TyId, TyKind};
use crate::un_op::UnOp;
use crate::value::Value;

/// One run of the interpreter: a function of a checked program, called once.
///
/// It reads the program and changes nothing in it, and it does nothing outside itself: where
/// the program calls an external function the run stops, and whoever started it answers.
/// The frames are a list and not the host's stack, so their count is a bound of its own.
#[derive(Debug)]
pub struct Machine {
    memory: Memory,
    /// The calls that run, the innermost last.
    frames: Vec<Frame>,
    /// How many statements and block ends are left to run.
    fuel: u64,
    /// The arguments of the external call the run stopped at.
    args: Vec<Value>,
    /// Whether the run stopped at an external call, whose result it waits for.
    is_waiting: bool,
}

#[derive(Debug, Clone, Copy)]
struct Frame {
    def: DefId,
    /// The block it goes on at, from the block's start; of a frame that waits for a call,
    /// the block the call ends.
    block: BlockId,
    /// The allocation of its first local: each local has one, in their order.
    locals: u32,
}

/// How a run stopped.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Outcome {
    /// The function called first returned.
    Returned,
    Panicked {
        kind: PanicKind,
        at: Location,
    },
    /// What no checked program does, and `unsafe` code did.
    Undefined {
        what: Undefined,
        at: Location,
    },
    /// The program called an external function, with [`Machine::args`]. The run goes on
    /// with [`Machine::resume`].
    Extern(ExternCall),
    /// The run took every step it was given.
    OutOfFuel,
    /// More calls inside one another than [`Machine::FRAMES_MAX`], or more bytes in their
    /// locals than [`Machine::STACK_BYTES_MAX`]. `at` is the call.
    TooDeep {
        at: Location,
    },
}

/// A check built into an operation that failed.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PanicKind {
    /// A result its type does not hold, or a shift by a count its type has no bit for.
    Overflow,
    DivisionByZero,
}

/// The message a panic prints.
impl fmt::Display for PanicKind {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::Overflow => "integer overflow",
            Self::DivisionByZero => "division by zero",
        })
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Undefined {
    /// A read or a write past the value it is of.
    OutOfBounds,
    /// A read of a byte nothing wrote.
    Unset,
}

impl fmt::Display for Undefined {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::OutOfBounds => "a value is read or written past its end",
            Self::Unset => "a byte that was never written is read",
        })
    }
}

/// A call of an external function.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ExternCall {
    pub callee: DefId,
}

/// A result of another type than the external function declares.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct WrongType;

/// Why a step did not finish.
#[derive(Debug, Clone, Copy)]
enum Stop {
    Panic(PanicKind),
    Undefined(Undefined),
}

impl From<PanicKind> for Stop {
    fn from(kind: PanicKind) -> Self {
        Self::Panic(kind)
    }
}

impl From<Undefined> for Stop {
    fn from(what: Undefined) -> Self {
        Self::Undefined(what)
    }
}

/// What the bits of a value that fits a register stand for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Scalar {
    Bool,
    Int(IntType),
    Float(FloatType),
    /// No bits.
    Unit,
}

impl Scalar {
    fn of(kind: TyKind) -> Self {
        match kind {
            TyKind::Bool => Self::Bool,
            TyKind::Int(ty) => Self::Int(ty),
            TyKind::Float(ty) => Self::Float(ty),
            TyKind::Unit | TyKind::Never => Self::Unit,
            TyKind::Adt { .. } | TyKind::Infer(_) | TyKind::Error => {
                unreachable!("{kind:?} fits no register")
            }
        }
    }

    const fn size(self) -> u64 {
        match self {
            Self::Bool => Layout::BOOL.size,
            Self::Int(ty) => Layout::int(ty).size,
            Self::Float(ty) => Layout::float(ty).size,
            Self::Unit => 0,
        }
    }

    /// What a value is, and its bits.
    fn parts(value: Value) -> (Self, u64) {
        match value {
            Value::Int { ty, bits } => (Self::Int(ty), bits),
            Value::Float { ty, bits } => (Self::Float(ty), bits),
            Value::Bool(value) => (Self::Bool, u64::from(value)),
            Value::Unit => (Self::Unit, 0),
        }
    }

    /// The value the bits are, extended to 64 as the type says.
    const fn value(self, bits: u64) -> Value {
        match self {
            Self::Bool => Value::Bool(bits != 0),
            Self::Int(ty) => Value::Int { ty, bits },
            Self::Float(ty) => Value::Float { ty, bits },
            Self::Unit => Value::Unit,
        }
    }
}

impl Machine {
    /// How many calls run inside one another: far more than a program that ends needs, and
    /// few enough that one that does not is told so at once.
    pub const FRAMES_MAX: usize = 10_000;
    /// How many bytes the locals of the calls that run take together.
    pub const STACK_BYTES_MAX: u64 = Memory::BYTES_MAX;

    /// A machine that runs `fuel` steps at most, a step a statement or the end of a block.
    pub fn new(fuel: u64) -> Self {
        Self {
            memory: Memory::default(),
            frames: Vec::new(),
            fuel,
            args: Vec::new(),
            is_waiting: false,
        }
    }

    /// Calls a function that takes nothing, and runs until the run stops. `program` is
    /// checked and has no error, and the machine is in no run: it ran nothing yet, or what it
    /// ran returned.
    pub fn call(&mut self, program: &Program, entry: DefId) -> Outcome {
        assert!(
            program.is_sound(),
            "the program is checked and has no error"
        );
        assert!(self.frames.is_empty(), "a machine is in one run at a time");
        let mir = program.mir(entry);
        assert_eq!(
            mir.param_count, 0,
            "the function called first takes nothing"
        );
        if self.enter(program, entry).is_err() {
            let at = program.def_location(entry);
            return Outcome::TooDeep { at };
        }
        self.run(program)
    }

    /// The arguments of the external call the run stopped at, each of the type the function
    /// declares.
    pub fn args(&self) -> &[Value] {
        assert!(self.is_waiting, "the run did not stop at an external call");
        &self.args
    }

    /// Gives the external call the run stopped at its result, `Value::Unit` where the
    /// function returns nothing, and runs on. A result of another type than the function
    /// declares is refused, and the call still waits.
    pub fn resume(&mut self, program: &Program, result: Value) -> Result<Outcome, WrongType> {
        assert!(self.is_waiting, "the run did not stop at an external call");
        let frame = *self.frames.last().expect("a call waits in a frame");
        let mir = program.mir(frame.def);
        let Terminator::Call {
            callee, dest, next, ..
        } = mir.blocks[frame.block].terminator
        else {
            unreachable!("a call waits at its block's end");
        };
        let declared = program.types[program.signature(callee).ret];
        let (scalar, bits) = Scalar::parts(result);
        // `Never` is the type of no result at all.
        if declared == TyKind::Never || scalar != Scalar::of(declared) {
            return Err(WrongType);
        }
        let (to, _) = Self::pointer(program, mir, frame.locals, dest);
        let written = self.memory.write(to, scalar.size(), bits);
        written.expect("the place of a call's result holds one");
        self.is_waiting = false;
        self.frames
            .last_mut()
            .expect("a call waits in a frame")
            .block = next;
        Ok(self.run(program))
    }

    /// Begins a call: a frame, and an allocation for each local of the function.
    fn enter(&mut self, program: &Program, def: DefId) -> Result<(), Full> {
        if self.frames.len() == Self::FRAMES_MAX {
            return Err(Full);
        }
        let mir = program.mir(def);
        let locals = self.memory.live_count();
        for local in &mir.locals {
            if self.memory.push(Self::size(program, local.ty)).is_err() {
                self.memory.truncate(locals);
                return Err(Full);
            }
        }
        self.frames.push(Frame {
            def,
            block: Mir::ENTRY,
            locals,
        });
        Ok(())
    }

    /// Runs until the run stops. A run that stopped anywhere but at an external call is over.
    fn run(&mut self, program: &Program) -> Outcome {
        loop {
            let frame = *self.frames.last().expect("a frame runs");
            if let Some(outcome) = self.run_frame(program, frame) {
                return outcome;
            }
        }
    }

    /// Runs the innermost frame, `frame`, until it calls a function of the program or
    /// returns to one, which is `None`, or the run stops.
    fn run_frame(&mut self, program: &Program, frame: Frame) -> Option<Outcome> {
        let mir = program.mir(frame.def);
        let locals = frame.locals;
        let at = |node: NodeId| program.node_location(program.def_file(frame.def), node);
        let mut block_id = frame.block;
        loop {
            let block = &mir.blocks[block_id];
            for nth in block.statements.clone() {
                if self.fuel == 0 {
                    return Some(Outcome::OutOfFuel);
                }
                self.fuel -= 1;
                let nth = index::to_usize(nth);
                let Statement::Assign(place, value) = mir.statements[nth];
                match self.assign(program, mir, locals, place, value) {
                    Ok(()) => {}
                    Err(Stop::Panic(kind)) => {
                        let at = at(mir.nodes[nth]);
                        return Some(Outcome::Panicked { kind, at });
                    }
                    Err(Stop::Undefined(what)) => {
                        let at = at(mir.nodes[nth]);
                        return Some(Outcome::Undefined { what, at });
                    }
                }
            }
            if self.fuel == 0 {
                return Some(Outcome::OutOfFuel);
            }
            self.fuel -= 1;
            let undefined = |what| {
                let at = at(block.node);
                Some(Outcome::Undefined { what, at })
            };
            match block.terminator {
                Terminator::Goto(target) => block_id = target,
                Terminator::Switch {
                    value,
                    cases,
                    otherwise,
                } => {
                    let value = match self.scalar(program, mir, locals, value) {
                        Ok((_, bits)) => bits,
                        Err(what) => return undefined(what),
                    };
                    let case = mir.cases[cases].iter().find(|case| case.value == value);
                    block_id = case.map_or(otherwise, |case| case.target);
                }
                Terminator::Call { callee, args, .. } => {
                    let args = &mir.operands[args];
                    self.frames.last_mut().expect("a frame runs").block = block_id;
                    if program.defs[callee].kind == DefKind::ExternFn {
                        self.args.clear();
                        for &arg in args {
                            match self.scalar(program, mir, locals, arg) {
                                Ok((scalar, bits)) => self.args.push(scalar.value(bits)),
                                Err(what) => return undefined(what),
                            }
                        }
                        self.is_waiting = true;
                        return Some(Outcome::Extern(ExternCall { callee }));
                    }
                    if self.enter(program, callee).is_err() {
                        return Some(Outcome::TooDeep { at: at(block.node) });
                    }
                    let callee_mir = program.mir(callee);
                    let callee_locals = self.frames.last().expect("entered above").locals;
                    for (nth, &arg) in (0..).zip(args) {
                        let param = Mir::param(nth);
                        let to = Pointer {
                            allocation: AllocationId::new(callee_locals + param.index()),
                            offset: 0,
                        };
                        let ty = callee_mir.locals[param].ty;
                        if let Err(what) = self.store(program, mir, locals, arg, to, ty) {
                            return undefined(what);
                        }
                    }
                    return None;
                }
                Terminator::Return => {
                    self.frames.pop();
                    let Some(caller) = self.frames.last_mut() else {
                        self.memory.truncate(locals);
                        return Some(Outcome::Returned);
                    };
                    let caller_mir = program.mir(caller.def);
                    let Terminator::Call { dest, next, .. } =
                        caller_mir.blocks[caller.block].terminator
                    else {
                        unreachable!("a caller waits at a call");
                    };
                    caller.block = next;
                    let (to, ty) = Self::pointer(program, caller_mir, caller.locals, dest);
                    let result = Pointer {
                        allocation: AllocationId::new(locals + Mir::RESULT.index()),
                        offset: 0,
                    };
                    if let Err(what) = self.memory.copy(result, to, Self::size(program, ty)) {
                        return undefined(what);
                    }
                    self.memory.truncate(locals);
                    return None;
                }
            }
        }
    }

    /// The bytes of a value of a type that a checked body holds.
    fn size(program: &Program, ty: TyId) -> u64 {
        let layout = program.layout(ty);
        layout.expect("a type in a checked body has a layout").size
    }

    /// Where a place of the frame whose locals start at `locals` is, and the type it holds.
    fn pointer(program: &Program, mir: &Mir, locals: u32, place: Place) -> (Pointer, TyId) {
        let mut ty = mir.locals[place.local].ty;
        let mut offset = 0;
        for &Projection::Field(field) in &mir.projections[place.projection] {
            let field = program.field(ty, field);
            // Inside a value, whose size is bounded.
            offset += field.offset;
            ty = field.ty;
        }
        let allocation = AllocationId::new(locals + place.local.index());
        (Pointer { allocation, offset }, ty)
    }

    /// The bits of an operand that fits a register, and what they stand for.
    fn scalar(
        &self,
        program: &Program,
        mir: &Mir,
        locals: u32,
        operand: Operand,
    ) -> Result<(Scalar, u64), Undefined> {
        let place = match operand {
            Operand::Copy(place) | Operand::Move(place) => place,
            Operand::Const(value) => return Ok(Scalar::parts(program.values[value])),
        };
        let (at, ty) = Self::pointer(program, mir, locals, place);
        let scalar = Scalar::of(program.types[ty]);
        let raw = self.memory.read(at, scalar.size())?;
        Ok((
            scalar,
            match scalar {
                // Held extended to its bytes, which a narrower read cuts off.
                Scalar::Int(ty) => int::extend(ty, raw),
                Scalar::Bool | Scalar::Float(_) | Scalar::Unit => raw,
            },
        ))
    }

    /// Writes the value of an operand, of the type `ty`, to `to`. The operand is of the
    /// frame whose locals start at `locals`.
    fn store(
        &mut self,
        program: &Program,
        mir: &Mir,
        locals: u32,
        operand: Operand,
        to: Pointer,
        ty: TyId,
    ) -> Result<(), Undefined> {
        match operand {
            Operand::Copy(place) | Operand::Move(place) => {
                let (from, _) = Self::pointer(program, mir, locals, place);
                self.memory.copy(from, to, Self::size(program, ty))
            }
            Operand::Const(value) => {
                let (scalar, bits) = Scalar::parts(program.values[value]);
                self.memory.write(to, scalar.size(), bits)
            }
        }
    }

    fn assign(
        &mut self,
        program: &Program,
        mir: &Mir,
        locals: u32,
        place: Place,
        value: Rvalue,
    ) -> Result<(), Stop> {
        let (to, ty) = Self::pointer(program, mir, locals, place);
        match value {
            Rvalue::Use(operand) => self.store(program, mir, locals, operand, to, ty)?,
            Rvalue::Binary { op, lhs, rhs } => {
                let (scalar, lhs) = self.scalar(program, mir, locals, lhs)?;
                let (_, rhs) = self.scalar(program, mir, locals, rhs)?;
                let bits = match scalar {
                    Scalar::Int(ty) => op.eval_int(ty, lhs, rhs)?,
                    Scalar::Float(ty) => op.eval_float(ty, lhs, rhs),
                    Scalar::Bool => u64::from(op.eval_bool(lhs != 0, rhs != 0)),
                    Scalar::Unit => unreachable!("no operator takes `()`"),
                };
                let result = if op.is_comparison() {
                    Scalar::Bool
                } else {
                    scalar
                };
                self.memory.write(to, result.size(), bits)?;
            }
            Rvalue::Unary { op, operand } => {
                let (scalar, operand) = self.scalar(program, mir, locals, operand)?;
                let bits = match scalar {
                    Scalar::Int(ty) => op.eval_int(ty, operand)?,
                    Scalar::Float(ty) => op.eval_float(ty, operand),
                    Scalar::Bool => {
                        debug_assert_eq!(op, UnOp::Not);
                        operand ^ 1
                    }
                    Scalar::Unit => unreachable!("no operator takes `()`"),
                };
                self.memory.write(to, scalar.size(), bits)?;
            }
            Rvalue::Aggregate { ty, fields } => {
                for (nth, &operand) in (0..).zip(&mir.operands[fields]) {
                    let field = program.field(ty, nth);
                    let to = Pointer {
                        allocation: to.allocation,
                        offset: to.offset + field.offset,
                    };
                    self.store(program, mir, locals, operand, to, field.ty)?;
                }
            }
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests;
