//! The functions of an executable that no source file holds, written as instructions: where
//! the program starts, what a panic runs, and the two external functions a program has until
//! a library can print. They ask the system to write and to end the program, each system in
//! its own way: a file here a system, with the same two functions.

use hype_link::SymbolRef;

use crate::aarch64::assembler::{Assembler, Label};
use crate::aarch64::inst::{BinaryOp, Cond, ImmOp, Inst, MulAddOp, Width};
use crate::aarch64::reg::Reg;
use crate::aarch64::symbols::Symbols;

mod linux;
mod macos;

/// A system a program runs on.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum System {
    Linux,
    Macos,
}

/// The status a program ends with once its first function returns.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Status {
    /// 0, as the function returns nothing.
    Zero,
    /// What it returns.
    Returned,
}

/// One function of the runtime as it is written.
#[derive(Debug)]
pub(crate) struct Runtime<'a> {
    pub(crate) asm: &'a mut Assembler,
    pub(crate) symbols: &'a mut Symbols,
    pub(crate) system: System,
}

impl Runtime<'_> {
    const STDOUT: u64 = 1;
    const STDERR: u64 = 2;
    /// The status of a program that panicked, as `DESIGN.md` states it.
    const EXIT_PANIC: u64 = 101;
    /// The status of a program that could not print.
    const EXIT_FAILURE: u64 = 1;

    /// What is still to write, in registers a call keeps: the system may be asked by one.
    const BYTES: Reg = Reg::X19;
    const LEN: Reg = Reg::X20;

    /// The system starts the program here, with the stack it made. It keeps where the
    /// arguments and the environment are in `words`, `start_data`'s, runs `main` and ends the
    /// program with the status `main` gives.
    pub(crate) fn start(&mut self, words: SymbolRef, main: SymbolRef, status: Status) {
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
        self.asm.call(main);
        match status {
            Status::Zero => self.exit(0),
            Status::Returned => self.exit_with_result(),
        }
    }

    /// A call of the heap, whose `arg_count` arguments are in `x0` on: gives `runtime` the
    /// address of `state` before them, and returns what it returns.
    pub(crate) fn heap(&mut self, state: SymbolRef, runtime: SymbolRef, arg_count: u8) {
        for nth in (0..arg_count).rev() {
            self.asm.push(Inst::mov(Reg::x(nth + 1), Reg::x(nth)));
        }
        self.asm.address_of(Reg::X0, state);
        self.asm.jump(runtime);
    }

    /// Prints the `x1` bytes at `x0` to the standard error and ends the program.
    pub(crate) fn panic(&mut self) {
        self.write_panic();
        self.exit(Self::EXIT_PANIC);
    }

    /// Prints the `x1` bytes at `x0` to the standard error, a part of what a panic prints.
    pub(crate) fn panic_text(&mut self) {
        self.enter();
        self.write_panic();
        self.leave();
    }

    /// Writes the `x1` bytes at `x0` to the standard error. With no one to print to, the
    /// status still says that the program panicked.
    fn write_panic(&mut self) {
        self.asm.push(Inst::mov(Self::BYTES, Reg::X0));
        self.asm.push(Inst::mov(Self::LEN, Reg::X1));
        let done = self.asm.label();
        self.write_all(Self::STDERR, done);
        self.asm.bind(done);
    }

    /// `unsafe extern fn debug_i64(x: i64)`: prints the number in `x0` and a line end to the
    /// standard output. It ends the program with a failure where that cannot be written.
    pub(crate) fn debug_i64(&mut self) {
        /// The sign, the 19 digits of 2^63 and the line end are 21 bytes, in a buffer that
        /// keeps the stack pointer a multiple of 16.
        const BUFFER_SIZE: u32 = 32;
        let (number, ten, quotient, digit) = (Reg::X11, Reg::X12, Reg::X13, Reg::X14);
        // Where the text starts: it is written from its last byte backwards.
        let text = Reg::X9;
        let byte = Reg::X10;
        let imm = |op, rd, rn, imm| Inst::Imm { op, rd, rn, imm };
        let push = |asm: &mut Assembler, value: u64| {
            asm.mov_imm(byte, value);
            asm.push(imm(ImmOp::Sub, text, text, 1));
            asm.push(Inst::Store {
                width: Width::B,
                rt: byte,
                base: text,
                offset: 0,
            });
        };

        self.enter();
        let asm = &mut *self.asm;
        asm.push(imm(ImmOp::Sub, Reg::SP, Reg::SP, BUFFER_SIZE));
        asm.push(imm(ImmOp::Add, text, Reg::SP, BUFFER_SIZE));
        push(asm, u64::from(b'\n'));

        // The number without its sign: the least `i64` is its own negative, and read
        // without a sign is 2^63, as it should be.
        let positive = asm.label();
        asm.push(Inst::mov(number, Reg::X0));
        asm.push(Inst::cmp_imm(Reg::X0, 0));
        asm.branch_if(Cond::Ge, positive);
        asm.binary(BinaryOp::Sub, number, Reg::ZR, Reg::X0);
        asm.bind(positive);

        asm.mov_imm(ten, 10);
        let next_digit = asm.label();
        asm.bind(next_digit);
        asm.binary(BinaryOp::Udiv, quotient, number, ten);
        asm.push(Inst::MulAdd {
            op: MulAddOp::Msub,
            rd: digit,
            rn: quotient,
            rm: ten,
            ra: number,
        });
        asm.push(imm(ImmOp::Add, digit, digit, u32::from(b'0')));
        asm.push(imm(ImmOp::Sub, text, text, 1));
        asm.push(Inst::Store {
            width: Width::B,
            rt: digit,
            base: text,
            offset: 0,
        });
        asm.push(Inst::mov(number, quotient));
        asm.push(Inst::cmp_imm(number, 0));
        asm.branch_if(Cond::Ne, next_digit);

        let unsigned = asm.label();
        asm.push(Inst::cmp_imm(Reg::X0, 0));
        asm.branch_if(Cond::Ge, unsigned);
        push(asm, u64::from(b'-'));
        asm.bind(unsigned);

        // From the text's start to the buffer's end.
        asm.push(Inst::mov(Self::BYTES, text));
        asm.push(imm(ImmOp::Add, Self::LEN, Reg::SP, BUFFER_SIZE));
        asm.binary(BinaryOp::Sub, Self::LEN, Self::LEN, text);
        let failed = asm.label();
        self.write_all(Self::STDOUT, failed);
        self.asm
            .push(imm(ImmOp::Add, Reg::SP, Reg::SP, BUFFER_SIZE));
        self.leave();
        self.asm.bind(failed);
        self.exit(Self::EXIT_FAILURE);
    }

    /// `unsafe extern fn debug_str(s: &Str)`: prints the `x1` bytes at `x0` and a line end to
    /// the standard output. It ends the program with a failure where that cannot be written.
    pub(crate) fn debug_str(&mut self) {
        /// The line end is a byte of the stack, in 16 of them, which keeps the stack pointer
        /// a multiple of 16.
        const BUFFER_SIZE: u32 = 16;
        let byte = Reg::X9;
        let imm = |op, rd, rn, imm| Inst::Imm { op, rd, rn, imm };

        self.enter();
        let asm = &mut *self.asm;
        asm.push(Inst::mov(Self::BYTES, Reg::X0));
        asm.push(Inst::mov(Self::LEN, Reg::X1));
        let (failed, line_end) = (asm.label(), asm.label());
        // Writing no byte would read as a failure.
        asm.push(Inst::cmp_imm(Self::LEN, 0));
        asm.branch_if(Cond::Eq, line_end);
        self.write_all(Self::STDOUT, failed);

        let asm = &mut *self.asm;
        asm.bind(line_end);
        asm.push(imm(ImmOp::Sub, Reg::SP, Reg::SP, BUFFER_SIZE));
        asm.mov_imm(byte, u64::from(b'\n'));
        asm.push(Inst::Store {
            width: Width::B,
            rt: byte,
            base: Reg::SP,
            offset: 0,
        });
        asm.offset(ImmOp::Add, Self::BYTES, Reg::SP, 0);
        asm.mov_imm(Self::LEN, 1);
        self.write_all(Self::STDOUT, failed);
        self.asm
            .push(imm(ImmOp::Add, Reg::SP, Reg::SP, BUFFER_SIZE));
        self.leave();
        self.asm.bind(failed);
        self.exit(Self::EXIT_FAILURE);
    }

    /// A frame as every function has one, for the system may be asked by a call, and the
    /// two registers the writing takes, which are the caller's.
    fn enter(&mut self) {
        self.asm.push(Inst::StpPre {
            rt: Reg::FP,
            rt2: Reg::LR,
            base: Reg::SP,
            offset: -16,
        });
        self.asm.offset(ImmOp::Add, Reg::FP, Reg::SP, 0);
        self.asm.push(Inst::StpPre {
            rt: Self::BYTES,
            rt2: Self::LEN,
            base: Reg::SP,
            offset: -16,
        });
    }

    /// Gives the caller back its registers and returns to it.
    fn leave(&mut self) {
        for (rt, rt2) in [(Self::BYTES, Self::LEN), (Reg::FP, Reg::LR)] {
            self.asm.push(Inst::LdpPost {
                rt,
                rt2,
                base: Reg::SP,
                offset: 16,
            });
        }
        self.asm.push(Inst::Ret);
    }

    /// Writes the [`LEN`](Self::LEN) bytes at [`BYTES`](Self::BYTES) to a file, in as many
    /// writes as the system makes of them, and branches to `failed` when one writes
    /// nothing. Both registers are lost, and every one a call does not keep.
    fn write_all(&mut self, fd: u64, failed: Label) {
        let written = Reg::X0;
        let more = self.asm.label();
        self.asm.bind(more);
        self.asm.push(Inst::mov(Reg::X1, Self::BYTES));
        self.asm.push(Inst::mov(Reg::X2, Self::LEN));
        self.write(fd);
        // A failure is a number below zero, and no byte written would be asked for ever.
        self.asm.push(Inst::cmp_imm(written, 0));
        self.asm.branch_if(Cond::Le, failed);
        self.asm
            .binary(BinaryOp::Add, Self::BYTES, Self::BYTES, written);
        self.asm
            .binary(BinaryOp::Subs, Self::LEN, Self::LEN, written);
        self.asm.branch_if(Cond::Ne, more);
    }

    /// `x0` is how many of the `x2` bytes at `x1` the system wrote to a file, or a number
    /// below zero. Every register a call does not keep is lost.
    fn write(&mut self, fd: u64) {
        match self.system {
            System::Linux => linux::write(self.asm, fd),
            System::Macos => macos::write(self.asm, self.symbols, fd),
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
        }
    }
}

