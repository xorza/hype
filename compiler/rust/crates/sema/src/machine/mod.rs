use alloc::vec;
use alloc::vec::Vec;

use collections::{Id, IndexMap, index};
use source::Location;
use syntax::{IntType, NodeId};

use crate::machine::kept::Kept;
use crate::machine::memory::{AllocationId, Full, Memory, Pointer};
use crate::mir::{
    BlockId, Callee, LocalId, Measure, Mir, Operand, Place, Projection, Rvalue, Statement,
    Terminator,
};
use crate::program::Program;
use crate::program::comptime_value::{Constant, GlobalData, GlobalId, GlobalLink, LinkTarget};
use crate::program::def::DefId;
use crate::program::instance::InstanceId;
use crate::program::intrinsic::Intrinsic;
use crate::program::lang::LangItem;
use crate::program::second_word::SecondWord;
use crate::program::ty::{TyId, TyKind};
use crate::program::vtable::VTableId;
use crate::value::Value;
use crate::value::bin_op::BinOp;
use crate::value::conversion::{Conversion, ConvertTy};
use crate::value::float_math;
use crate::value::int;
use crate::value::layout::Layout;
use crate::value::panic_kind::PanicKind;
use crate::value::scalar::{Repr, Scalar};
use crate::value::un_op::UnOp;
use crate::value::undefined::Undefined;

mod kept;
mod memory;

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
    args: Vec<ExternArg>,
    /// What the library's `panic` wrote.
    panic_text: Vec<u8>,
    /// Where the text of each string literal is that the run reached.
    texts: IndexMap<Id<str>, Pointer>,
    /// Where the program's data is that the run reached.
    globals: IndexMap<GlobalId, Pointer>,
    /// What each of the memory's data is, in the order held: `None` for what is no program's.
    held: Vec<Option<LinkTarget>>,
    /// Whether the run stopped at an external call, whose result it waits for.
    is_waiting: bool,
    /// The words the program starts with, where the run was given them.
    start: Option<Pointer>,
    /// Where the result of the function called first is, once it returned.
    result: Option<Pointer>,
}

/// What the function called first returned, as comptime keeps it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Returned {
    /// A number, a `bool`, `()`, or a `&Str` that is a string literal's text whole.
    Value(Value),
    /// A value whose references are all to data of the program, or to blocks of the heap that were
    /// not freed.
    Constant {
        value: Constant,
        /// The program's next globals, in their order: each refers to those before it alone.
        blocks: Vec<BlockData>,
    },
}

/// Why comptime keeps nothing of what the function called first returned.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Unkept {
    Undefined(Undefined),
    /// It refers to a function or to a table of them, which no data stands for.
    Reference,
    /// It refers to a block of the heap by a pointer or by a `&mut`, as what frees one does.
    Held,
}

impl From<Undefined> for Unkept {
    fn from(what: Undefined) -> Self {
        Self::Undefined(what)
    }
}

/// What the result refers to of a block of the heap, from the block's start on, as data.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct BlockData {
    pub(crate) align: u64,
    pub(crate) data: Constant,
}

#[derive(Debug, Clone, Copy)]
struct Frame {
    instance: InstanceId,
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

/// A call the run stops at, for its host to answer: with [`Machine::args`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ExternCall {
    /// Of an external function.
    Function { callee: DefId },
    /// Of the system: `syscall`, whose first argument is the call's number.
    Syscall,
}

/// An argument of an external call.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ExternArg {
    Value(Value),
    /// A pointer, or the address of one: what it points to is reached through the machine,
    /// as the run has no address.
    Pointer(ExternPointer),
}

/// A place in the memory of a run, as its host sees it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ExternPointer(Pointer);

/// The result of an external call, as its host gives it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ExternResult {
    /// `Value::Unit` of a function that returns nothing.
    Value(Value),
    Pointer(ExternPointer),
}

impl ExternResult {
    /// What a register holds it as: `None` of a text, which fits none.
    const fn scalar(self) -> Option<Scalar> {
        match self {
            Self::Value(Value::Str(_)) => None,
            Self::Value(value) => Some(value.scalar()),
            Self::Pointer(_) => Some(Scalar::Pointer),
        }
    }
}

/// A result of another type than the external function declares.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct WrongType;

