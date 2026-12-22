use alloc::format;
use alloc::string::String;
use alloc::vec::Vec;
use core::fmt::Write as _;

use hype_link::{DatumId, FunctionId, ImportId, RelocationKind};

use super::*;
use crate::aarch64::assembler::Assembler;
use crate::aarch64::inst::{BinaryOp, Cond, ImmOp, Inst, LoadKind};
use crate::aarch64::reg::Reg;
use crate::code::Link;
use crate::extension::Extension;
use crate::fixture;
use crate::width::Width;
use crate::x86_64;

/// One function as the compiler wrote it.
#[derive(Debug)]
struct Written {
    name: String,
    words: Vec<u32>,
    links: Vec<Link>,
}

/// Every function of a program's executable for Linux, in the order written.
fn written(source: &str) -> Result<Vec<Written>, CodegenError> {
    written_on(source, System::Linux)
}

/// Every function of a program's executable for `system`, in the order written.
fn written_on(source: &str, system: System) -> Result<Vec<Written>, CodegenError> {
    let target = match system {
        System::Linux => fixture::LINUX,
        System::Macos => fixture::MACOS,
        System::Windows => unreachable!("no code is written for Windows on aarch64"),
    };
    let (program, entry) = fixture::program_for(source, target);
    let mut compiler = Compiler::<Assembler>::new(system);
    let mut functions = Vec::new();
    while let Some(item) = compiler.write_next(&program, entry)? {
        let name = match item {
            Item::Start => String::from("_start"),
            Item::Panic => String::from("panic"),
            Item::ThreadEntry(_) => String::from("thread"),
            Item::Heap(runtime) => {
                format!("heap.{}", program.name(program.instance(runtime).def))
            }
            Item::Instance(instance) => String::from(program.name(program.instance(instance).def)),
        };
        functions.push(Written {
            name,
            words: compiler.asm.words(),
            links: Vec::from(compiler.asm.code().links()),
        });
        compiler.add(&program, item);
    }
    Ok(functions)
}

fn words(insts: &[Inst]) -> Vec<u32> {
    let words = insts.iter();
    words
        .map(|inst| u32::from_le_bytes(inst.encode()))
        .collect()
}

/// The instructions of `fn add(a: T, b: T) -> T { a + b }` for an integer type narrower
/// than a register, stored in `width` and loaded by `load`, and held to `bits` bits.
fn add(width: Width, load: LoadKind, extension: Extension, bits: u8, line_len: u16) -> Vec<u32> {
    let (sp, fp) = (Reg::SP, Reg::FP);
    let step = width.bytes();
    let store = |rt, offset| Inst::Store {
        width,
        rt,
        base: sp,
        offset,
    };
    let load = |rt, offset| Inst::Load {
        kind: load,
        rt,
        base: sp,
        offset,
    };
    let imm = |op, rd, rn, imm| Inst::Imm { op, rd, rn, imm };
    words(&[
        // The frame: the two registers saved, and 16 bytes for the result and the two
        // parameters, each in a slot of its width.
        Inst::StpPre {
            rt: fp,
            rt2: Reg::LR,
            base: sp,
            offset: -16,
        },
        imm(ImmOp::Add, fp, sp, 0),
        imm(ImmOp::Sub, sp, sp, 16),
        store(Reg::X0, step),
        store(Reg::X1, 2 * step),
        // `_0 = Add(_1, _2)`, on 64 bits, then held to the type's.
        load(Reg::X9, step),
        load(Reg::X10, 2 * step),
        Inst::Binary {
            op: BinaryOp::Add,
            rd: Reg::X9,
            rn: Reg::X9,
            rm: Reg::X10,
        },
        Inst::extend(extension, Reg::X11, Reg::X9, bits),
        Inst::cmp(Reg::X11, Reg::X9),
        // To the panic, six instructions on.
        Inst::BCond {
            cond: Cond::Ne,
            offset: 6,
        },
        store(Reg::X9, 0),
        // `return`.
        load(Reg::X0, 0),
        imm(ImmOp::Add, sp, fp, 0),
        Inst::LdpPost {
            rt: fp,
            rt2: Reg::LR,
            base: sp,
            offset: 16,
        },
        Inst::Ret,
        // The panic: its line and how long that is, then the routine.
        Inst::Adrp { rd: Reg::X0 },
        imm(ImmOp::Add, Reg::X0, Reg::X0, 0),
        Inst::MovZ {
            rd: Reg::X1,
            imm: line_len,
            word: 0,
        },
        Inst::Bl { offset: 0 },
    ])
}

