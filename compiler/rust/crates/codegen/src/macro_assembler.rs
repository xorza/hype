use core::fmt::Debug;

use link::{ImportId, SymbolRef};
use sema::{BinOp, ConvertTy, Scalar, Step, UnOp};
use syntax::{FloatType, IntType, NumberType};

use crate::arguments::Convention;
use crate::checks::Site;
use crate::code::{Code, Label};
use crate::extension::Extension;
use crate::symbols::Symbols;
use crate::system::System;
use crate::width::Width;

/// What the emitter asks of an architecture: a register for each part a value plays, and the
/// instructions of each step it takes. An implementation adds the registers it needs between
/// two instructions, none of which are among those here. As Winch's
/// [`MacroAssembler`](https://bytecodealliance.org/articles/winch-aarch64-support) parts one
/// single pass from its architectures.
///
/// A scalar in a register is extended to 64 bits as its type says, and a float is its bits.
pub(crate) trait MacroAssembler: Debug + Default {
    type Reg: Debug + Copy + Eq + 'static;

    /// The operands of an operation, the first its result.
    const LHS: Self::Reg;
    const RHS: Self::Reg;
    /// The table of a reference to a `dyn` or a `fn`, up to the call through it.
    const TABLE: Self::Reg;
    /// The address written to, and the address read from.
    const TO: Self::Reg;
    const FROM: Self::Reg;
    /// A position of an array or a slice, and the number of values of the slice a place is,
    /// once it reaches one.
    const INDEX: Self::Reg;
    const LEN: Self::Reg;
    /// The stack pointer, which a frame's offsets count from, and the frame pointer, which has
    /// the caller's frame pointer and the address to return to above it.
    const SP: Self::Reg;
    const FP: Self::Reg;

    /// How a function of Hype is called, on every system. No register that passes an argument,
    /// here or in [`external`](Self::external), is named above.
    const HYPE: Convention<Self::Reg>;
    /// What a result of one or two scalars is in, but a float.
    const RESULTS: [Self::Reg; 2];
    /// Where a caller passes the address of a result that is returned in memory.
    const RESULT_ADDRESS: Self::Reg;
    /// What a system call of Linux takes: its number, then its six words. It gives
    /// `RESULTS[0]`.
    const SYSCALL_NUMBER: Self::Reg;
    const SYSCALL_WORDS: [Self::Reg; 6];

    /// How a function of `system`'s library is called, or `None` where an executable links
    /// none.
    fn external(system: System) -> Option<Convention<Self::Reg>>;

    fn code(&self) -> &Code;
    fn code_mut(&mut self) -> &mut Code;
    /// Forgets the function written, for the next one.
    fn clear(&mut self);
    /// Writes what waited for each label to have its place.
    fn finish(&mut self) -> Result<(), TooLarge>;

    /// Saves the caller's frame pointer, sets this frame's, and moves the stack pointer down
    /// by `size`, a multiple of 16, with a write to every page on the way where that is more
    /// than one: the write that leaves the stack is in the pages that guard its end, and ends
    /// the program, where a step over them would write to another mapping.
    fn enter(&mut self, size: u32);
    /// Gives the caller its frame back and returns to it.
    fn leave(&mut self);

    fn branch(&mut self, to: Label);
    /// Where `LHS` is `value`. `RHS` is lost.
    fn branch_if_equal(&mut self, value: u64, to: Label);
    /// Where `LHS` is zero.
    fn branch_if_zero(&mut self, to: Label);

    fn load(&mut self, width: Width, extension: Extension, rd: Self::Reg, mem: Mem<Self::Reg>);
    /// `TO` is lost where the address is past an instruction's reach, and is not `value`.
    fn store(&mut self, width: Width, value: Self::Reg, mem: Mem<Self::Reg>);
    fn address(&mut self, rd: Self::Reg, mem: Mem<Self::Reg>);
    /// The address of something of the program.
    fn address_of(&mut self, rd: Self::Reg, target: SymbolRef);
    /// Copies `size` bytes from the address in `FROM` to the one in `TO`, which do not
    /// overlap unless they are equal. Both, `LHS` and `RHS` are lost.
    fn copy(&mut self, size: u64);

    fn mov(&mut self, rd: Self::Reg, rn: Self::Reg);
    fn mov_imm(&mut self, rd: Self::Reg, value: u64);
    /// `rd = rd - rn`.
    fn sub(&mut self, rd: Self::Reg, rn: Self::Reg);
    /// Moves an address by `count` times `stride` bytes.
    fn step(&mut self, step: Step, address: Self::Reg, count: Self::Reg, stride: u64);
    /// `LHS = count * size`.
    fn multiple(&mut self, count: Self::Reg, size: u64);
    /// `LHS = (LHS - RHS) / stride`, where nothing remains.
    fn distance(&mut self, stride: u64);

