//! The functions of an executable that no source file holds, written as instructions: where
//! the program starts, and what a panic runs. They ask the system to write and to end the program, each system in
//! its own way: a file here a system, with the same two functions.

use link::SymbolRef;

use crate::aarch64::assembler::Assembler;
use crate::aarch64::inst::{BinaryOp, Cond, Inst};
use crate::aarch64::reg::Reg;
use crate::macro_assembler::{MacroAssembler, Start, Status};
use crate::symbols::Symbols;
use crate::system::System;
use crate::width::Width;

pub(super) mod linux;
mod macos;

/// One function of the runtime as it is written.
#[derive(Debug)]
pub(crate) struct Runtime<'a> {
    asm: &'a mut Assembler,
    symbols: &'a mut Symbols,
    system: System,
}

impl<'a> Runtime<'a> {
    const STDERR: u64 = 2;
    /// The status of a program that panicked, as `DESIGN.md` states it.
    const EXIT_PANIC: u64 = 101;

    /// What is still to write, in registers a call keeps: the system may be asked by one.
    const BYTES: Reg = Reg::X19;
    const LEN: Reg = Reg::X20;

    pub(crate) const fn new(
        asm: &'a mut Assembler,
        symbols: &'a mut Symbols,
        system: System,
    ) -> Self {
        Self {
            asm,
            symbols,
            system,
        }
    }

    /// The system starts the program here, with the stack it made.
    pub(crate) fn start(&mut self, start: Start) {
        let Start {
            words,
            runtime,
            main,
            status,
        } = start;
        let at = Reg::X9;
        if self.system == System::Linux {
            linux::started(self.asm);
        }
        self.asm.address_of(at, words);
        // The count is an `int` of C on macOS, whose register's upper half says nothing: the
        // word it goes to is zero.
        for (rt, width, offset) in [
            (Reg::X0, Width::W, 0),
            (Reg::X1, Width::X, 8),
            (Reg::X2, Width::X, 16),
        ] {
            self.asm.push(Inst::Store {
                width,
                rt,
                base: at,
                offset,
            });
        }
        if let Some(runtime) = runtime {
            self.asm.call(runtime);
        }
        self.asm.call(main);
        match status {
            Status::Zero => self.exit(0),
            Status::Returned => self.exit_with_result(),
        }
    }

    /// Prints the `x1` bytes at `x0` to the standard error and ends the program, once `lock`
    /// returns.
    pub(crate) fn panic(&mut self, lock: Option<SymbolRef>) {
        self.asm.enter(0);
        if let Some(lock) = lock {
            let (rt, rt2, base) = (Reg::X0, Reg::X1, Reg::SP);
            self.asm.push(Inst::StpPre {
                rt,
                rt2,
                base,
                offset: -16,
            });
            self.asm.call(lock);
            self.asm.push(Inst::LdpPost {
                rt,
                rt2,
                base,
                offset: 16,
            });
        }
        self.write_panic();
        self.exit(Self::EXIT_PANIC);
    }

    /// Where macOS starts a thread, with a word in `x0`, as `run` takes it: returns 0 once `run` has,
    /// which ends the thread. A function of Hype keeps every register C's convention has kept.
    pub(crate) fn thread_entry(&mut self, run: SymbolRef) {
        assert_eq!(self.system, System::Macos, "Linux starts a thread itself");
        self.asm.enter(0);
        self.asm.call(run);
        self.asm.mov_imm(Reg::X0, 0);
        self.asm.leave();
    }

    /// Writes the `x1` bytes at `x0` to the standard error, in as many writes as the system
    /// makes of them, until one writes nothing: with no one to print to, the status still says
    /// that the program panicked. Every register a call does not keep is lost.
    fn write_panic(&mut self) {
        self.asm.push(Inst::mov(Self::BYTES, Reg::X0));
        self.asm.push(Inst::mov(Self::LEN, Reg::X1));
        let written = Reg::X0;
        let done = self.asm.code.label();
        let more = self.asm.code.label();
        self.asm.code.bind(more);
        self.asm.push(Inst::mov(Reg::X1, Self::BYTES));
        self.asm.push(Inst::mov(Reg::X2, Self::LEN));
        self.write(Self::STDERR);
        // A failure is a number below zero, and no byte written would be asked for ever.
        self.asm.push(Inst::cmp_imm(written, 0));
        self.asm.branch_if(Cond::Le, done);
        self.asm
            .arith(BinaryOp::Add, Self::BYTES, Self::BYTES, written);
        self.asm
            .arith(BinaryOp::Subs, Self::LEN, Self::LEN, written);
        self.asm.branch_if(Cond::Ne, more);
        self.asm.code.bind(done);
    }

