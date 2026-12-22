//! The debug info of an executable as [DWARF 5](https://dwarfstd.org/dwarf5std.html): one unit
//! for the program, an entry a function, and the table of lines. Every string stands where it
//! is used, so there are three sections and no table of strings.

use alloc::vec::Vec;

use crate::error::LinkError;
use crate::file::File;
use crate::object::Object;
use crate::row::SourcePlace;

/// A section of debug info, which each format names in its own way.
#[derive(Debug)]
pub(crate) struct DebugSection {
    /// As `debug_line`, after what a format starts a section's name with.
    pub(crate) name: &'static str,
    pub(crate) bytes: Vec<u8>,
}

const VERSION: u16 = 5;
const DW_UT_COMPILE: u8 = 1;
const ADDRESS_LEN: u8 = 8;

/// The kinds of entry, as the unit names them.
const UNIT: u64 = 1;
const FUNCTION: u64 = 2;
const RUNTIME_FUNCTION: u64 = 3;

const DW_TAG_COMPILE_UNIT: u64 = 0x11;
const DW_TAG_SUBPROGRAM: u64 = 0x2e;

const DW_AT_NAME: u64 = 0x03;
const DW_AT_STMT_LIST: u64 = 0x10;
const DW_AT_LOW_PC: u64 = 0x11;
const DW_AT_HIGH_PC: u64 = 0x12;
const DW_AT_COMP_DIR: u64 = 0x1b;
const DW_AT_PRODUCER: u64 = 0x25;
const DW_AT_DECL_FILE: u64 = 0x3a;
const DW_AT_DECL_LINE: u64 = 0x3b;
const DW_AT_EXTERNAL: u64 = 0x3f;

const DW_FORM_ADDR: u64 = 0x01;
const DW_FORM_DATA4: u64 = 0x06;
const DW_FORM_STRING: u64 = 0x08;
const DW_FORM_UDATA: u64 = 0x0f;
const DW_FORM_SEC_OFFSET: u64 = 0x17;
const DW_FORM_FLAG_PRESENT: u64 = 0x19;

const DW_LNCT_PATH: u64 = 1;
const DW_LNCT_DIRECTORY_INDEX: u64 = 2;

const DW_LNS_ADVANCE_PC: u8 = 2;
const DW_LNS_ADVANCE_LINE: u8 = 3;
const DW_LNS_SET_FILE: u8 = 4;
const DW_LNS_SET_COLUMN: u8 = 5;
const DW_LNS_SET_PROLOGUE_END: u8 = 10;
const DW_LNE_END_SEQUENCE: u8 = 1;
const DW_LNE_SET_ADDRESS: u8 = 2;

/// How many numbers follow each of the standard opcodes, from 1.
const STANDARD_OPCODE_LENS: [u8; 12] = [0, 1, 1, 1, 1, 0, 0, 0, 1, 0, 0, 1];
/// The first opcode that is a row by itself: one of a line and an address each a little past
/// the row before. The line is one of `LINE_RANGE`, from `LINE_BASE` on, as LLVM has them.
const OPCODE_BASE: u8 = 13;
const LINE_BASE: i8 = -5;
const LINE_RANGE: u8 = 14;

/// The debug info of the object, whose code is at `text` in memory: nothing for one with no
/// rows.
pub(crate) fn sections(object: &Object, text: u64) -> Result<Vec<DebugSection>, LinkError> {
    if object.rows.is_empty() {
        return Ok(Vec::new());
    }
    Ok(Vec::from([
        DebugSection {
            name: "debug_abbrev",
            bytes: abbreviations(),
        },
        DebugSection {
            name: "debug_info",
            bytes: with_len(&unit(object, text))?,
        },
        DebugSection {
            name: "debug_line",
            bytes: with_len(&line_table(object, text)?)?,
        },
    ]))
}

/// The bytes after how many they are, in the form that holds under 4 GiB.
fn with_len(bytes: &File) -> Result<Vec<u8>, LinkError> {
    let mut file = File::default();
    // The numbers from 0xffff_fff0 on have a meaning of their own.
    let len = u32::try_from(bytes.len()).ok();
    let len = len.filter(|&len| len < 0xffff_fff0);
    file.u32(len.ok_or(LinkError::TooLarge)?);
    file.bytes(&bytes.bytes);
    Ok(file.bytes)
}