/// Where a place is, and what it holds.
#[derive(Debug, Clone, Copy)]
struct Located {
    at: Pointer,
    ty: TyId,
    /// The number of values of a slice, which its reference held: none for any other type.
    len: Option<u64>,
}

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
    /// How a position and a length are held.
    const USIZE: Scalar = Scalar::Int(IntType::Usize);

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
            panic_text: Vec::new(),
            texts: IndexMap::new(),
            globals: IndexMap::new(),
            held: Vec::new(),
            is_waiting: false,
            start: None,
            result: None,
        }
    }

    /// Starts the run as a system does that gives a program nothing but asks to be asked: each
    /// word of `start_data` is zero. `None` where they do not fit the heap. Before the run's one
    /// call.
    pub fn start(&mut self) -> Option<()> {
        assert!(self.memory.is_empty(), "a run is started before its call");
        self.give_words().map(|_| ())
    }

    /// The words of `start_data`, each zero.
    fn give_words(&mut self) -> Option<Pointer> {
        let words = [0; size_of::<u64>() * Intrinsic::START_WORDS as usize];
        let ExternPointer(start) = self.give(&words, Layout::POINTER.align)?;
        self.start = Some(start);
        Some(start)
    }

    /// Gives the run what a system starts a program with: its arguments, the program's name the
    /// first, and its environment, each a `NAME=value`. `None` where they do not fit the heap.
    /// Before the run's one call.
    pub fn start_with(&mut self, args: &[Vec<u8>], vars: &[Vec<u8>]) -> Option<()> {
        assert!(self.memory.is_empty(), "a run is started before its call");
        let args_at = self.texts_list(args)?;
        let vars_at = self.texts_list(vars)?;
        let start = self.give_words()?;
        let word = |nth| {
            let mut at = start;
            at.offset = nth * Layout::POINTER.size;
            at
        };
        let count = u64::try_from(args.len()).expect("a `usize` is 64 bits at most");
        let memory = &mut self.memory;
        let written = memory
            .write(word(0), Layout::POINTER.size, count)
            .and_then(|()| memory.write_pointer(word(1), args_at))
            .and_then(|()| memory.write_pointer(word(2), vars_at));
        written.expect("the block has as many words");
        Some(())
    }

    /// Pointers to `texts`, each ended by a zero, and a null one after them, as C has a list.
    fn texts_list(&mut self, texts: &[Vec<u8>]) -> Option<Pointer> {
        let size = Layout::POINTER.size;
        let nulls = vec![0; (texts.len() + 1) * size_of::<u64>()];
        let ExternPointer(list) = self.give(&nulls, Layout::POINTER.align)?;
        let mut to = list;
        let mut ended = Vec::new();
        for text in texts {
            ended.clear();
            ended.extend_from_slice(text);
            ended.push(0);
            let ExternPointer(at) = self.give(&ended, 1)?;
            let written = self.memory.write_pointer(to, at);
            written.expect("the list has room for each");
            to.offset += size;
        }
        Some(list)
    }

    /// Calls a function that takes nothing, or values of no bytes, as `main` its heap, and
    /// runs until the run stops. Every function the
    /// call reaches has its body, as a program checked with no error has, and the machine ran
    /// nothing yet.
    pub fn call(&mut self, program: &Program, entry: InstanceId) -> Outcome {
        assert!(self.memory.is_empty(), "a machine makes one call");
        let mir = program.mir(entry);
        for local in (0..mir.param_count).map(Mir::param) {
            // What `main` is passed for an effect is a reference to nothing.
            let given = match program.types[mir.locals[local].ty] {
                TyKind::Ref { pointee, .. } => pointee,
                _ => mir.locals[local].ty,
            };
            assert_eq!(
                Self::size(program, given),
                0,
                "the function called first is given nothing"
            );
        }
        // Where the effects `main` uses are implemented, each of no bytes.
        let implementation = self.memory.data(&[], 1, Vec::new());
        self.held.push(None);
        if self.enter(program, entry).is_err() {
            let at = program.def_location(program.instance(entry).def);
            return Outcome::TooDeep { at };
        }
        let locals = self.frames.last().expect("entered above").locals;
        for local in (0..mir.param_count).map(Mir::param) {
            if let TyKind::Ref { .. } = program.types[mir.locals[local].ty] {
                let at = AllocationId::new(locals + local.index());
                let written = self
                    .memory
                    .write_pointer(self.memory.start(at), implementation);
                written.expect("a parameter's local holds what its type is");
            }
        }
        self.run(program)
    }

    /// The status the program ends with, once its `entry` returned: what it returned, or 0
    /// where that is nothing.
    pub fn status(&self, program: &Program, entry: InstanceId) -> u8 {
        let (_, ret) = program.signature_types(entry);
        let status = match self.result(program, ret) {
            Ok(Returned::Value(Value::Unit)) => 0,
            Ok(Returned::Value(value)) => value.bits(),
            other => unreachable!("{other:?} is no status"),
        };
        u8::try_from(status).expect("a program ends with nothing or a `u8`")
    }

    /// The arguments of the external call the run stopped at, each of the type the function
    /// declares.
    pub fn args(&self) -> &[ExternArg] {
        assert!(self.is_waiting, "the run did not stop at an external call");
        &self.args
    }

    /// What the library's `panic` wrote before the run stopped, which stands before the line
    /// of what stopped it: the whole of that line, where it is [`PanicKind::Message`].
    pub fn panic_text(&self) -> &[u8] {
        &self.panic_text
    }

    /// Where the external call is that the run stopped at.
    pub fn waits_at(&self, program: &Program) -> Location {
        assert!(self.is_waiting, "the run did not stop at an external call");
        let frame = self.frames.last().expect("a call waits in a frame");
        let node = program.mir(frame.instance).blocks[frame.block].node;
        program.location(program.instance(frame.instance).def, node)
    }

    /// The `size` bytes from `at` on, which the program lends an external call.
    pub fn lent(&self, at: ExternPointer, size: u64) -> Result<&[u8], Undefined> {
        self.memory.bytes(at.0, size)
    }

    /// The bytes from `at` on to the first zero, a text as C has one.
    pub fn lent_text(&self, at: ExternPointer) -> Result<&[u8], Undefined> {
        self.memory.text(at.0, 1)
    }

    /// The bytes from `at` on to the first zero of two bytes, a text as Windows has one.
    pub fn lent_wide_text(&self, at: ExternPointer) -> Result<&[u8], Undefined> {
        self.memory.text(at.0, 2)
    }

    /// Writes `bytes` from `at` on, as an external call fills a buffer it is lent.
    pub fn fill(&mut self, at: ExternPointer, bytes: &[u8]) -> Result<(), Undefined> {
        self.memory.write_bytes(at.0, bytes)
    }

    /// Memory of the run that an external call gives the program, of `bytes` at a multiple of
    /// `align`: `None` where the heap is full.
    pub fn give(&mut self, bytes: &[u8], align: u64) -> Option<ExternPointer> {
        let size = u64::try_from(bytes.len()).expect("a `usize` is 64 bits at most");
        let at = self.memory.heap_alloc(Layout { size, align }).ok()?;
        let written = self.memory.write_bytes(at, bytes);
        written.expect("the block has as many bytes");
        Some(ExternPointer(at))
    }

    /// Whether the function the run waits for returns what `result` is, so whoever answers it
    /// may ask before it does anything.
    pub fn waits_for(&self, program: &Program, result: ExternResult) -> bool {
        assert!(self.is_waiting, "the run did not stop at an external call");
        let frame = *self.frames.last().expect("a call waits in a frame");
        let mir = program.mir(frame.instance);
        let Terminator::Call {
            callee: Callee::Instance(callee),
            ..
        } = mir.blocks[frame.block].terminator
        else {
            unreachable!("a call waits at its block's end");
        };
        let (_, declared) = program.signature_types(callee);
        // One that never returns has no result at all, and none returns a text.
        result.scalar().is_some_and(|scalar| {
            !program.is_never(declared) && Repr::Scalar(scalar) == program.repr(declared)
        })
    }

    /// Gives the external call the run stopped at its result, and runs on. A result of
    /// another type than the function declares is refused, and the call still waits.
    pub fn resume(
        &mut self,
        program: &Program,
        result: ExternResult,
    ) -> Result<Outcome, WrongType> {
        if !self.waits_for(program, result) {
            return Err(WrongType);
        }
        let frame = *self.frames.last().expect("a call waits in a frame");
        let mir = program.mir(frame.instance);
        let Terminator::Call { dest, next, .. } = mir.blocks[frame.block].terminator else {
            unreachable!("a call waits at its block's end");
        };
        self.is_waiting = false;
        let to = self.place(program, mir, frame.locals, dest);
        let written = to.and_then(|to| match result {
            ExternResult::Value(value) => {
                let size = value.scalar().size();
                self.memory.write(to.at, size, value.bits())
            }
            ExternResult::Pointer(at) => self.memory.write_pointer(to.at, at.0),
        });
        if let Err(what) = written {
            let block = &mir.blocks[frame.block];
            let at = program.location(program.instance(frame.instance).def, block.node);
            return Ok(Outcome::Undefined { what, at });
        }
        self.frames
            .last_mut()
            .expect("a call waits in a frame")
            .block = next;
        Ok(self.run(program))
    }

    /// Begins a call: a frame, and an allocation for each local of the function.
    fn enter(&mut self, program: &Program, instance: InstanceId) -> Result<(), Full> {
        if self.frames.len() == index::to_usize(self.calls_max) {
            return Err(Full);
        }
        let mir = program.mir(instance);
        let layouts = mir.locals.iter().map(|local| {
            let layout = program.layout(local.ty);
            layout.expect("a type in a checked body has a layout")
        });
        let locals = self.memory.enter(layouts)?;
        self.frames.push(Frame {
            instance,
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
        let mir = program.mir(frame.instance);
        let locals = frame.locals;
        let def = program.instance(frame.instance).def;
        let at = |node: NodeId| program.node_location(program.def_file(def), node);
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
                    // No byte of it is set: it begins with its call, or after it ended. And a
                    // place taken apart keeps its bytes, which nothing reads again.
                    Statement::StorageLive(_) | Statement::Deinit(_) => continue,
                    Statement::StorageDead(local) => {
                        let local = AllocationId::new(locals + local.index());
                        self.memory.renew(local);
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
                // A drop left ends a value that runs nothing: one that runs a destructor is
                // written out as its calls.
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
                Terminator::Assert { cond, kind, next } => {
                    match self.scalar(program, mir, locals, cond) {
                        Ok((_, 1)) => block_id = next,
                        Ok((_, bits)) => {
                            debug_assert_eq!(bits, 0, "a `bool` is 0 or 1");
                            let at = match (kind, &*self.frames) {
                                // The library's `panic` and what compares two values are where
                                // the program calls them.
                                (PanicKind::Message, frames) => {
                                    let caller = frames.iter().rfind(|frame| {
                                        let def = program.instance(frame.instance).def;
                                        !LangItem::PLACED
                                            .iter()
                                            .any(|&item| program.lang.get(item) == Some(def))
                                    });
                                    let caller = caller.expect("the program calls them");
                                    let mir = program.mir(caller.instance);
                                    let def = program.instance(caller.instance).def;
                                    program.location(def, mir.blocks[caller.block].node)
                                }
                                _ => at(block.node),
                            };
                            return Some(Outcome::Panicked { kind, at });
                        }
                        Err(what) => return undefined(what),
                    }
                }
                Terminator::Call {
                    callee,
                    args,
                    dest,
                    next,
                } => {
                    let args = &mir.operands[args];
                    let (callee, through) = match callee {
                        Callee::Instance(callee) => (callee, false),
                        Callee::Virtual { slot, .. } => {
                            match self.table_of(program, mir, locals, args[0]) {
                                Ok(table) => {
                                    (program.tables.slots(table)[index::to_usize(slot)], true)
                                }
                                Err(what) => return undefined(what),
                            }
                        }
                        Callee::Item { .. } | Callee::Fn(_) => {
                            unreachable!("a call of a body that runs is of its instance")
                        }
                    };
                    self.frames.last_mut().expect("a frame runs").block = block_id;
                    if let Some(intrinsic) = program.intrinsic_of(callee) {
                        if let Intrinsic::Syscall | Intrinsic::Clone | Intrinsic::CloneChild =
                            intrinsic
                        {
                            self.args.clear();
                            for &arg in args {
                                match self.extern_word(program, mir, locals, arg) {
                                    Ok(arg) => self.args.push(arg),
                                    Err(what) => return undefined(what),
                                }
                            }
                            self.is_waiting = true;
                            return Some(Outcome::Extern(ExternCall::Syscall));
                        }
                        if intrinsic == Intrinsic::PanicText {
                            if let Err(what) = self.write_panic(program, mir, locals, args[0]) {
                                return undefined(what);
                            }
                            block_id = next;
                            continue;
                        }
                        if let Err(what) =
                            self.memory_call(program, mir, locals, intrinsic, args, dest)
                        {
                            return undefined(what);
                        }
                        block_id = next;
                        continue;
                    }
                    if program.is_extern(callee) {
                        self.args.clear();
                        for &arg in args {
                            match self.extern_word(program, mir, locals, arg) {
                                Ok(arg) => self.args.push(arg),
                                Err(what) => return undefined(what),
                            }
                        }
                        self.is_waiting = true;
                        let callee = program.instance(callee).def;
                        return Some(Outcome::Extern(ExternCall::Function { callee }));
                    }
                    if self.enter(program, callee).is_err() {
                        return Some(Outcome::TooDeep { at: at(block.node) });
                    }
                    let callee_mir = program.mir(callee);
                    let callee_locals = self.frames.last().expect("entered above").locals;
                    for (nth, &arg) in (0..).zip(args) {
                        let param = Mir::param(nth);
                        let to = AllocationId::new(callee_locals + param.index());
                        let to = self.memory.start(to);
                        let ty = callee_mir.locals[param].ty;
                        // A closure a `fn` owns is given where it is, and its function takes
                        // it by value.
                        let stored = if through
                            && nth == 0
                            && !matches!(program.types[ty], TyKind::Ref { .. } | TyKind::Ptr { .. })
                        {
                            self.given_where(program, mir, locals, arg, to, ty)
                        } else {
                            self.store(program, mir, locals, arg, to, ty)
                        };
                        if let Err(what) = stored {
                            return undefined(what);
                        }
                    }
                    return None;
                }
                Terminator::Return => {
                    self.frames.pop();
                    let result = AllocationId::new(locals + Mir::RESULT.index());
                    let result = self.memory.start(result);
                    let Some(&caller) = self.frames.last() else {
                        // Its locals stay, for its result to be read.
                        self.result = Some(result);
                        return Some(Outcome::Returned);
                    };
                    let caller_mir = program.mir(caller.instance);
                    let call = &caller_mir.blocks[caller.block];
                    let Terminator::Call { dest, next, .. } = call.terminator else {
                        unreachable!("a caller waits at a call");
                    };
                    // The result goes to its place as the caller has it when the call ends.
                    let copied = self
                        .place(program, caller_mir, caller.locals, dest)
                        .and_then(|to| self.memory.copy(result, to.at, Self::size(program, to.ty)));
                    self.memory.leave(locals);
                    if let Err(what) = copied {
                        let at = program.location(program.instance(caller.instance).def, call.node);
                        return Some(Outcome::Undefined { what, at });
                    }
                    self.frames.last_mut().expect("the caller's frame").block = next;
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

    /// Where a place of the frame whose locals start at `locals` is, the type it holds, and
    /// the number of values of a slice: through each reference on the way, which may reach
    /// nothing, and each index, which may be past the last value.
    fn place(
        &self,
        program: &Program,
        mir: &Mir,
        locals: u32,
        place: Place,
    ) -> Result<Located, Undefined> {
        let local = |local: LocalId| AllocationId::new(locals + local.index());
        let mut at = self.memory.start(local(place.local));
        let mut ty = mir.locals[place.local].ty;
        let mut len = None;
        for &projection in mir.projection(place) {
            match projection {
                Projection::Field(field) => {
                    let field = program.field_slot(ty, field);
                    // Inside a value, whose size is bounded.
                    at.offset += field.offset;
                    ty = field.ty;
                }
                Projection::VariantField { variant, field } => {
                    let field = program.variant_field_slot(ty, variant, field);
                    at.offset += field.offset;
                    ty = field.ty;
                }
                Projection::Deref => {
                    len = match program.repr(ty) {
                        Repr::Pair(..) => {
                            let mut second = at;
                            second.offset += Repr::PAIR_SECOND;
                            Some(self.memory.read(second, Self::USIZE.size())?)
                        }
                        Repr::Scalar(_) | Repr::Aggregate => None,
                    };
                    let through = ty;
                    at = self.memory.read_pointer(at)?;
                    ty = program.pointee(ty);
                    // A reference is aligned as it is made; a pointer, where it is read
                    // through.
                    if let TyKind::Ptr { .. } = program.types[through] {
                        self.memory
                            .aligned(at, Self::measured(program, ty, len).align)?;
                    }
                }
                Projection::Index(index) => {
                    let index = self.usize(local(index))?;
                    let count = Self::count(program, ty, len.take());
                    if index >= count {
                        return Err(Undefined::OutOfBounds);
                    }
                    ty = program.elem(ty);
                    at.offset += index * program.stride(ty);
                }
                Projection::Range { start, end } => {
                    let (start, end) = (self.usize(local(start))?, self.usize(local(end))?);
                    let count = Self::count(program, ty, len);
                    if start > end || end > count {
                        return Err(Undefined::OutOfBounds);
                    }
                    let elem = program.elem(ty);
                    at.offset += start * program.stride(elem);
                    len = Some(end - start);
                    ty = program.range_ty(ty);
                }
            }
        }
        Ok(Located { at, ty, len })
    }

    /// The size of a value of `ty`, and what its address is a multiple of: where the type
    /// states no size, `second` is the word after the address.
    fn measured(program: &Program, ty: TyId, second: Option<u64>) -> Layout {
        let layout = |ty| {
            let layout = program.layout(ty);
            layout.expect("a type in a checked body has a layout")
        };
        if !program.is_unsized(ty) {
            return layout(ty);
        }
        let second = second.expect("the address of a value of no size is two words");
        match program.second_word(ty) {
            SecondWord::Count(elem) => Layout {
                size: elem.size.saturating_mul(second),
                align: elem.align,
            },
            SecondWord::Table => layout(program.vtable_ty(Self::table(second))),
        }
    }

    /// The table a second word names.
    fn table(second: u64) -> VTableId {
        VTableId::new(u32::try_from(second).expect("a table's id is one a reference was given"))
    }

    /// The number of values of an array or a slice, `ty`: what its type states, or else
    /// `len`, what the reference it is reached through holds.
    fn count(program: &Program, ty: TyId, len: Option<u64>) -> u64 {
        let count = program.array_len(ty).or(len);
        count.expect("a slice is reached through a reference, which holds its number of values")
    }

    /// The `usize` a local holds.
    fn usize(&self, local: AllocationId) -> Result<u64, Undefined> {
        self.memory
            .read(self.memory.start(local), Self::USIZE.size())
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
                let value = program.types.values[value];
                return Ok((value.scalar(), value.bits()));
            }
        };
        let Located { at, ty, .. } = self.place(program, mir, locals, place)?;
        let Repr::Scalar(scalar) = program.repr(ty) else {
            unreachable!("an operand that is computed with fits a register");
        };
        let raw = self.memory.read(at, scalar.size())?;
        Ok((
            scalar,
            match scalar {
                // Held extended to its bytes, which a narrower read cuts off.
                Scalar::Int(ty) => int::extend(ty, raw),
                Scalar::Bool if raw > 1 => return Err(Undefined::Invalid),
                Scalar::Char if Scalar::char(raw).is_none() => return Err(Undefined::Invalid),
                Scalar::Bool | Scalar::Char | Scalar::Float(_) | Scalar::Pointer | Scalar::Unit => {
                    raw
                }
            },
        ))
    }

    /// Where the text of a string literal is, and its length.
    fn literal(&mut self, program: &Program, text: Id<str>) -> (Pointer, u64) {
        let bytes = program.text(text).as_bytes();
        let at = self.texts.get(&text).copied().unwrap_or_else(|| {
            let at = self.memory.data(bytes, 1, Vec::new());
            self.held.push(Some(LinkTarget::Text(text)));
            self.texts.insert(text, at);
            at
        });
        (at, program.text_len(text))
    }

    /// Where the program's data `global` is.
    fn global(&mut self, program: &Program, global: GlobalId) -> Pointer {
        if let Some(&at) = self.globals.get(&global) {
            return at;
        }
        // Each waits for what it refers to, which was made before it, so this ends.
        let mut open = vec![global];
        while let Some(&next) = open.last() {
            let waiting = open.len();
            let GlobalData { ty, bytes, links } = program.global(next);
            let mut pointers = Vec::with_capacity(links.len());
            for link in links {
                let mut to = match link.target {
                    LinkTarget::Text(text) => self.literal(program, text).0,
                    LinkTarget::Global(target) => {
                        let Some(&at) = self.globals.get(&target) else {
                            open.push(target);
                            continue;
                        };
                        at
                    }
                };
                to.offset = link.offset;
                pointers.push((link.at, to));
            }
            if open.len() > waiting {
                continue;
            }
            open.pop();
            if self.globals.contains_key(&next) {
                continue;
            }
            let layout = program.layout(ty);
            let align = layout.expect("a constant's type is no error").align;
            let at = self.memory.data(bytes, align, pointers);
            self.held.push(Some(LinkTarget::Global(next)));
            self.globals.insert(next, at);
        }
        *self.globals.get(&global).expect("it was made last")
    }

    /// An operand that fits a register, as an external call takes it: a pointer, or a number
    /// that is the address of one, by what it points to.
    fn extern_word(
        &self,
        program: &Program,
        mir: &Mir,
        locals: u32,
        operand: Operand,
    ) -> Result<ExternArg, Undefined> {
        if let Operand::Copy(place) | Operand::Move(place) = operand {
            let Located { at, ty, .. } = self.place(program, mir, locals, place)?;
            let is_pointer = program.repr(ty) == Repr::Scalar(Scalar::Pointer);
            if is_pointer || self.memory.has_pointers(at, Self::size(program, ty)) {
                let pointer = self.memory.read_pointer(at)?;
                return Ok(ExternArg::Pointer(ExternPointer(pointer)));
            }
        }
        let (scalar, bits) = self.scalar(program, mir, locals, operand)?;
        Ok(ExternArg::Value(scalar.value(bits)))
    }

    /// Puts the bytes a `&Str` operand refers to after what a panic wrote.
    fn write_panic(
        &mut self,
        program: &Program,
        mir: &Mir,
        locals: u32,
        operand: Operand,
    ) -> Result<(), Undefined> {
        let (bytes, len) = match operand {
            Operand::Const(value) => {
                let Value::Str(text) = program.types.values[value] else {
                    unreachable!("a `&Str` constant is a text");
                };
                self.literal(program, text)
            }
            Operand::Copy(place) | Operand::Move(place) => {
                let at = self.place(program, mir, locals, place)?.at;
                let mut len = at;
                // Inside the reference, whose size is two words.
                len.offset += Repr::PAIR_SECOND;
                (
                    self.memory.read_pointer(at)?,
                    self.memory.read(len, Self::USIZE.size())?,
                )
            }
        };
        self.panic_text
            .extend_from_slice(self.memory.bytes(bytes, len)?);
        Ok(())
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
            // A value that fits a register is read as its type, as Miri checks a typed
            // copy: a pointer is one, and a number holds no byte of one, but a `usize` that
            // is the address of one whole.
            Operand::Copy(place) | Operand::Move(place) => match program.repr(ty) {
                Repr::Scalar(Scalar::Pointer) => {
                    let from = self.place(program, mir, locals, place)?.at;
                    let pointer = self.memory.read_pointer(from)?;
                    self.memory.write_pointer(to, pointer)
                }
                Repr::Scalar(scalar) => match self.scalar(program, mir, locals, operand) {
                    Ok((_, bits)) => self.memory.write(to, scalar.size(), bits),
                    Err(Undefined::PointerRead) if scalar == Self::USIZE => {
                        let from = self.place(program, mir, locals, place)?.at;
                        let pointer = self.memory.read_pointer(from)?;
                        self.memory.write_pointer(to, pointer)
                    }
                    Err(what) => Err(what),
                },
                Repr::Pair(..) | Repr::Aggregate => {
                    let from = self.place(program, mir, locals, place)?.at;
                    self.memory.copy(from, to, Self::size(program, ty))
                }
            },
            Operand::Const(value) => match program.types.values[value] {
                // A `&Str`: where the text is, then its length.
                Value::Str(text) => {
                    let (bytes, len) = self.literal(program, text);
                    self.memory.write_pointer(to, bytes)?;
                    let mut to = to;
                    to.offset += Repr::PAIR_SECOND;
                    self.memory.write(to, Self::USIZE.size(), len)
                }
                value => self.memory.write(to, value.scalar().size(), value.bits()),
            },
        }
    }

    /// What the function called first returned, of the type `ty`.
    pub(crate) fn result(&self, program: &Program, ty: TyId) -> Result<Returned, Unkept> {
        // A closure's type is of the body it is written in alone.
        if program.types.facts(ty).holds_closure {
            return Err(Unkept::Reference);
        }
        let at = self.result.expect("the function called first returned");
        let size = Self::size(program, ty);
        match program.repr(ty) {
            Repr::Scalar(Scalar::Pointer) | Repr::Pair(..) | Repr::Aggregate => {}
            // The address of a pointer, which no number is known for.
            Repr::Scalar(_) if self.memory.has_pointers(at, size) => {
                return Err(Unkept::Reference);
            }
            Repr::Scalar(scalar) => {
                let bits = self.memory.read(at, scalar.size())?;
                let bits = match scalar {
                    Scalar::Int(ty) => int::extend(ty, bits),
                    _ => bits,
                };
                return Ok(Returned::Value(scalar.value(bits)));
            }
        }
        let kept = Kept::new(&self.memory, &self.held, program, at, ty)?;
        let Constant { bytes, links } = kept.value()?;
        if let TyKind::Ref { pointee, .. } = program.types[ty]
            && program.types[pointee] == TyKind::Str
            && let [
                GlobalLink {
                    target: LinkTarget::Text(text),
                    offset: 0,
                    ..
                },
            ] = links[..]
            && bytes[Repr::PAIR_SECOND as usize..] == program.text_len(text).to_le_bytes()
        {
            return Ok(Returned::Value(Value::Str(text)));
        }
        Ok(Returned::Constant {
            value: Constant { bytes, links },
            blocks: kept.blocks()?,
        })
    }

    fn assign(
        &mut self,
        program: &Program,
        mir: &Mir,
        locals: u32,
        place: Place,
        value: Rvalue,
    ) -> Result<(), Stop> {
        let Located { at: to, ty, .. } = self.place(program, mir, locals, place)?;
        match value {
            Rvalue::Use(operand) => self.store(program, mir, locals, operand, to, ty)?,
            Rvalue::Binary { op, lhs, rhs } => {
                let operands = [lhs, rhs].map(|operand| self.scalar(program, mir, locals, operand));
                // A pointer has no address, which is known all the same to be no zero.
                if let [Err(Undefined::PointerRead), Ok((_, 0))]
                | [Ok((_, 0)), Err(Undefined::PointerRead)] = operands
                    && let BinOp::Eq | BinOp::Ne = op
                {
                    let is_other = u64::from(op == BinOp::Ne);
                    self.memory.write(to, Scalar::Bool.size(), is_other)?;
                    return Ok(());
                }
                let [lhs, rhs] = operands;
                let ((scalar, lhs), (_, rhs)) = (lhs?, rhs?);
                let bits = match scalar {
                    Scalar::Int(ty) => op.eval_int(ty, lhs, rhs)?,
                    Scalar::Char => op.eval_int(Scalar::CHAR_NUMBER, lhs, rhs)?,
                    Scalar::Float(ty) => op.eval_float(ty, lhs, rhs),
                    Scalar::Bool => u64::from(op.eval_bool(lhs != 0, rhs != 0)),
                    Scalar::Pointer | Scalar::Unit => unreachable!("no operator takes {scalar:?}"),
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
                    Scalar::Char | Scalar::Pointer | Scalar::Unit => {
                        unreachable!("no operator takes {scalar:?}")
                    }
                };
                self.memory.write(to, scalar.size(), bits)?;
            }
            Rvalue::MulAdd(floats) => {
                let [a, b, c] = floats.map(|operand| self.scalar(program, mir, locals, operand));
                let ((scalar, a), (_, b), (_, c)) = (a?, b?, c?);
                let Scalar::Float(ty) = scalar else {
                    unreachable!("it takes floats, and no {scalar:?}");
                };
                let bits = float_math::mul_add(ty, a, b, c);
                self.memory.write(to, scalar.size(), bits)?;
            }
            Rvalue::Convert {
                conversion,
                operand,
                to: target,
            } => {
                let (scalar, operand) = self.scalar(program, mir, locals, operand)?;
                let from = ConvertTy::of(scalar);
                let from = from.expect("a conversion takes a number or a `char`, as it is checked");
                let bits = conversion.eval(from, target, operand)?;
                let result = match conversion {
                    Conversion::Fits => Scalar::Bool,
                    Conversion::Exact | Conversion::Wrapping => target.scalar(),
                };
                self.memory.write(to, result.size(), bits)?;
            }
            // To a slice, with its number of values after where it is.
            Rvalue::Ref { place, .. } => {
                let lent = self.place(program, mir, locals, place)?;
                self.memory.write_pointer(to, lent.at)?;
                if let Some(len) = lent.len {
                    self.write_second(to, len)?;
                }
            }
            Rvalue::Len(place) => {
                let of = self.place(program, mir, locals, place)?;
                let len = Self::count(program, of.ty, of.len);
                self.memory.write(to, Self::USIZE.size(), len)?;
            }
            Rvalue::Erase { operand, ty } => {
                let (Operand::Copy(reference) | Operand::Move(reference)) = operand else {
                    unreachable!("a reference made a `dyn`'s is no constant");
                };
                let reference = self.place(program, mir, locals, reference)?;
                let pointer = self.memory.read_pointer(reference.at)?;
                self.memory.write_pointer(to, pointer)?;
                let from = program.pointee(reference.ty);
                let of = if let TyKind::Dyn(_) = program.types[from] {
                    program.vtable_ty(self.table_at(reference.at)?)
                } else {
                    from
                };
                let table = program.vtable(of, ty);
                self.write_second(to, u64::from(table.index()))?;
            }
            Rvalue::Own { place, ty } => {
                let closure = self.place(program, mir, locals, place)?;
                self.memory.write_pointer(to, closure.at)?;
                let table = program.vtable(closure.ty, ty);
                self.write_second(to, u64::from(table.index()))?;
            }
            Rvalue::Unsize(operand) => {
                let (Operand::Copy(reference) | Operand::Move(reference)) = operand else {
                    unreachable!("a reference to an array is no constant");
                };
                let reference = self.place(program, mir, locals, reference)?;
                let array = program.pointee(reference.ty);
                let pointer = self.memory.read_pointer(reference.at)?;
                self.memory.write_pointer(to, pointer)?;
                let len = program.array_len(array);
                self.write_second(to, len.expect("an array states its number of values"))?;
            }
            Rvalue::LendConstant { .. } => {
                unreachable!("a body that runs names what each constant computed")
            }
            Rvalue::Lend(global) => {
                let at = self.global(program, global);
                self.memory.write_pointer(to, at)?;
            }
            Rvalue::Aggregate { ty, fields } => {
                for (nth, &operand) in (0..).zip(&mir.operands[fields]) {
                    let field = program.field_slot(ty, nth);
                    let mut to = to;
                    to.offset += field.offset;
                    self.store(program, mir, locals, operand, to, field.ty)?;
                }
            }
            // The first, then what is written copied after itself, twice as much each time.
            Rvalue::Repeat { ty, value } => {
                let elem = program.field_slot(ty, 0).ty;
                let size = Self::size(program, ty);
                if size > 0 {
                    self.store(program, mir, locals, value, to, elem)?;
                }
                let mut written = program.stride(elem);
                while written < size {
                    let next = written.min(size - written);
                    let mut end = to;
                    end.offset += written;
                    self.memory.copy(to, end, next)?;
                    written += next;
                }
            }
            // The tag, then the variant's fields: the bytes of the others stay as they were.
            Rvalue::Variant {
                ty,
                variant,
                fields,
            } => {
                let tag = Scalar::Int(program.tag(ty));
                self.memory.write(to, tag.size(), u64::from(variant))?;
                for (nth, &operand) in (0..).zip(&mir.operands[fields]) {
                    let field = program.variant_field_slot(ty, variant, nth);
                    let mut to = to;
                    to.offset += field.offset;
                    self.store(program, mir, locals, operand, to, field.ty)?;
                }
            }
            Rvalue::Discriminant(place) => {
                let of = self.place(program, mir, locals, place)?;
                let tag = Scalar::Int(program.tag(of.ty));
                let bits = self.memory.read(of.at, tag.size())?;
                if bits
                    >= u64::try_from(program.variants_of(of.ty).len())
                        .expect("a `usize` is 64 bits at most")
                {
                    return Err(Undefined::Invalid.into());
                }
                self.memory.write(to, tag.size(), bits)?;
            }
            Rvalue::Pointer(operand) | Rvalue::Cast(operand) => {
                self.store(program, mir, locals, operand, to, ty)?;
            }
            // A pointer of the run has no address: the number is the pointer still, which a
            // system call takes, and undefined where it is computed with.
            Rvalue::Address(operand) => {
                let (Operand::Copy(place) | Operand::Move(place)) = operand else {
                    unreachable!("a pointer is no constant");
                };
                let from = self.place(program, mir, locals, place)?;
                let pointer = self.memory.read_pointer(from.at)?;
                self.memory.write_pointer(to, pointer)?;
            }
            Rvalue::Offset {
                step,
                pointer,
                count,
            } => {
                let (Operand::Copy(pointer) | Operand::Move(pointer)) = pointer else {
                    unreachable!("a pointer is no constant");
                };
                let pointer = self.place(program, mir, locals, pointer)?;
                let (_, count) = self.scalar(program, mir, locals, count)?;
                let stride = program.stride(program.pointee(pointer.ty));
                let at = self.memory.read_pointer(pointer.at)?;
                let moved = self.memory.moved(at, count.checked_mul(stride), step)?;
                self.memory.write_pointer(to, moved)?;
            }
            Rvalue::MeasureOf {
                measure,
                pointer,
                ty,
            } => {
                let (Operand::Copy(pointer) | Operand::Move(pointer)) = pointer else {
                    unreachable!("a pointer is no constant");
                };
                let mut second = self.place(program, mir, locals, pointer)?.at;
                second.offset += Repr::PAIR_SECOND;
                let second = self.memory.read(second, Self::USIZE.size())?;
                let layout = Self::measured(program, ty, Some(second));
                let bits = match measure {
                    Measure::Size => layout.size,
                    Measure::Align => layout.align,
                };
                self.memory.write(to, Self::USIZE.size(), bits)?;
            }
            Rvalue::Measure { measure, ty } => {
                let layout = program.layout(ty);
                let layout = layout.expect("a type in a checked body has a layout");
                let bits = match measure {
                    Measure::Size => layout.size,
                    Measure::Align => layout.align,
                };
                self.memory.write(to, Self::USIZE.size(), bits)?;
            }
            Rvalue::Distance { pointer, origin } => {
                let [pointer, origin] = [pointer, origin].map(|operand| {
                    let (Operand::Copy(place) | Operand::Move(place)) = operand else {
                        unreachable!("a pointer is no constant");
                    };
                    self.place(program, mir, locals, place)
                });
                let (pointer, origin) = (pointer?, origin?);
                let stride = program.stride(program.pointee(pointer.ty));
                let bytes = self.memory.distance(
                    self.memory.read_pointer(pointer.at)?,
                    self.memory.read_pointer(origin.at)?,
                )?;
                let stride = i64::try_from(stride).expect("a value's size is below the memory's");
                if stride == 0 || bytes % stride != 0 {
                    return Err(Undefined::Apart.into());
                }
                self.memory
                    .write(to, Self::USIZE.size(), (bytes / stride).cast_unsigned())?;
            }
            // Its bytes as they are: one of no values may be made of a number.
            Rvalue::Parts { pointer, len } => {
                let (Operand::Copy(pointer) | Operand::Move(pointer)) = pointer else {
                    unreachable!("a pointer is no constant");
                };
                let pointer = self.place(program, mir, locals, pointer)?;
                self.memory
                    .write_pointer(to, self.memory.read_pointer(pointer.at)?)?;
                let (_, len) = self.scalar(program, mir, locals, len)?;
                self.write_second(to, len)?;
            }
            // The bytes of a pointer made of a number hold that number, and reach nothing.
            Rvalue::FromAddress(operand) => {
                let (_, bits) = self.scalar(program, mir, locals, operand)?;
                self.memory.write(to, Self::USIZE.size(), bits)?;
            }
        }
        Ok(())
    }

    /// Runs a call of an intrinsic of memory, of `args`, whose result goes to `dest`. No other
    /// thread runs, so an atomic operation is a plain one, and a lock is 1 where it is held.
    /// A block of the heap is the memory's own, as Miri keeps one allocation a `malloc`, so a
    /// use after a free and a free of what was not given are found.
    fn memory_call(
        &mut self,
        program: &Program,
        mir: &Mir,
        locals: u32,
        intrinsic: Intrinsic,
        args: &[Operand],
        dest: Place,
    ) -> Result<(), Undefined> {
        let number = |machine: &Self, nth: usize| {
            machine
                .scalar(program, mir, locals, args[nth])
                .map(|(_, bits)| bits)
        };
        match intrinsic {
            Intrinsic::HeapAlloc => {
                let layout = Layout {
                    size: number(self, 0)?,
                    align: number(self, 1)?,
                };
                let to = self.place(program, mir, locals, dest)?;
                let option = to.ty;
                let tag = Scalar::Int(program.tag(option));
                let (some, none) = program.option_variants();
                match self.memory.heap_alloc(layout) {
                    Ok(block) => {
                        self.memory.write(to.at, tag.size(), u64::from(some))?;
                        let mut at = to.at;
                        at.offset += program.variant_field_slot(option, some, 0).offset;
                        self.memory.write_pointer(at, block)
                    }
                    Err(Full) => self.memory.write(to.at, tag.size(), u64::from(none)),
                }
            }
            Intrinsic::HeapFree => {
                let block = self.pointer(program, mir, locals, args[0])?;
                let layout = Layout {
                    size: number(self, 1)?,
                    align: number(self, 2)?,
                };
                self.memory.heap_free(block, layout)
            }
            Intrinsic::CopyBytes => {
                let from = self.pointer(program, mir, locals, args[0])?;
                let to = self.pointer(program, mir, locals, args[1])?;
                let size = number(self, 2)?;
                if from.overlaps(to, size) {
                    return Err(Undefined::Overlap);
                }
                self.memory.copy(from, to, size)
            }
            Intrinsic::RandomWord => {
                let to = self.place(program, mir, locals, dest)?;
                self.memory.write(to.at, 8, Intrinsic::FIXED_WORD)
            }
            Intrinsic::AtomicLoad => {
                let bits = self
                    .memory
                    .read(self.word(program, mir, locals, args[0])?, 8)?;
                let to = self.place(program, mir, locals, dest)?;
                self.memory.write(to.at, 8, bits)
            }
            Intrinsic::AtomicStore => {
                let at = self.word(program, mir, locals, args[0])?;
                self.memory.write(at, 8, number(self, 1)?)
            }
            Intrinsic::AtomicSwap => {
                let at = self.word(program, mir, locals, args[0])?;
                let found = self.memory.read(at, 8)?;
                self.memory.write(at, 8, number(self, 1)?)?;
                let to = self.place(program, mir, locals, dest)?;
                self.memory.write(to.at, 8, found)
            }
            Intrinsic::AtomicCompareSwap => {
                let at = self.word(program, mir, locals, args[0])?;
                let found = self.memory.read(at, 8)?;
                if found == number(self, 1)? {
                    self.memory.write(at, 8, number(self, 2)?)?;
                }
                let to = self.place(program, mir, locals, dest)?;
                self.memory.write(to.at, 8, found)
            }
            Intrinsic::Lock => {
                let at = self.word(program, mir, locals, args[0])?;
                match self.memory.read(at, 8)? {
                    0 => self.memory.write(at, 8, 1),
                    _ => Err(Undefined::Relocked),
                }
            }
            Intrinsic::Unlock => {
                let at = self.word(program, mir, locals, args[0])?;
                match self.memory.read(at, 8)? {
                    0 => Err(Undefined::NotLocked),
                    _ => self.memory.write(at, 8, 0),
                }
            }
            // There is none to have, so the library runs here what it had for one.
            Intrinsic::StartThread => {
                let to = self.place(program, mir, locals, dest)?;
                self.memory.write(to.at, Scalar::Bool.size(), 0)
            }
            // The run has no address to give.
            Intrinsic::ThreadEntry | Intrinsic::FaultEntry => Err(Undefined::NoPointer),
            Intrinsic::StartData => {
                // A run of no program, as comptime's, started with nothing.
                let start = self.start.ok_or(Undefined::NoPointer)?;
                let to = self.place(program, mir, locals, dest)?;
                self.memory.write_pointer(to.at, start)
            }
            _ => unreachable!("the calls that stay are these, a system's and a panic's"),
        }
    }

    /// Where the pointer `operand` points, to a `u64` that is aligned as one.
    fn word(
        &self,
        program: &Program,
        mir: &Mir,
        locals: u32,
        operand: Operand,
    ) -> Result<Pointer, Undefined> {
        let at = self.pointer(program, mir, locals, operand)?;
        self.memory.aligned(at, 8)?;
        Ok(at)
    }

    /// Where the pointer `operand` points.
    fn pointer(
        &self,
        program: &Program,
        mir: &Mir,
        locals: u32,
        operand: Operand,
    ) -> Result<Pointer, Undefined> {
        let (Operand::Copy(pointer) | Operand::Move(pointer)) = operand else {
            unreachable!("a pointer is no constant");
        };
        let pointer = self.place(program, mir, locals, pointer)?;
        self.memory.read_pointer(pointer.at)
    }

    /// The table the second word of `reference`, a reference to a `dyn`, names.
    fn table_of(
        &self,
        program: &Program,
        mir: &Mir,
        locals: u32,
        reference: Operand,
    ) -> Result<VTableId, Undefined> {
        let (Operand::Copy(reference) | Operand::Move(reference)) = reference else {
            unreachable!("a reference to a `dyn` is no constant");
        };
        let at = self.place(program, mir, locals, reference)?.at;
        self.table_at(at)
    }

    /// The table the second word of a reference to a `dyn`, which lies at `reference`, names.
    fn table_at(&self, reference: Pointer) -> Result<VTableId, Undefined> {
        let mut second = reference;
        second.offset += Repr::PAIR_SECOND;
        Ok(Self::table(self.memory.read(second, Self::USIZE.size())?))
    }

    /// Copies the value of the type `ty` the first word of the `fn` `owner` points to, to
    /// `to`.
    fn given_where(
        &mut self,
        program: &Program,
        mir: &Mir,
        locals: u32,
        owner: Operand,
        to: Pointer,
        ty: TyId,
    ) -> Result<(), Undefined> {
        let (Operand::Copy(owner) | Operand::Move(owner)) = owner else {
            unreachable!("a `fn` is no constant");
        };
        let owner = self.place(program, mir, locals, owner)?.at;
        let from = self.memory.read_pointer(owner)?;
        self.memory.copy(from, to, Self::size(program, ty))
    }

    /// Writes the second word of a reference that is two, at `to`, after its address: the
    /// length of a slice, or the table of a `dyn`.
    fn write_second(&mut self, to: Pointer, len: u64) -> Result<(), Undefined> {
        let mut second = to;
        // Inside the reference, whose size is two words.
        second.offset += Repr::PAIR_SECOND;
        self.memory.write(second, Self::USIZE.size(), len)
    }
}

#[cfg(test)]
mod tests;