    /// `x0` is how many of the `x2` bytes at `x1` the system wrote to a file, or a number
    /// below zero. Every register a call does not keep is lost.
    fn write(&mut self, fd: u64) {
        match self.system {
            System::Linux => linux::write(self.asm, fd),
            System::Macos => macos::write(self.asm, self.symbols, fd),
            System::Windows => unreachable!("no code is written for Windows on aarch64"),
        }
    }

    /// Ends the program with a status.
    fn exit(&mut self, status: u64) {
        self.asm.mov_imm(Reg::X0, status);
        self.exit_with_result();
    }

    /// Ends the program with the status in `x0`, where a function returned it.
    fn exit_with_result(&mut self) {
        match self.system {
            System::Linux => linux::exit(self.asm),
            System::Macos => macos::exit(self.asm, self.symbols),
            System::Windows => unreachable!("no code is written for Windows on aarch64"),
        }
    }
}

#[cfg(test)]
mod tests {
    use alloc::vec::Vec;

    use link::{DatumId, FunctionId, ImportId, RelocationKind};

    use super::*;
    use crate::aarch64::inst::{ImmOp, LoadKind, MulAddOp};
    use crate::code::Link;

    const MAIN: SymbolRef = SymbolRef::Function(FunctionId::new(1));
    const WORDS: SymbolRef = SymbolRef::Datum(DatumId::new(0));
    const RUNTIME: SymbolRef = SymbolRef::Function(FunctionId::new(2));

    /// What a program starts at that has `runtime` run before `main`.
    const fn starting(runtime: Option<SymbolRef>, status: Status) -> Start {
        Start {
            words: WORDS,
            runtime,
            main: MAIN,
            status,
        }
    }

    /// The count in `x0`, the arguments in `x1` and the environment in `x2` kept in the words.
    fn keep() -> [Inst; 5] {
        let rd = Reg::X9;
        let store = |width, rt, offset| Inst::Store {
            width,
            rt,
            base: rd,
            offset,
        };
        [
            Inst::Adrp { rd },
            Inst::Imm {
                op: ImmOp::Add,
                rd,
                rn: rd,
                imm: 0,
            },
            store(Width::W, Reg::X0, 0),
            store(Width::X, Reg::X1, 8),
            store(Width::X, Reg::X2, 16),
        ]
    }

    /// The two instructions at `at` that hold the address of the words.
    fn words_links(at: u32) -> [Link; 2] {
        [
            (at, RelocationKind::AdrPage21),
            (at + 4, RelocationKind::AddLo12),
        ]
        .map(|(at, kind)| Link {
            at,
            kind,
            target: WORDS,
        })
    }

    fn words(insts: &[Inst]) -> Vec<u32> {
        let words = insts.iter();
        words
            .map(|inst| u32::from_le_bytes(inst.encode()))
            .collect()
    }

    const fn movz(rd: Reg, imm: u16) -> Inst {
        Inst::MovZ { rd, imm, word: 0 }
    }

    /// A call of a function of the system's library: the address of where the loader
    /// wrote the function's, that address, and the call.
    fn call_import() -> [Inst; 4] {
        let rd = Reg::X16;
        [
            Inst::Adrp { rd },
            Inst::Imm {
                op: ImmOp::Add,
                rd,
                rn: rd,
                imm: 0,
            },
            Inst::Load {
                kind: LoadKind::X,
                rt: rd,
                base: rd,
                offset: 0,
            },
            Inst::Blr { rn: rd },
        ]
    }

    /// The two instructions at `at` that hold the address of where an import is.
    fn import_links(at: u32, import: u32) -> [Link; 2] {
        let target = SymbolRef::Import(ImportId::new(import));
        [
            (at, RelocationKind::AdrPage21),
            (at + 4, RelocationKind::AddLo12),
        ]
        .map(|(at, kind)| Link { at, kind, target })
    }