/// What the entry of each kind holds, in what form.
fn abbreviations() -> Vec<u8> {
    let function = [
        (DW_AT_NAME, DW_FORM_STRING),
        (DW_AT_EXTERNAL, DW_FORM_FLAG_PRESENT),
        (DW_AT_LOW_PC, DW_FORM_ADDR),
        (DW_AT_HIGH_PC, DW_FORM_DATA4),
        (DW_AT_DECL_FILE, DW_FORM_UDATA),
        (DW_AT_DECL_LINE, DW_FORM_UDATA),
    ];
    let unit = [
        (DW_AT_PRODUCER, DW_FORM_STRING),
        (DW_AT_NAME, DW_FORM_STRING),
        (DW_AT_COMP_DIR, DW_FORM_STRING),
        (DW_AT_STMT_LIST, DW_FORM_SEC_OFFSET),
        (DW_AT_LOW_PC, DW_FORM_ADDR),
        (DW_AT_HIGH_PC, DW_FORM_DATA4),
    ];
    let mut file = File::default();
    for (kind, tag, has_children, attributes) in [
        (UNIT, DW_TAG_COMPILE_UNIT, true, &unit[..]),
        (FUNCTION, DW_TAG_SUBPROGRAM, false, &function[..]),
        // No file declares it.
        (RUNTIME_FUNCTION, DW_TAG_SUBPROGRAM, false, &function[..4]),
    ] {
        file.uleb(kind);
        file.uleb(tag);
        file.u8(u8::from(has_children));
        for &(attribute, form) in attributes {
            file.uleb(attribute);
            file.uleb(form);
        }
        file.uleb(0);
        file.uleb(0);
    }
    file.uleb(0);
    file.bytes
}

/// The program's one unit, whose children are its functions.
fn unit(object: &Object, text: u64) -> File {
    let mut file = File::default();
    file.u16(VERSION);
    file.u8(DW_UT_COMPILE);
    file.u8(ADDRESS_LEN);
    // The first abbreviations of their section.
    file.u32(0);

    file.uleb(UNIT);
    file.str("hype");
    // A unit is named after its main file: the first one, as a program starts in it.
    let main = object.sources.iter().next();
    file.str(main.map_or("", |source| object.text(&source.name)));
    // The paths of the files start at the folder a debugger runs in, and so no folder of the
    // machine that built it is in an executable.
    file.str(".");
    // The first line table of its section.
    file.u32(0);
    file.u64(text);
    file.u32(object.code_len());

    for (function, rows) in object.functions_with_rows() {
        let start = function.code.start;
        let place = rows[0].place;
        file.uleb(if place.is_some() {
            FUNCTION
        } else {
            RUNTIME_FUNCTION
        });
        file.str(object.text(&function.name));
        file.u64(text + u64::from(start));
        file.u32(function.code.end - start);
        if let Some(SourcePlace { source, line, .. }) = place {
            file.uleb(u64::from(source.index()));
            file.uleb(u64::from(line));
        }
    }
    // The end of the unit's children.
    file.uleb(0);
    file
}

fn line_table(object: &Object, text: u64) -> Result<File, LinkError> {
    // What follows the header's length, up to the program.
    let mut header = File::default();
    // An instruction is any number of bytes, and each has its own address.
    header.u8(1);
    header.u8(1);
    // A row is a place to stop, unless it says not.
    header.u8(1);
    header.u8(LINE_BASE.cast_unsigned());
    header.u8(LINE_RANGE);
    header.u8(OPCODE_BASE);
    header.bytes(&STANDARD_OPCODE_LENS);
    // The directories, each a path: one, which the files' paths start at.
    header.u8(1);
    header.uleb(DW_LNCT_PATH);
    header.uleb(DW_FORM_STRING);
    header.uleb(1);
    header.str(".");
    // The files, each a path and the directory it starts at.
    header.u8(2);
    header.uleb(DW_LNCT_PATH);
    header.uleb(DW_FORM_STRING);
    header.uleb(DW_LNCT_DIRECTORY_INDEX);
    header.uleb(DW_FORM_UDATA);
    header.uleb(u64::from(object.sources.len()));
    for source in &object.sources {
        header.str(object.text(&source.name));
        header.uleb(0);
    }

    let mut file = File::default();
    file.u16(VERSION);
    file.u8(ADDRESS_LEN);
    // No segments.
    file.u8(0);
    file.u32(u32::try_from(header.len()).map_err(|_| LinkError::TooLarge)?);
    file.bytes(&header.bytes);
    line_program(object, text, &mut file);
    Ok(file)
}