#[test]
fn an_addition_is_checked_against_its_type() {
    let functions = written(
        "fn add(a: i32, b: i32) -> i32 { a + b }
fn add7(a: u7, b: u7) -> u7 { a + b }
fn main() {
    add(1, 2).drop()
    add7(1, 2).drop()
}",
    )
    .unwrap();
    // Where the program starts, then each function after the one that first names it; the
    // panic routine is named by the first check.
    let names: Vec<&str> = functions.iter().map(|it| it.name.as_str()).collect();
    assert_eq!(names, ["_start", "main", "add", "add7", "panic"]);

    // `src/main.hype:1:33: panic: integer overflow` and a line end.
    let add_i32 = &functions[2];
    assert_eq!(
        add_i32.words,
        add(Width::W, LoadKind::Sw, Extension::Sign, 32, 44)
    );
    // An `u7` is a byte, read with zeros above it, and its line is at column 31 of line 2.
    let add_u7 = &functions[3];
    assert_eq!(
        add_u7.words,
        add(Width::B, LoadKind::B, Extension::Zero, 7, 44)
    );

    // The line is data and the routine a function, both for the linker to place. The words
    // the program starts with are the datum before them.
    let link = |at, kind, target| Link { at, kind, target };
    let panic = SymbolRef::Function(FunctionId::new(4));
    for (function, line) in [(add_i32, 1), (add_u7, 2)] {
        let line = SymbolRef::Datum(DatumId::new(line));
        assert_eq!(
            function.links,
            [
                link(64, RelocationKind::AdrPage21, line),
                link(68, RelocationKind::AddLo12, line),
                link(76, RelocationKind::Call26, panic),
            ]
        );
    }

    // `main` holds the two results it drops, and calls by the functions' places.
    let main = &functions[1];
    assert_eq!(
        main.links,
        [
            link(
                20,
                RelocationKind::Call26,
                SymbolRef::Function(FunctionId::new(2))
            ),
            link(
                36,
                RelocationKind::Call26,
                SymbolRef::Function(FunctionId::new(3))
            ),
        ]
    );
    let start = &functions[0];
    let main_id = SymbolRef::Function(FunctionId::new(1));
    let words = SymbolRef::Datum(DatumId::new(0));
    assert_eq!(
        start.links,
        [
            link(20, RelocationKind::AdrPage21, words),
            link(24, RelocationKind::AddLo12, words),
            link(40, RelocationKind::Call26, main_id),
        ]
    );
}

/// The line and the column of each row of the function `name`, by the instruction it starts
/// at.
fn rows(source: &str, name: &str) -> Vec<(u32, u32, u32)> {
    let (program, entry) = fixture::program_for(source, fixture::LINUX);
    let mut compiler = Compiler::<Assembler>::new(System::Linux);
    while let Some(item) = compiler.write_next(&program, entry).unwrap() {
        if let Item::Instance(instance) = item {
            let def = program.instance(instance).def;
            if program.name(def) == name {
                let file = &program.files()[program.def_location(def).file];
                let rows = compiler.asm.code().rows().list().iter();
                return rows
                    .map(|row| {
                        let at = file.line_col(row.source);
                        (row.at / 4, at.line + 1, at.col + 1)
                    })
                    .collect();
            }
        } else {
            assert_eq!(compiler.asm.code().rows().list(), [], "in no source file");
        }
        compiler.add(&program, item);
    }
    panic!("`{name}` is not reached");
}