    /// What is the same of a panic on every system: the line is kept and written to the
    /// standard error, by `write`, until none of it is left or nothing was written.
    fn panic(write: &[Inst]) -> Vec<Inst> {
        let (bytes, len) = (Reg::X19, Reg::X20);
        let after_write = [
            Inst::cmp_imm(Reg::X0, 0),
            Inst::BCond {
                cond: Cond::Le,
                offset: 4,
            },
            Inst::Binary {
                op: BinaryOp::Add,
                rd: bytes,
                rn: bytes,
                rm: Reg::X0,
            },
            Inst::Binary {
                op: BinaryOp::Subs,
                rd: len,
                rn: len,
                rm: Reg::X0,
            },
        ];
        let before_write = [
            Inst::StpPre {
                rt: Reg::FP,
                rt2: Reg::LR,
                base: Reg::SP,
                offset: -16,
            },
            Inst::Imm {
                op: ImmOp::Add,
                rd: Reg::FP,
                rn: Reg::SP,
                imm: 0,
            },
            Inst::mov(bytes, Reg::X0),
            Inst::mov(len, Reg::X1),
            Inst::mov(Reg::X1, bytes),
            Inst::mov(Reg::X2, len),
            movz(Reg::X0, 2),
        ];
        // Back to where the bytes left are passed: over the four after the write, the
        // write, and the three that pass them and the file.
        let back = 4 + i32::try_from(write.len()).unwrap() + 3;
        let again = Inst::BCond {
            cond: Cond::Ne,
            offset: -back,
        };
        [&before_write[..], write, &after_write, &[again]].concat()
    }

    #[test]
    fn linux_is_asked_by_a_system_call() {
        let mut asm = Assembler::default();
        let mut symbols = Symbols::default();
        let mut runtime = Runtime {
            asm: &mut asm,
            symbols: &mut symbols,
            system: System::Linux,
        };
        runtime.start(starting(None, Status::Zero));
        // The stack holds the count, the arguments, a null, then the environment.
        let started = [
            Inst::Load {
                kind: LoadKind::X,
                rt: Reg::X0,
                base: Reg::SP,
                offset: 0,
            },
            Inst::Imm {
                op: ImmOp::Add,
                rd: Reg::X1,
                rn: Reg::SP,
                imm: 8,
            },
            movz(Reg::X2, 8),
            Inst::MulAdd {
                op: MulAddOp::Madd,
                rd: Reg::X2,
                rn: Reg::X0,
                rm: Reg::X2,
                ra: Reg::X1,
            },
            Inst::Imm {
                op: ImmOp::Add,
                rd: Reg::X2,
                rn: Reg::X2,
                imm: 8,
            },
        ];
        // `exit_group(0)` is the call 94.
        let end = [movz(Reg::X8, 94), Inst::Svc];
        let exit = |status| [&[movz(Reg::X0, status)][..], &end].concat();
        let start = [&started[..], &keep(), &[Inst::Bl { offset: 0 }], &exit(0)].concat();
        assert_eq!(runtime.asm.words(), words(&start));
        let call_main = Link {
            at: 40,
            kind: RelocationKind::Call26,
            target: MAIN,
        };
        let links = [&words_links(20)[..], &[call_main]].concat();
        assert_eq!(runtime.asm.code.links(), links);

        // The status `main` returns is where the call passes it. What the library has run first is
        // called before it, once the words are kept.
        runtime.asm.clear();
        runtime.start(starting(Some(RUNTIME), Status::Returned));
        let calls = [Inst::Bl { offset: 0 }; 2];
        let start = [&started[..], &keep(), &calls, &end].concat();
        assert_eq!(runtime.asm.words(), words(&start));
        let call = |at, target| Link {
            at,
            kind: RelocationKind::Call26,
            target,
        };
        let links = [&words_links(20)[..], &[call(40, RUNTIME), call(44, MAIN)]].concat();
        assert_eq!(runtime.asm.code.links(), links);

        runtime.asm.clear();
        runtime.panic(None);
        // The branches are written once every label has its place.
        runtime.asm.finish().unwrap();
        // `write(2, bytes, len)` is the call 64, and the status of a panic 101.
        let write = [movz(Reg::X8, 64), Inst::Svc];
        let expected = [panic(&write), exit(101)].concat();
        assert_eq!(runtime.asm.words(), words(&expected));
        assert_eq!(runtime.asm.code.links(), []);
    }