#[cfg(test)]
mod tests {
    use alloc::vec::Vec;

    use hype_link::{DatumId, FunctionId, ImportId, RelocationKind};

    use super::*;
    use crate::aarch64::assembler::Link;
    use crate::aarch64::inst::LoadKind;

    const MAIN: SymbolRef = SymbolRef::Function(FunctionId::new(1));
    const WORDS: SymbolRef = SymbolRef::Datum(DatumId::new(0));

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
        runtime.start(WORDS, MAIN, Status::Zero);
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
        assert_eq!(runtime.asm.links(), links);

        // The status `main` returns is where the call passes it.
        runtime.asm.clear();
        runtime.start(WORDS, MAIN, Status::Returned);
        let start = [&started[..], &keep(), &[Inst::Bl { offset: 0 }], &end].concat();
        assert_eq!(runtime.asm.words(), words(&start));

        runtime.asm.clear();
        runtime.panic();
        // The branches are written once every label has its place.
        runtime.asm.finish().unwrap();
        // `write(2, bytes, len)` is the call 64, and the status of a panic 101.
        let write = [movz(Reg::X8, 64), Inst::Svc];
        let expected = [panic(&write), exit(101)].concat();
        assert_eq!(runtime.asm.words(), words(&expected));
        assert_eq!(runtime.asm.links(), []);