#[test]
fn a_step_of_a_body_begins_a_row() {
    // `add`, whose instructions are those above: the frame and the parameters, the sum, the
    // return at the brace, and the panic, which is the sum's.
    let source = "pub fn add(a: i32, b: i32) -> i32 {
    a + b
}
fn main() { add(1, 2).drop() }";
    assert_eq!(
        rows(source, "add"),
        [(0, 1, 8), (5, 2, 5), (12, 3, 1), (16, 2, 5)]
    );

    // Each way of an `if` is of its own lines, and neither goes back to the `if` as it ends.
    let source = "fn pick(is_first: bool) -> i32 {
    mut value = 1_i32
    if is_first {
        value = 2
    } else {
        value = 3
    }
    value
}
fn main() { pick(true).drop() }";
    let lines: Vec<u32> = rows(source, "pick").iter().map(|row| row.1).collect();
    assert_eq!(lines, [1, 2, 3, 4, 6, 8, 9]);

    // The end of a loop's body goes on to the condition, and the call in it to the next step.
    let source = "fn one() -> i32 { 1 }
fn count(to: i32) {
    mut at = 0_i32
    while at < to {
        if to > 1 {
            at = one()
        }
        at += 1
    }
}
fn main() { count(2) }";
    let lines: Vec<u32> = rows(source, "count").iter().map(|row| row.1).collect();
    // The last is where the sum's panic is.
    assert_eq!(lines, [2, 3, 4, 5, 6, 8, 10, 8]);
}

#[test]
fn only_what_main_reaches_is_written() {
    // `unused` calls a function nothing provides, and is not part of the program.
    let functions = written(
        "unsafe extern fn write(fd: i32, x: i64) -> isize
fn unused() { unsafe { write(1, 2).drop() } }
fn second() { }
fn third() { }
fn first() { second() }
fn main() {
    first()
    third()
    second()
}",
    )
    .unwrap();
    let names: Vec<&str> = functions.iter().map(|it| it.name.as_str()).collect();
    assert_eq!(names, ["_start", "main", "first", "third", "second"]);
}

#[test]
fn a_system_call_passes_its_number_in_x8_on_linux_alone() {
    let source = "@intrinsic
unsafe fn syscall(number: usize, a: usize, b: usize, c: usize, d: usize, e: usize, f: usize) -> isize
fn main() { unsafe { syscall(172, 1, 2, 3, 4, 5, 6) }.drop() }";
    let functions = written_on(source, System::Linux).unwrap();
    let main = functions.iter().find(|it| it.name == "main").unwrap();
    let svc = words(&[Inst::Svc])[0];
    let call = main.words.iter().position(|&word| word == svc).unwrap();
    let mov = |rd, imm| Inst::MovZ { rd, imm, word: 0 };
    // The six words from `x0` on, the number in `x8`, then the call; its result from `x0`.
    assert_eq!(
        main.words[call - 7..=call],
        words(&[
            mov(Reg::X0, 1),
            mov(Reg::X1, 2),
            mov(Reg::X2, 3),
            mov(Reg::x(3), 4),
            mov(Reg::x(4), 5),
            mov(Reg::x(5), 6),
            mov(Reg::X8, 172),
            Inst::Svc,
        ])[..]
    );
    assert!(matches!(
        written_on(source, System::Macos),
        Err(CodegenError::NoSyscall { .. })
    ));
}

#[test]
fn a_thread_starts_by_a_call_on_linux_and_by_an_entry_elsewhere() {
    let names = |body: &str, system| {
        let source = format!(
            "@intrinsic
unsafe fn clone(number: usize, a: usize, b: usize, c: usize, d: usize, e: usize, f: usize) -> isize
@intrinsic
fn thread_entry() -> usize
@lang(runtime_thread)
fn runtime_thread(argument: *mut u8) {{ }}
fn main() {{ {body}.drop() }}"
        );
        let functions = written_on(&source, system)?;
        Ok(functions.into_iter().map(|it| it.name).collect::<Vec<_>>())
    };
    let clone = "unsafe { clone(220, 1, 2, 3, 4, 5, 6) }";
    assert_eq!(
        names(clone, System::Linux),
        Ok(["_start", "main", "runtime_thread"]
            .map(String::from)
            .into())
    );
    assert!(matches!(
        names(clone, System::Macos),
        Err(CodegenError::NoSyscall { .. })
    ));
    assert_eq!(
        names("thread_entry()", System::Macos),
        Ok(["_start", "main", "thread", "runtime_thread"]
            .map(String::from)
            .into())
    );
    assert!(matches!(
        names("thread_entry()", System::Linux),
        Err(CodegenError::NoThreadEntry { .. })
    ));
}