    #[test]
    fn a_thread_runs_what_it_is_given_and_ends() {
        // The new thread's call gave it 0, and any other goes on past the call 93, `exit`.
        let mut asm = Assembler::default();
        asm.run_thread(MAIN);
        asm.finish().unwrap();
        let expected = [
            Inst::cmp_imm(Reg::X0, 0),
            Inst::BCond {
                cond: Cond::Ne,
                offset: 7,
            },
            movz(Reg::FP, 0),
            Inst::Load {
                kind: LoadKind::X,
                rt: Reg::X0,
                base: Reg::SP,
                offset: 0,
            },
            Inst::Bl { offset: 0 },
            movz(Reg::X0, 0),
            movz(Reg::X8, 93),
            Inst::Svc,
        ];
        assert_eq!(asm.words(), words(&expected));

        // macOS calls the entry as any function of C, and takes back what it returns.
        asm.clear();
        let mut symbols = Symbols::default();
        Runtime::new(&mut asm, &mut symbols, System::Macos).thread_entry(MAIN);
        let (rt, rt2, base) = (Reg::FP, Reg::LR, Reg::SP);
        let moved = |rd, rn| Inst::Imm {
            op: ImmOp::Add,
            rd,
            rn,
            imm: 0,
        };
        let expected = [
            Inst::StpPre {
                rt,
                rt2,
                base,
                offset: -16,
            },
            moved(Reg::FP, Reg::SP),
            Inst::Bl { offset: 0 },
            movz(Reg::X0, 0),
            moved(Reg::SP, Reg::FP),
            Inst::LdpPost {
                rt,
                rt2,
                base,
                offset: 16,
            },
            Inst::Ret,
        ];
        assert_eq!(asm.words(), words(&expected));
    }

    #[test]
    fn a_panic_keeps_its_text_over_the_call_of_the_lock() {
        let mut symbols = Symbols::default();
        let mut written = |lock| {
            let mut asm = Assembler::default();
            Runtime::new(&mut asm, &mut symbols, System::Linux).panic(lock);
            asm.finish().unwrap();
            asm.words()
        };
        let (rt, rt2, base) = (Reg::X0, Reg::X1, Reg::SP);
        let locked = [
            Inst::StpPre {
                rt,
                rt2,
                base,
                offset: -16,
            },
            Inst::Bl { offset: 0 },
            Inst::LdpPost {
                rt,
                rt2,
                base,
                offset: 16,
            },
        ];
        // After the frame, of two instructions.
        let mut expected = written(None);
        expected.splice(2..2, words(&locked));
        assert_eq!(written(Some(MAIN)), expected);
    }

    #[test]
    fn macos_is_asked_through_its_library() {
        let mut asm = Assembler::default();
        let mut symbols = Symbols::default();
        let mut runtime = Runtime {
            asm: &mut asm,
            symbols: &mut symbols,
            system: System::Macos,
        };
        runtime.start(starting(None, Status::Zero));
        let exit = |status| [&[movz(Reg::X0, status)][..], &call_import()].concat();
        let start = [&keep()[..], &[Inst::Bl { offset: 0 }], &exit(0)].concat();
        assert_eq!(runtime.asm.words(), words(&start));
        // The first import named is `_exit`.
        let call_main = Link {
            at: 20,
            kind: RelocationKind::Call26,
            target: MAIN,
        };
        let links = [&words_links(0)[..], &[call_main], &import_links(28, 0)].concat();
        assert_eq!(runtime.asm.code.links(), links);

        runtime.asm.clear();
        runtime.panic(None);
        // The branches are written once every label has its place.
        runtime.asm.finish().unwrap();
        let expected = [panic(&call_import()), exit(101)].concat();
        assert_eq!(runtime.asm.words(), words(&expected));
        // `write` is the second import, and `_exit` is still the first: an import is one,
        // however many functions call it. The write's address is the eighth instruction's,
        // and the exit's the eighteenth's: after the write's four, five more and the status.
        let links = [import_links(28, 1), import_links(68, 0)].concat();
        assert_eq!(runtime.asm.code.links(), links);
    }
}