/// The rows as the instructions of the machine that makes them: one run of the whole code.
fn line_program(object: &Object, text: u64, file: &mut File) {
    // An instruction past the standard ones: a zero, its length, and its number.
    file.u8(0);
    file.uleb(1 + u64::from(ADDRESS_LEN));
    file.u8(DW_LNE_SET_ADDRESS);
    file.u64(text);

    // Where the machine is, from the state it starts in.
    let (mut offset, mut source, mut line, mut col) = (0, 1, 1, 0);
    for row in &object.rows {
        // Code of no file has the line 0, and any file.
        let to = row.place.map_or((source, 0, 0), |place| {
            (place.source.index(), place.line, place.col)
        });
        if to.0 != source {
            file.u8(DW_LNS_SET_FILE);
            file.uleb(u64::from(to.0));
        }
        if to.2 != col {
            file.u8(DW_LNS_SET_COLUMN);
            file.uleb(u64::from(to.2));
        }
        if row.is_prologue_end {
            file.u8(DW_LNS_SET_PROLOGUE_END);
        }
        let mut lines = i64::from(to.1) - i64::from(line);
        let steps = i64::from(LINE_BASE)..i64::from(LINE_BASE) + i64::from(LINE_RANGE);
        if !steps.contains(&lines) {
            file.u8(DW_LNS_ADVANCE_LINE);
            file.sleb(lines);
            lines = 0;
        }
        let opcode = |bytes: u32| {
            let row = i64::from(bytes) * i64::from(LINE_RANGE) + lines - i64::from(LINE_BASE);
            u8::try_from(row + i64::from(OPCODE_BASE)).ok()
        };
        let bytes = row.offset - offset;
        if let Some(opcode) = opcode(bytes) {
            file.u8(opcode);
        } else {
            file.u8(DW_LNS_ADVANCE_PC);
            file.uleb(u64::from(bytes));
            file.u8(opcode(0).expect("an opcode for each step of the line"));
        }
        (offset, (source, line, col)) = (row.offset, to);
    }

    file.u8(DW_LNS_ADVANCE_PC);
    file.uleb(u64::from(object.code_len() - offset));
    file.u8(0);
    file.uleb(1);
    file.u8(DW_LNE_END_SEQUENCE);
}

#[cfg(test)]
mod tests {
    use alloc::string::ToString;
    use alloc::vec;

    use hype_corpus::{DebugFunction, DebugInfo, DebugRow, Executable};
    use hype_target::{Arch, Os, Target};

    use super::*;
    use crate::row::Row;

    const TARGETS: [Target; 3] = [
        Target {
            arch: Arch::X86_64,
            os: Os::Linux,
        },
        Target {
            arch: Arch::Aarch64,
            os: Os::Macos,
        },
        Target {
            arch: Arch::X86_64,
            os: Os::Windows,
        },
    ];

    /// `push rbp` and `mov rbp, rsp`, as a function of a PE file starts, up to `len` bytes.
    fn code(len: usize) -> Vec<u8> {
        let mut code = vec![0x55, 0x48, 0x89, 0xe5];
        code.resize(len, 0x90);
        code
    }