#[test]
fn a_failed_check_takes_the_lock_of_a_panic_first() {
    let names = |lock: &str| {
        let source = format!(
            "{lock}
fn main() {{
    mut word = 1_u64
    word += 1
}}"
        );
        let functions = written_on(&source, System::Linux).unwrap();
        functions
            .into_iter()
            .map(|it| it.name)
            .collect::<Vec<_>>()
            .join(" ")
    };
    assert_eq!(names(""), "_start main panic");
    assert_eq!(
        names("@lang(runtime_panic_lock)\nfn runtime_panic_lock() { }"),
        "_start main panic runtime_panic_lock"
    );
}

#[test]
fn an_argument_past_dots_is_passed_on_the_stack() {
    let functions = written_on(
        "unsafe extern fn open(path: *u8, flags: i32, ...) -> i32
fn opened(path: *u8) -> i32 { unsafe { open(path, 1537, 420_u32) } }
fn main() {
    let name = [97_u8, 0]
    opened(&name[0]).drop()
}",
        System::Macos,
    )
    .unwrap();
    let opened = functions.iter().find(|it| it.name == "opened").unwrap();
    let blr = words(&[Inst::Blr { rn: Reg::X16 }])[0];
    let call = opened.words.iter().position(|&word| word == blr).unwrap();
    // `path` and `flags` in the first two registers, as named; `mode` in the first 8 bytes
    // above the stack pointer, past them, at its own 4; then the library's function.
    assert_eq!(
        opened.words[call - 7..=call],
        words(&[
            Inst::Load {
                kind: LoadKind::X,
                rt: Reg::X0,
                base: Reg::SP,
                offset: 24,
            },
            Inst::MovZ {
                rd: Reg::X1,
                imm: 1537,
                word: 0,
            },
            Inst::MovZ {
                rd: Reg::X9,
                imm: 420,
                word: 0,
            },
            Inst::Store {
                width: Width::W,
                rt: Reg::X9,
                base: Reg::SP,
                offset: 0,
            },
            Inst::Adrp { rd: Reg::X16 },
            Inst::Imm {
                op: ImmOp::Add,
                rd: Reg::X16,
                rn: Reg::X16,
                imm: 0,
            },
            Inst::Load {
                kind: LoadKind::X,
                rt: Reg::X16,
                base: Reg::X16,
                offset: 0,
            },
            Inst::Blr { rn: Reg::X16 },
        ])[..]
    );
}

#[test]
fn a_place_past_what_an_instruction_reaches_is_added_through_a_register() {
    // `S0` is 16 bytes and each next one twice the last, so `S21` is 32 MiB, its `b` 16 MiB
    // in, and the `b` of that 8 MiB further: 25 165 824 bytes, `0x180 << 16`, where the first
    // `a`s lead to an `i64`.
    let mut source = String::from("struct S0 { a: i64, b: i64 }\n");
    for n in 1..22 {
        writeln!(source, "struct S{n} {{ a: S{m}, b: S{m} }}", m = n - 1).unwrap();
    }
    let place = format!("s.b.b{}", ".a".repeat(20));
    writeln!(
        source,
        "fn far(s: &mut S21) -> i64 {{\n    {place} = 7\n    {place}\n}}"
    )
    .unwrap();
    source.push_str("fn never() -> &mut S21 { loop { } }\nfn main() { far(never()).drop() }");
    let functions = written(&source).unwrap();
    let far = functions.iter().find(|it| it.name == "far").unwrap();
    let (sp, fp) = (Reg::SP, Reg::FP);
    let imm = |op, rd, rn, imm| Inst::Imm { op, rd, rn, imm };
    let load = |rt, base, offset| Inst::Load {
        kind: LoadKind::X,
        rt,
        base,
        offset,
    };
    let store = |rt, base, offset| Inst::Store {
        width: Width::X,
        rt,
        base,
        offset,
    };
    let far_offset = Inst::MovZ {
        rd: Reg::X11,
        imm: 0x180,
        word: 1,
    };
    let add = |rd, rn| Inst::Binary {
        op: BinaryOp::Add,
        rd,
        rn,
        rm: Reg::X11,
    };
    assert_eq!(
        far.words,
        words(&[
            // The result at 0 and the reference at 8.
            Inst::StpPre {
                rt: fp,
                rt2: Reg::LR,
                base: sp,
                offset: -16,
            },
            imm(ImmOp::Add, fp, sp, 0),
            imm(ImmOp::Sub, sp, sp, 16),
            store(Reg::X0, sp, 8),
            // `(*_1).b.b.a… = 7_i64`: the address written to in `x16`.
            Inst::MovZ {
                rd: Reg::X9,
                imm: 7,
                word: 0,
            },
            load(Reg::X16, sp, 8),
            far_offset,
            add(Reg::X16, Reg::X16),
            store(Reg::X9, Reg::X16, 0),
            // `_0 = (*_1).b.b.a…`: the address read from in `x17`, and its sum in the register
            // loaded.
            load(Reg::X17, sp, 8),
            far_offset,
            add(Reg::X9, Reg::X17),
            load(Reg::X9, Reg::X9, 0),
            store(Reg::X9, sp, 0),
            load(Reg::X0, sp, 0),
            imm(ImmOp::Add, sp, fp, 0),
            Inst::LdpPost {
                rt: fp,
                rt2: Reg::LR,
                base: sp,
                offset: 16,
            },
            Inst::Ret,
        ])
    );
}

