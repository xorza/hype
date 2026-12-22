//! The functions of an executable that no source file holds, written as instructions: where
//! the program starts, and what a panic runs. They ask the system to write and to end the
//! program, each system in its own way: a file here a system, with the same functions.

use hype_link::SymbolRef;

use crate::macro_assembler::{MacroAssembler, Mem, Start, Status};
use crate::symbols::Symbols;
use crate::system::System;
use crate::width::Width;
use crate::x86_64::assembler::Assembler;
use crate::x86_64::inst::{BinaryOp, Cond, Inst};
use crate::x86_64::reg::Reg;

pub(super) mod linux;
mod windows;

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

    /// What is still to write, in registers the system keeps.
    const BYTES: Reg = Reg::RBX;
    const LEN: Reg = Reg::R12;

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

    /// The bytes a function here needs of the stack to ask the system.
    fn frame_size(&self) -> u32 {
        match self.system {
            System::Linux => 0,
            System::Macos => unreachable!("no code is written for macOS on x86-64"),
            System::Windows => windows::FRAME_SIZE,
        }
    }

    /// The system starts the program here, with the stack it made. Windows leaves nothing on it
    /// to keep in `words`.
    pub(crate) fn start(&mut self, start: Start) {
        let Start {
            words,
            runtime,
            main,
            status,
        } = start;
        match self.system {
            System::Linux => {
                let started = linux::started(self.asm);
                let base = Assembler::TO;
                self.asm.address_of(base, words);
                for (value, offset) in started.into_iter().zip([0, 8, 16]) {
                    self.asm.store(Width::X, value, Mem { base, offset });
                }
            }
            System::Macos => unreachable!("no code is written for macOS on x86-64"),
            System::Windows => self.asm.enter(self.frame_size()),
        }
        if let Some(runtime) = runtime {
            self.asm.call(runtime);
        }
        self.asm.call(main);
        if status == Status::Zero {
            self.asm.mov_imm(Assembler::RESULTS[0], 0);
        }
        self.exit();
    }

    /// Prints the `rsi` bytes at `rdi` to the standard error and ends the program, once `lock`
    /// returns.
    pub(crate) fn panic(&mut self, lock: Option<SymbolRef>) {
        self.asm.enter(self.frame_size());
        if let Some(lock) = lock {
            let [bytes, len] = [Reg::RDI, Reg::RSI];
            self.asm.push(Inst::Push { rn: bytes });
            self.asm.push(Inst::Push { rn: len });
            self.asm.call(lock);
            self.asm.push(Inst::Pop { rd: len });
            self.asm.push(Inst::Pop { rd: bytes });
        }
        self.write_panic();
        self.asm.mov_imm(Assembler::RESULTS[0], Self::EXIT_PANIC);
        self.exit();
    }

    /// Where Windows starts a thread, with a word: runs `run`, given the word, and ends the thread,
    /// so the registers Windows would have back are never missed.
    pub(crate) fn thread_entry(&mut self, run: SymbolRef) {
        assert_eq!(self.system, System::Windows, "Linux starts a thread itself");
        self.asm.enter(self.frame_size());
        self.asm.mov(Assembler::HYPE.integers[0], Reg::RCX);
        self.asm.call(run);
        windows::exit_thread(self.asm, self.symbols);
    }

    /// Writes the `rsi` bytes at `rdi` to the standard error, in as many writes as the system
    /// makes of them, until one writes nothing: with no one to print to, the status still says
    /// that the program panicked.
    fn write_panic(&mut self) {
        self.asm.mov(Self::BYTES, Assembler::HYPE.integers[0]);
        self.asm.mov(Self::LEN, Assembler::HYPE.integers[1]);
        let written = Assembler::RESULTS[0];
        let (more, done) = (self.asm.code.label(), self.asm.code.label());
        self.asm.code.bind(more);
        match self.system {
            System::Linux => linux::write(self.asm, Self::STDERR, Self::BYTES, Self::LEN),
            System::Macos => unreachable!("no code is written for macOS on x86-64"),
            System::Windows => {
                windows::write_error(self.asm, self.symbols, Self::BYTES, Self::LEN);
            }
        }
        // A failure is a number below zero, and no byte written would be asked for ever.
        self.asm.arith_imm(BinaryOp::Cmp, written, 0);
        self.asm.branch_if(Cond::Le, done);
        self.asm.arith(BinaryOp::Add, Self::BYTES, written);
        self.asm.arith(BinaryOp::Sub, Self::LEN, written);
        self.asm.branch_if(Cond::Ne, more);
        self.asm.code.bind(done);
    }

    /// Ends the program with the status in `rax`, where a function returned it.
    fn exit(&mut self) {
        match self.system {
            System::Linux => linux::exit(self.asm),
            System::Macos => unreachable!("no code is written for macOS on x86-64"),
            System::Windows => windows::exit(self.asm, self.symbols),
        }
    }
}

