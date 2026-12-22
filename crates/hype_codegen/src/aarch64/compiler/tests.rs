use alloc::format;
use alloc::string::String;
use alloc::vec::Vec;
use core::fmt::Write as _;

use hype_link::{DatumId, FunctionId, RelocationKind};

use super::*;
use crate::aarch64::assembler::Link;
use crate::aarch64::inst::{BinaryOp, Cond, Extension, ImmOp, Inst, LoadKind, Width};
use crate::aarch64::reg::Reg;
use crate::fixture;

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
    };
    let (program, entry) = fixture::program_for(source, target);
    let mut compiler = Compiler::new(system);
    let mut functions = Vec::new();
    while let Some(item) = compiler.write_next(&program, entry)? {
        let name = match item {
            Item::Start => String::from("_start"),
            Item::Panic => String::from("panic"),
            Item::PanicText => unreachable!("no program here calls the library's `panic`"),
            Item::DebugI64 => String::from("debug_i64"),
            Item::DebugStr => String::from("debug_str"),
            Item::Heap(runtime) => {
                format!("heap.{}", program.name(program.instance(runtime).def))
            }
            Item::Instance(instance) => String::from(program.name(program.instance(instance).def)),
        };
        functions.push(Written {
            name,
            words: compiler.asm.words(),
            links: Vec::from(compiler.asm.links()),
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
        Inst::B { offset: 0 },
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

#[test]
fn only_what_main_reaches_is_written() {
    // `unused` calls a function nothing provides, and is not part of the program.
    let functions = written(
        "unsafe extern fn debug_i64(x: i64)
unsafe extern fn write(fd: i32, x: i64) -> isize
fn unused() { unsafe { write(1, 2).drop() } }
fn second() { }
fn first() { second() }
fn main() {
    first()
    unsafe { debug_i64(1) }
    second()
}",
    )
    .unwrap();
    let names: Vec<&str> = functions.iter().map(|it| it.name.as_str()).collect();
    assert_eq!(names, ["_start", "main", "first", "debug_i64", "second"]);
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
fn an_external_function_is_one_the_compiler_provides() {
    let no_extern = |source: &str| match written(source) {
        Err(CodegenError::NoExtern { .. }) => true,
        Ok(_) => false,
        Err(other) => panic!("{other:?}"),
    };
    // By its name, and by its types: an `i64` in, and nothing out.
    assert!(!no_extern(
        "unsafe extern fn debug_i64(x: i64)\nfn main() { unsafe { debug_i64(1) } }"
    ));
    // Another name is the system library's, of which an executable for Linux links none.
    assert!(matches!(
        written("unsafe extern fn debug_u64(x: i64)\nfn main() { unsafe { debug_u64(1) } }"),
        Err(CodegenError::NoLibrary { .. })
    ));
    assert!(no_extern(
        "unsafe extern fn debug_i64(x: u64)\nfn main() { unsafe { debug_i64(1) } }"
    ));
    assert!(no_extern(
        "unsafe extern fn debug_i64(x: i64, y: i64)\nfn main() { unsafe { debug_i64(1, 2) } }"
    ));
    assert!(no_extern(
        "unsafe extern fn debug_i64(x: i64, ...)\nfn main() { unsafe { debug_i64(1) } }"
    ));
    assert!(no_extern(
        "unsafe extern fn debug_i64(x: i64) -> i64\nfn main() { unsafe { debug_i64(1).drop() } }"
    ));
    assert!(no_extern(
        "unsafe extern fn debug_i64(x: i64) -> Never\nfn main() { unsafe { debug_i64(1) } }"
    ));
    // A `&Str` in, and nothing out.
    assert!(!no_extern(
        "unsafe extern fn debug_str(s: &Str)\nfn main() { unsafe { debug_str(\"a\") } }"
    ));
    assert!(no_extern(
        "unsafe extern fn debug_str(x: i64)\nfn main() { unsafe { debug_str(1) } }"
    ));
    assert!(no_extern(
        "unsafe extern fn debug_str(s: &Str, t: &Str)\nfn main() { unsafe { debug_str(\"a\", \"b\") } }"
    ));
    assert!(no_extern(
        "unsafe extern fn debug_str(s: &Str) -> i64\nfn main() { unsafe { debug_str(\"a\").drop() } }"
    ));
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