/// A variadic one, whose floats go in the integer register of their place as well.
#[test]
fn a_function_of_windows_is_called_by_its_rule() {
    let source = "unsafe extern fn Take(a: i32, x: f64, ...) -> i32
fn main() { unsafe { Take(1, 2.5, 3.5_f64, 4_i64, 5_i64) }.drop() }";
    let (program, entry) = fixture::program_for(source, fixture::WINDOWS);
    let mut compiler = Compiler::<x86_64::assembler::Assembler>::new(System::Windows);
    while let Some(item) = compiler.write_next(&program, entry).unwrap() {
        if item == Item::Instance(entry) {
            break;
        }
        compiler.add(&program, item);
    }
    let expected: [&[u8]; 14] = [
        // `push rbp`, `mov rbp, rsp`, and 32 bytes for the callee, one argument on the stack,
        // to a multiple of 16, and the result: `sub rsp, 64`.
        &[0x55, 0x48, 0x89, 0xe5, 0x48, 0x83, 0xec, 0x40],
        // `mov ecx, 1`.
        &[0xb9, 1, 0, 0, 0],
        // `mov rax, 2.5`, `movq xmm1, rax`: a parameter goes in one register.
        &[0x48, 0xb8, 0, 0, 0, 0, 0, 0, 0x04, 0x40],
        &[0x66, 0x48, 0x0f, 0x6e, 0xc8],
        // `mov rax, 3.5`, `mov r8, rax`, `movq xmm2, rax`.
        &[0x48, 0xb8, 0, 0, 0, 0, 0, 0, 0x0c, 0x40],
        &[0x49, 0x89, 0xc0, 0x66, 0x48, 0x0f, 0x6e, 0xd0],
        // `mov eax, 4`, `mov r9, rax`.
        &[0xb8, 4, 0, 0, 0, 0x49, 0x89, 0xc1],
        // `mov eax, 5`, `mov [rsp + 32], rax`.
        &[0xb8, 5, 0, 0, 0, 0x48, 0x89, 0x44, 0x24, 0x20],
        // `call [rip + ...]`.
        &[0xff, 0x15, 0, 0, 0, 0],
        // The upper half of the result says nothing: `movsxd rax, eax`.
        &[0x48, 0x63, 0xc0],
        // `mov [rsp + 48], eax`.
        &[0x89, 0x44, 0x24, 0x30],
        // `lea rsp, [rbp]`, `pop rbp`, `ret`, then `int3`, which is not run.
        &[0x48, 0x8d, 0x65, 0],
        &[0x5d, 0xc3],
        &[0xcc],
    ];
    let code = compiler.asm.code();
    assert_eq!(code.bytes(), expected.concat());
    // The runtime's `ExitProcess` is the first function imported.
    let link = Link {
        at: 66,
        kind: RelocationKind::Rel32,
        target: SymbolRef::Import(ImportId::new(1)),
    };
    assert_eq!(code.links(), [link]);
}