    /// `LHS = LHS op RHS`, each held as `scalar` is.
    fn binary(&mut self, op: BinOp, scalar: Scalar, site: Site<'_>);
    /// `LHS = op LHS`.
    fn unary(&mut self, op: UnOp, scalar: Scalar, site: Site<'_>);
    /// `LHS = LHS * RHS + FROM`, three floats, rounded once.
    fn mul_add(&mut self, ty: FloatType);
    /// Extends the low bits of a register as an integer of the type `ty` is, narrower than 64
    /// bits.
    fn extend(&mut self, ty: IntType, reg: Self::Reg);
    /// Branches to `unfit` where `LHS`, of the type `from`, is no value of `to` with its
    /// fraction dropped, or is infinite as one and finite as it is. `LHS` is kept, and `RHS` is not.
    /// Some number of `from` is none.
    fn fits(&mut self, from: NumberType, to: ConvertTy, unfit: Label);
    /// `LHS` as the float nearest it.
    fn int_to_float(&mut self, from: IntType, to: FloatType);
    /// `LHS`, which fits, with its fraction dropped.
    fn float_to_int(&mut self, from: FloatType, to: IntType);
    /// `LHS` as the float of the other size nearest it.
    fn float_to_float(&mut self, from: FloatType, to: FloatType);

    /// `LHS` from the register that passes the `nth` float of a call, and to it.
    fn float_from_argument(&mut self, nth: u8, ty: FloatType);
    fn float_to_argument(&mut self, nth: u8, ty: FloatType);
    /// `LHS` from the register a float is returned in, and to it.
    fn float_from_result(&mut self, ty: FloatType);
    fn float_to_result(&mut self, ty: FloatType);

    /// A call of a function of the program.
    fn call(&mut self, target: SymbolRef);
    /// A call of a function of the system's library, through the eight bytes the loader wrote
    /// its address to.
    fn call_import(&mut self, import: ImportId);
    /// `TO` is `TABLE` with the distance added that is in the four bytes `offset` past it.
    fn slot(&mut self, offset: u64);
    /// A call of the function that a slot of `TABLE`, `offset` past it, leads to.
    fn call_slot(&mut self, offset: u64);
    fn syscall(&mut self);
    /// What follows a system call of Linux that started a thread: where it gave 0, the new thread
    /// runs `run`, given the word at its stack pointer, and ends.
    fn run_thread(&mut self, run: SymbolRef);

    /// `LHS` is the 8 bytes at `TO`, read at once. The four run in one order for every thread.
    fn atomic_load(&mut self);
    /// The 8 bytes at `TO` are `LHS`, which is lost.
    fn atomic_store(&mut self);
    /// The 8 bytes at `TO` are `LHS`, and `LHS` is what they were.
    fn atomic_swap(&mut self);
    /// The 8 bytes at `TO` are `RHS` where they were `LHS`, and `LHS` is what they were.
    fn atomic_compare_swap(&mut self);

    /// Where the system starts the program, with the stack it made.
    fn write_start(&mut self, symbols: &mut Symbols, system: System, start: Start);
    /// What a call of the heap of `arg_count` arguments runs: gives `runtime` the address of
    /// `state` before them, and returns what it returns.
    fn write_heap(&mut self, state: SymbolRef, runtime: SymbolRef, arg_count: u8);
    /// What a failed check runs: prints the text whose address and length are the first two
    /// arguments to the standard error, and ends the program. It calls `lock` first, where there
    /// is one, which does not return where another thread panics.
    fn write_panic(&mut self, symbols: &mut Symbols, system: System, lock: Option<SymbolRef>);
    /// Where `system`, one that is asked through its library, starts a thread, with a word by its
    /// own convention: runs `run`, given the word, and ends the thread.
    fn write_thread_entry(&mut self, symbols: &mut Symbols, system: System, run: SymbolRef);
}

/// An address: a register and a number of bytes above it. Above the stack pointer they are
/// inside the frame, up to [`Frame::SIZE_MAX`](crate::frame::Frame::SIZE_MAX); above another
/// register, inside a value, whose size is bounded.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Mem<R> {
    pub(crate) base: R,
    pub(crate) offset: u64,
}

/// What the system starts: it keeps where the arguments and the environment are in `words`,
/// `start_data`'s, calls `runtime`, the library's, where there is one, runs `main` and ends the
/// program with a status.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Start {
    pub(crate) words: SymbolRef,
    pub(crate) runtime: Option<SymbolRef>,
    pub(crate) main: SymbolRef,
    pub(crate) status: Status,
}

/// The status a program ends with once its first function returns.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Status {
    /// 0, as the function returns nothing.
    Zero,
    /// What it returns.
    Returned,
}

/// A function with more code than its architecture's branches reach across.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct TooLarge;
