use alloc::vec::Vec;

use hype_collections::index;
use hype_source::Location;
use hype_syntax::NodeId;

use crate::machine::memory::{AllocationId, Full, Memory, Pointer};
use crate::machine::undefined::Undefined;
use crate::mir::{BlockId, Mir, Operand, Place, Rvalue, Slot, Statement, Terminator};
use crate::program::Program;
use crate::program::def::{DefId, DefKind};
use crate::program::ty::TyId;
use crate::value::Value;
use crate::value::int;
use crate::value::panic_kind::PanicKind;
use crate::value::scalar::{Repr, Scalar};
use crate::value::un_op::UnOp;

mod memory;
pub(crate) mod undefined;

/// One run of the interpreter: a function of a checked program, called once.
///
/// It reads the program and changes nothing in it, and it does nothing outside itself: where
/// the program calls an external function the run stops, and whoever started it answers.
/// The frames are a list and not the host's stack, so how deep a program recurses is the
/// machine's to bound.
#[derive(Debug)]
pub struct Machine {
    memory: Memory,
    /// The calls that run, the innermost last.
    frames: Vec<Frame>,
    /// How many calls run inside one another at most.
    calls_max: u32,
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
    /// More calls inside one another than the machine was given, or more bytes in them than
    /// [`Machine::STACK_BYTES_MAX`]. `at` is the call.
    TooDeep {
        at: Location,
    },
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

impl Machine {
    /// How many bytes the calls that run take together: the locals of each, and 16 bytes
    /// beside them. So calls nest no deeper than 524 288, whatever bound a machine is given.
    pub const STACK_BYTES_MAX: u64 = Memory::BYTES_MAX;

    /// A machine that runs `fuel` steps at most, a step a statement or the end of a block,
    /// and `calls_max` calls inside one another, the first among them. Whoever runs a program
    /// that was asked for gives all of both, and only [`Machine::STACK_BYTES_MAX`] ends it.
    pub fn new(fuel: u64, calls_max: u32) -> Self {
        Self {
            memory: Memory::default(),
            frames: Vec::new(),
            calls_max,
            fuel,
            args: Vec::new(),
            is_waiting: false,
        }
    }

    /// Calls a function that takes nothing, and runs until the run stops. `program` is
    /// checked, has no error and nothing that [`Program::not_run_yet`] names, and the machine
    /// is in no run: it ran nothing yet, or what it ran returned.
    pub fn call(&mut self, program: &Program, entry: DefId) -> Outcome {
        assert!(
            program.is_sound(),
            "the program is checked and has no error"
        );
        assert!(program.unrun.is_none(), "the program holds no reference");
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
        let declared = program.signature(callee).ret;
        // A function that never returns has no result at all.
        if program.is_never(declared) || Repr::Scalar(result.scalar()) != program.repr(declared) {
            return Err(WrongType);
        }
        let (scalar, bits) = (result.scalar(), result.bits());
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
        if self.frames.len() == index::to_usize(self.calls_max) {
            return Err(Full);
        }
        let mir = program.mir(def);
        let sizes = mir.locals.iter().map(|local| Self::size(program, local.ty));
        let locals = self.memory.enter(sizes)?;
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
                let (place, value) = match mir.statements[nth] {
                    Statement::Assign(place, value) => (place, value),
                    // No byte of it is set: it begins with its call, or after it ended.
                    Statement::StorageLive(_) => continue,
                    Statement::StorageDead(local) => {
                        let local = AllocationId::new(locals + local.index());
                        self.memory.unset(local);
                        continue;
                    }
                };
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
                // No type has a destructor yet: a value that ends calls nothing.
                Terminator::Goto(target) | Terminator::Drop { next: target, .. } => {
                    block_id = target;
                }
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
                        self.memory.leave(locals);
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
                    self.memory.leave(locals);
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
        let Slot { offset, ty } = mir.locate(program, place);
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
            Operand::Const(value) => {
                let value = program.values[value];
                return Ok((value.scalar(), value.bits()));
            }
        };
        let (at, ty) = Self::pointer(program, mir, locals, place);
        let Repr::Scalar(scalar) = program.repr(ty) else {
            unreachable!("an operand that is computed with fits a register");
        };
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
                let value = program.values[value];
                self.memory.write(to, value.scalar().size(), value.bits())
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
            Rvalue::Ref { .. } => unreachable!("a program with a reference does not run yet"),
            Rvalue::Aggregate { ty, fields } => {
                for (nth, &operand) in (0..).zip(&mir.operands[fields]) {
                    let field = program.field_slot(ty, nth);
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