    #[test]
    fn a_debugger_reads_the_rows_back() {
        let mut object = Object::default();
        let main = object.add_source("src/main.hype");
        let vec = object.add_source("std/src/vec.hype");
        // Each step a row takes from the one before: a line within the opcodes that are a row,
        // from 5 back to 8 on, and one past either; a far address; another file; a column
        // alone; the largest line and column; and no file.
        let functions = [
            ("_start", 8, vec![(0, None)]),
            (
                "main.main[Out]",
                0x4000,
                vec![
                    (0, Some((main, 3, 4))),
                    (4, Some((main, 11, 5))),
                    (5, Some((main, 6, 5))),
                    (6, Some((main, 15, 5))),
                    (7, Some((main, 9, 5))),
                    (0x3fff, Some((main, 9, 200))),
                ],
            ),
            (
                "std.vec.Vec.push",
                300,
                vec![
                    (0, Some((vec, u32::MAX, u32::MAX))),
                    (8, Some((vec, 1, 1))),
                    (270, Some((vec, 2, 1))),
                ],
            ),
            ("panic", 4, vec![(0, None)]),
        ];
        let path = |source| {
            if source == main {
                "src/main.hype"
            } else {
                "std/src/vec.hype"
            }
        };
        for (name, len, rows) in &functions {
            let start = object.code_len();
            for (nth, &(at, place)) in rows.iter().enumerate() {
                object.add_row(Row {
                    offset: start + at,
                    place: place.map(|(source, line, col)| SourcePlace { source, line, col }),
                    is_prologue_end: nth == 1,
                });
            }
            object.add_function(name, &code(*len));
        }

        for target in TARGETS {
            let executable = Executable::read(&object.link(target, "a.pdb").unwrap().executable);
            let text = executable.section("text").unwrap();
            let mut expected = DebugInfo {
                functions: Vec::new(),
                rows: Vec::new(),
                end: text.addr + text.bytes.len() as u64,
            };
            let mut addr = text.addr;
            for (name, len, rows) in &functions {
                expected.functions.push(DebugFunction {
                    name: name.to_string(),
                    addr,
                    len: u32::try_from(*len).unwrap(),
                    declared: rows[0]
                        .1
                        .map(|(source, line, _)| (path(source).to_string(), line)),
                });
                for (nth, &(at, place)) in rows.iter().enumerate() {
                    expected.rows.push(DebugRow {
                        addr: addr + u64::from(at),
                        place: place
                            .map(|(source, line, col)| (path(source).to_string(), line, col)),
                        is_prologue_end: nth == 1,
                    });
                }
                addr += *len as u64;
            }
            assert_eq!(DebugInfo::read(&executable), Some(expected), "{target}");
        }
    }

    #[test]
    fn debug_info_leaves_what_runs_as_it_was() {
        let mut object = Object::default();
        object.add_function("main", &code(8));
        let plain = TARGETS.map(|target| object.link(target, "a.pdb").unwrap().executable);

        let mut object = Object::default();
        let source = object.add_source("src/main.hype");
        let place = SourcePlace {
            source,
            line: 1,
            col: 1,
        };
        object.add_row(Row {
            offset: 0,
            place: Some(place),
            is_prologue_end: false,
        });
        object.add_function("main", &code(8));
        let debug = TARGETS.map(|target| object.link(target, "a.pdb").unwrap().executable);
        object.strip();
        for ((target, plain), debug) in TARGETS.into_iter().zip(plain).zip(debug) {
            assert_eq!(
                object.link(target, "a.pdb").unwrap().executable,
                plain,
                "{target}"
            );
            let without = Executable::read(&plain);
            assert_eq!(DebugInfo::read(&without), None);
            let with = Executable::read(&debug);
            assert!(DebugInfo::read(&with).is_some());
            let names: Vec<&str> = with.sections().iter().map(|it| it.name.as_str()).collect();
            for section in without.sections() {
                assert!(
                    names.contains(&section.name.as_str()),
                    "{target}: {names:?}"
                );
            }
            // Windows has the record of the PDB beside them.
            let added = if target.os == Os::Windows { 4 } else { 3 };
            assert_eq!(names.len(), without.sections().len() + added, "{target}");
            assert_eq!(
                with.section("text").unwrap().bytes,
                without.section("text").unwrap().bytes,
                "{target}"
            );
        }
    }

    #[test]
    #[should_panic(expected = "a function starts with a row")]
    fn a_function_with_no_row_among_others_is_a_bug() {
        let mut object = Object::default();
        object.add_row(Row {
            offset: 0,
            place: None,
            is_prologue_end: false,
        });
        object.add_function("one", &code(4));
        object.add_function("two", &code(4));
        drop(object.link(TARGETS[0], "a.pdb"));
    }
}