#[cfg(test)]
mod tests {
    use alloc::vec::Vec;

    use hype_link::{DatumId, FunctionId, ImportId};

    use super::*;
    use crate::extension::Extension;
    use crate::x86_64::assembler::bytes;
    use crate::x86_64::inst::{Address, Operand, ShiftOp};

    const WORDS: SymbolRef = SymbolRef::Datum(DatumId::new(0));
    const MAIN: SymbolRef = SymbolRef::Function(FunctionId::new(1));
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

    /// A function of the runtime for `system`.
    fn written(system: System, write: impl Fn(Runtime<'_>)) -> Assembler {
        let mut asm = Assembler::default();
        let mut symbols = Symbols::default();
        write(Runtime::new(&mut asm, &mut symbols, system));
        asm.write_branches().unwrap();
        asm
    }

    const fn mov(rd: Reg, rn: Reg) -> Inst {
        Inst::Mov { rd, rn }
    }

    const fn mov_imm(rd: Reg, imm: u64) -> Inst {
        Inst::MovImm { rd, imm }
    }

    #[test]
    fn a_program_starts_with_the_words_of_its_stack() {
        let at = |base, offset| Address { base, offset };
        let store = |rn, offset| Inst::Store {
            width: Width::X,
            rn,
            to: at(Reg::RBX, offset),
        };
        // The stack holds the count, the arguments, a null, then the environment.
        let started = [
            Inst::Load {
                width: Width::X,
                extension: Extension::Zero,
                rd: Reg::RAX,
                from: Operand::Mem(at(Reg::RSP, 0)),
            },
            Inst::Lea {
                rd: Reg::RCX,
                of: at(Reg::RSP, 8),
            },
            mov(Reg::RDX, Reg::RAX),
            Inst::ShiftImm {
                op: ShiftOp::Shl,
                rd: Reg::RDX,
                by: 3,
            },
            Inst::Binary {
                op: BinaryOp::Add,
                rd: Reg::RDX,
                rn: Reg::RCX,
            },
            Inst::Imm {
                op: BinaryOp::Add,
                rd: Reg::RDX,
                imm: 8,
            },
            Inst::LeaRip { rd: Reg::RBX },
            store(Reg::RAX, 0),
            store(Reg::RCX, 8),
            store(Reg::RDX, 16),
            Inst::Call { offset: 0 },
        ];
        // `exit_group` is the call 231, of what `main` returned or of 0.
        let exit = [
            mov(Reg::RDI, Reg::RAX),
            mov_imm(Reg::RAX, 231),
            Inst::Syscall,
        ];
        let asm = written(System::Linux, |mut runtime| {
            runtime.start(starting(None, Status::Returned));
        });
        assert_eq!(asm.code.bytes(), bytes(&[&started[..], &exit].concat()));
        // What each distance ends is the seventh instruction and the eleventh.
        let ends = [7, 11].map(|count| bytes(&started[..count]).len());
        let links = asm.code.links().iter();
        let links: Vec<_> = links.map(|it| (it.at as usize + 4, it.target)).collect();
        assert_eq!(links, [(ends[0], WORDS), (ends[1], MAIN)]);

        let asm = written(System::Linux, |mut runtime| {
            runtime.start(starting(Some(RUNTIME), Status::Zero));
        });
        // What the library has run first is called once the words are kept, and then `main`.
        let zero = [Inst::Call { offset: 0 }, mov_imm(Reg::RAX, 0)];
        let expected = [&started[..], &zero, &exit].concat();
        assert_eq!(asm.code.bytes(), bytes(&expected));
        let links = asm.code.links().iter();
        let targets: Vec<_> = links.map(|it| it.target).collect();
        assert_eq!(targets, [WORDS, RUNTIME, MAIN]);
    }

    #[test]
    fn a_panic_on_linux_is_written_until_nothing_is_left() {
        let enter = [Inst::Push { rn: Reg::RBP }, mov(Reg::RBP, Reg::RSP)];
        let (len, written_len) = (Reg::R12, Reg::RAX);
        let binary = |op, rd| Inst::Binary {
            op,
            rd,
            rn: written_len,
        };
        let kept = [mov(Reg::RBX, Reg::RDI), mov(len, Reg::RSI)];
        // `write` is the call 1.
        let write = [
            mov_imm(Reg::RDI, 2),
            mov(Reg::RSI, Reg::RBX),
            mov(Reg::RDX, len),
            mov_imm(Reg::RAX, 1),
            Inst::Syscall,
            Inst::Imm {
                op: BinaryOp::Cmp,
                rd: written_len,
                imm: 0,
            },
        ];
        let next = [binary(BinaryOp::Add, Reg::RBX), binary(BinaryOp::Sub, len)];
        let jcc = |cond, offset| Inst::Jcc { cond, offset };
        // A `jcc` is six bytes: over the two sums and the second, and back over all from the
        // first `mov` of the write.
        let loop_len = bytes(&write).len() + bytes(&next).len() + 12;
        let back = -i32::try_from(loop_len).unwrap();
        let panic = [
            &kept[..],
            &write,
            &[jcc(Cond::Le, 6 + 6)],
            &next,
            &[jcc(Cond::Ne, back)],
        ]
        .concat();

        let end = [
            mov_imm(Reg::RAX, 101),
            mov(Reg::RDI, Reg::RAX),
            mov_imm(Reg::RAX, 231),
            Inst::Syscall,
        ];
        let asm = written(System::Linux, |mut runtime| runtime.panic(None));
        assert_eq!(
            asm.code.bytes(),
            bytes(&[&enter[..], &panic, &end].concat())
        );

        // The text is kept over the call of the lock.
        let lock = SymbolRef::Function(FunctionId::new(1));
        let asm = written(System::Linux, |mut runtime| runtime.panic(Some(lock)));
        let locked = [
            Inst::Push { rn: Reg::RDI },
            Inst::Push { rn: Reg::RSI },
            Inst::Call { offset: 0 },
            Inst::Pop { rd: Reg::RSI },
            Inst::Pop { rd: Reg::RDI },
        ];
        assert_eq!(
            asm.code.bytes(),
            bytes(&[&enter[..], &locked, &panic, &end].concat())
        );
    }

    #[test]
    fn a_thread_runs_what_it_is_given_and_ends() {
        let run = SymbolRef::Function(FunctionId::new(1));
        // The new thread's call gave it 0, and any other goes on past the 60th call, `exit`.
        let mut asm = Assembler::default();
        asm.run_thread(run);
        asm.write_branches().unwrap();
        let child = [
            mov_imm(Reg::RBP, 0),
            Inst::Load {
                width: Width::X,
                extension: Extension::Zero,
                rd: Reg::RDI,
                from: Operand::Mem(Address {
                    base: Reg::RSP,
                    offset: 0,
                }),
            },
            Inst::Call { offset: 0 },
            mov_imm(Reg::RDI, 0),
            mov_imm(Reg::RAX, 60),
            Inst::Syscall,
        ];
        let parent = [
            Inst::Imm {
                op: BinaryOp::Cmp,
                rd: Reg::RAX,
                imm: 0,
            },
            Inst::Jcc {
                cond: Cond::Ne,
                offset: i32::try_from(bytes(&child).len()).unwrap(),
            },
        ];
        assert_eq!(asm.code.bytes(), bytes(&[&parent[..], &child].concat()));

        // Windows gives the word in `rcx`, and `ExitThread` takes the status there.
        let asm = written(System::Windows, |mut runtime| runtime.thread_entry(run));
        let entry = [
            Inst::Push { rn: Reg::RBP },
            mov(Reg::RBP, Reg::RSP),
            Inst::Imm {
                op: BinaryOp::Sub,
                rd: Reg::RSP,
                imm: 48,
            },
            mov(Reg::RDI, Reg::RCX),
            Inst::Call { offset: 0 },
            mov_imm(Reg::RCX, 0),
            Inst::CallRip,
        ];
        assert_eq!(asm.code.bytes(), bytes(&entry));
    }

    #[test]
    fn windows_is_asked_by_its_library() {
        let import = |nth| SymbolRef::Import(ImportId::new(nth));
        let sub = |imm| Inst::Imm {
            op: BinaryOp::Sub,
            rd: Reg::RSP,
            imm,
        };
        let on_stack = |offset| Address {
            base: Reg::RSP,
            offset,
        };
        let enter = [
            Inst::Push { rn: Reg::RBP },
            mov(Reg::RBP, Reg::RSP),
            sub(48),
        ];
        let exit = [mov(Reg::RCX, Reg::RAX), Inst::CallRip];
        let targets = |asm: &Assembler| -> Vec<SymbolRef> {
            asm.code.links().iter().map(|link| link.target).collect()
        };

        let asm = written(System::Windows, |mut runtime| {
            runtime.start(starting(None, Status::Returned));
        });
        let expected = [&enter[..], &[Inst::Call { offset: 0 }], &exit].concat();
        assert_eq!(asm.code.bytes(), bytes(&expected));
        assert_eq!(targets(&asm), [MAIN, import(0)]);

        // The standard error is the handle -12. `WriteFile` takes it, the bytes, how many,
        // where it says how many it wrote, and a null fifth.
        let zero_to = |offset| Inst::Store {
            width: Width::X,
            rn: Reg::RAX,
            to: on_stack(offset),
        };
        let write = [
            mov_imm(Reg::RCX, 0xffff_fff4),
            Inst::CallRip,
            mov(Reg::RCX, Reg::RAX),
            mov(Reg::RDX, Reg::RBX),
            mov(Reg::R8, Reg::R12),
            Inst::Lea {
                rd: Reg::R9,
                of: on_stack(40),
            },
            mov_imm(Reg::RAX, 0),
            zero_to(32),
            zero_to(40),
            Inst::CallRip,
            Inst::Load {
                width: Width::W,
                extension: Extension::Zero,
                rd: Reg::RAX,
                from: Operand::Mem(on_stack(40)),
            },
        ];
        let asm = written(System::Windows, |mut runtime| runtime.panic(None));
        let kept = [mov(Reg::RBX, Reg::RDI), mov(Reg::R12, Reg::RSI)];
        let start = bytes(&[&enter[..], &kept, &write].concat());
        assert_eq!(asm.code.bytes()[..start.len()], start);
        let end = [mov_imm(Reg::RAX, 101), exit[0], exit[1]];
        assert!(asm.code.bytes().ends_with(&bytes(&end)));
        assert_eq!(targets(&asm), [0, 1, 2].map(import));
    }
}