        // A part of the text is the same write, in a frame that keeps the caller's registers.
        let (bytes, len) = (Reg::X19, Reg::X20);
        let push = |rt, rt2| Inst::StpPre {
            rt,
            rt2,
            base: Reg::SP,
            offset: -16,
        };
        let pop = |rt, rt2| Inst::LdpPost {
            rt,
            rt2,
            base: Reg::SP,
            offset: 16,
        };
        let entered = [
            push(Reg::FP, Reg::LR),
            Inst::Imm {
                op: ImmOp::Add,
                rd: Reg::FP,
                rn: Reg::SP,
                imm: 0,
            },
            push(bytes, len),
        ];
        let left = [pop(bytes, len), pop(Reg::FP, Reg::LR), Inst::Ret];
        runtime.asm.clear();
        runtime.panic_text();
        runtime.asm.finish().unwrap();
        let expected = [&entered[..], &panic(&write), &left].concat();
        assert_eq!(runtime.asm.words(), words(&expected));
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
        runtime.start(WORDS, MAIN, Status::Zero);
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
        assert_eq!(runtime.asm.links(), links);

        runtime.asm.clear();
        runtime.panic();
        // The branches are written once every label has its place.
        runtime.asm.finish().unwrap();
        let expected = [panic(&call_import()), exit(101)].concat();
        assert_eq!(runtime.asm.words(), words(&expected));
        // `write` is the second import, and `_exit` is still the first: an import is one,
        // however many functions call it. The write's address is the sixth instruction's,
        // and the exit's the sixteenth's: after the write's four, five more and the status.
        let links = [import_links(20, 1), import_links(60, 0)].concat();
        assert_eq!(runtime.asm.links(), links);
    }
}
