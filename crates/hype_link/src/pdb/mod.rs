//! The debug info of a PE executable as a PDB, the one form Microsoft's debuggers read: a file
//! of streams beside the executable, which names it and shares an id with it.
//!
//! The program is one module. Its stream holds a symbol a function and the lines, and beside
//! it stand the tables a debugger finds a function in by its name and by its address. No
//! stream has a type yet. The layouts are those LLVM
//! [describes](https://llvm.org/docs/PDB/index.html) and its linker writes.

mod hash;
mod msf;
mod symbol_table;

use alloc::vec;
use alloc::vec::Vec;

use hype_collections::index;

use crate::error::LinkError;
use crate::file::{File, len};
use crate::object::{Function, Object};
use crate::pdb::hash::hash;
use crate::pdb::symbol_table::{SymbolRecord, symbol_table};
use crate::row::Row;

/// How often the PDB was written since its id was made, which the executable states too.
pub(crate) const AGE: u32 = 1;
pub(crate) const ID_LEN: usize = 16;

/// The number of each stream: the first five are fixed, and the rest are named by them.
const GLOBALS: u16 = 6;
const PUBLICS: u16 = 7;
const SYMBOLS: u16 = 8;
const SECTION_HEADERS: u16 = 9;
const MODULE: u16 = 10;
const LINK_INFO: u32 = 5;
const NAMES: u32 = 11;
const NO_STREAM: u16 = 0xffff;

const IMAGE_FILE_MACHINE_AMD64: u16 = 0x8664;
const CV_CFL_X64: u16 = 0xd0;
/// The section of the code, counted from 1.
const TEXT: u16 = 1;

const S_END: u16 = 0x0006;
const S_OBJNAME: u16 = 0x1101;
const S_PUB32: u16 = 0x110e;
const S_GPROC32: u16 = 0x1110;
const S_PROCREF: u16 = 0x1125;
const S_COMPILE3: u16 = 0x113c;
/// The most bytes a record takes, as Microsoft's linker holds one to.
const RECORD_LEN_MAX: usize = 0xff00;

const DEBUG_S_LINES: u32 = 0xf2;
const DEBUG_S_FILECHKSMS: u32 = 0xf4;
/// The bytes of a file among the checksums, of which it has none.
const FILE_LEN: u32 = 8;
/// Lines from here on have a meaning of their own, and this one is of no source line.
const LINE_SPECIAL_MIN: u32 = 0xf0_0f00;
const LINE_HIDDEN: u32 = 0xfe_efee;
/// Marks a line as a place to stop.
const LINE_IS_STATEMENT: u32 = 1 << 31;

/// The PDB of an executable: all of it but the id, which is made of the executable too.
#[derive(Debug)]
pub(crate) struct Pdb {
    /// By their numbers, the one of the id left empty.
    streams: Vec<Vec<u8>>,
}

/// What the module's stream holds, and where in it each function's symbol starts.
#[derive(Debug)]
struct Module {
    symbols: File,
    lines: File,
    functions: Vec<u32>,
}

/// The records of the symbols' stream, and the two tables over them.
#[derive(Debug)]
struct SymbolStreams {
    records: File,
    globals: File,
    publics: File,
}

impl Pdb {
    /// `section_headers` are the executable's, of 40 bytes each, the first the code's.
    pub(crate) fn new(object: &Object, section_headers: &[u8]) -> Result<Self, LinkError> {
        // A module counts its files in 16 bits.
        let file_count = u16::try_from(object.sources.len()).map_err(|_| LinkError::TooLarge)?;
        let module = Module::new(object);
        let symbols = SymbolStreams::new(object, &module.functions);
        let names: Vec<&[u8]> = object
            .sources
            .iter()
            .map(|source| object.text(&source.name).as_bytes())
            .collect();
        let program = program_stream(object, &module, file_count, &names, section_headers);
        let mut module_stream = module.symbols;
        module_stream.bytes(&module.lines.bytes);
        // No references to global symbols.
        module_stream.u32(0);
        let streams = vec![
            // The directory of the file before this one, of which there is none.
            Vec::new(),
            Vec::new(),
            no_types(),
            program.bytes,
            no_types(),
            // `/LinkInfo`, which every linker leaves empty.
            Vec::new(),
            symbols.globals.bytes,
            symbols.publics.bytes,
            symbols.records.bytes,
            Vec::from(section_headers),
            module_stream.bytes,
            string_table(&names).bytes,
        ];
        Ok(Self { streams })
    }

    pub(crate) fn streams(&self) -> &[Vec<u8>] {
        &self.streams
    }

    /// The bytes of the file, whose id is `id`.
    pub(crate) fn write(mut self, id: [u8; ID_LEN]) -> Result<Vec<u8>, LinkError> {
        self.streams[1] = info_stream(id).bytes;
        msf::write(&self.streams)
    }
}

/// The stream a debugger reads first: the id, and the streams found by their names.
fn info_stream(id: [u8; ID_LEN]) -> File {
    let mut file = File::default();
    // `VC70`; no time, so two builds of one program are one file.
    file.u32(20_000_404);
    file.u32(0);
    file.u32(AGE);
    file.bytes(&id);

    let mut names = File::default();
    // A hash table of eight places, each a name's offset among the names, and its stream.
    let mut places = [None; 8];
    for (name, stream) in [("/LinkInfo", LINK_INFO), ("/names", NAMES)] {
        // The hash is cut to 16 bits, as Microsoft's own code has it.
        let mut place = hash(name.as_bytes()) as usize & 0xffff & (places.len() - 1);
        while places[place].is_some() {
            place = (place + 1) % places.len();
        }
        places[place] = Some((index::from_usize(names.bytes.len()), stream));
        names.str(name);
    }
    file.u32(index::from_usize(names.bytes.len()));
    file.bytes(&names.bytes);
    file.u32(index::from_usize(places.iter().flatten().count()));
    file.u32(index::from_usize(places.len()));
    // Which places are taken, in one word, and which had a name that was removed, in none.
    file.u32(1);
    let taken = (0..).zip(&places).filter(|(_, place)| place.is_some());
    file.u32(taken.map(|(nth, _)| 1 << nth).sum());
    file.u32(0);
    for (name, stream) in places.into_iter().flatten() {
        file.u32(name);
        file.u32(stream);
    }
    file.u32(0);
    // `VC140`: there is a stream of ids beside the one of types.
    file.u32(20_140_508);
    file
}

/// A stream of types, or of ids, with none in it.
fn no_types() -> Vec<u8> {
    /// What the numbers of a program's own types start at.
    const FIRST_TYPE: u32 = 0x1000;
    let mut file = File::default();
    // `V80`, the length of this header, the first type and the one past the last, and the
    // bytes of the records.
    for word in [20_040_203, 56, FIRST_TYPE, FIRST_TYPE, 0] {
        file.u32(word);
    }
    // No stream of hashes, each of which would take 4 bytes, and how many buckets it would
    // have, as LLVM's linker states it.
    file.u16(NO_STREAM);
    file.u16(NO_STREAM);
    file.u32(4);
    file.u32(0x3_ffff);
    // The places of three tables in that stream.
    file.pad_to(56);
    file.bytes
}

/// A table of strings, each found by its offset among them, and that by its hash.
fn string_table(names: &[&[u8]]) -> File {
    // The one at 0 is empty.
    let mut strings = File::default();
    strings.u8(0);
    let mut offsets = Vec::with_capacity(names.len());
    for name in names {
        offsets.push(index::from_usize(strings.bytes.len()));
        strings.bytes(name);
        strings.u8(0);
    }

    // A quarter of the places at least are free, so a search ends.
    let mut places = vec![0; names.len() * 4 / 3 + 1];
    for (name, &offset) in names.iter().zip(&offsets) {
        let mut place = index::to_usize(hash(name)) % places.len();
        while places[place] != 0 {
            place = (place + 1) % places.len();
        }
        places[place] = offset;
    }

    let mut file = File::default();
    file.u32(0xeffe_effe);
    file.u32(1);
    file.u32(index::from_usize(strings.bytes.len()));
    file.bytes(&strings.bytes);
    file.u32(index::from_usize(places.len()));
    for place in places {
        file.u32(place);
    }
    file.u32(index::from_usize(names.len()));
    file
}

/// A record: its length, which does not count itself, its kind, and what `body` writes, then a
/// name, cut where the record would be too long, and zeros up to 4 bytes.
fn record(file: &mut File, kind: u16, name: &[u8], body: impl FnOnce(&mut File)) {
    let mut record = File::default();
    record.u16(kind);
    body(&mut record);
    record.bytes(name_of_record(name, record.bytes.len()));
    record.u8(0);
    let end = (record.len() + 2).next_multiple_of(4) - 2;
    record.pad_to(end);
    file.u16(u16::try_from(end).expect("a record of 64 KiB at most"));
    file.bytes(&record.bytes);
}

/// As much of a name as a record of `head_len` bytes before it has room for.
fn name_of_record(name: &[u8], head_len: usize) -> &[u8] {
    &name[..name.len().min(RECORD_LEN_MAX - head_len - 8)]
}

impl Module {
    fn new(object: &Object) -> Self {
        let mut symbols = File::default();
        // The format of what follows, `CV_SIGNATURE_C13`.
        symbols.u32(4);
        let main = object.sources.iter().next();
        let main = main.map_or("", |source| object.text(&source.name));
        // No signature.
        record(&mut symbols, S_OBJNAME, main.as_bytes(), |file| file.u32(0));
        record(&mut symbols, S_COMPILE3, b"hype", |file| {
            // The language is C, as the format has no number for this one.
            file.u32(0);
            file.u16(CV_CFL_X64);
            // The versions of the front end and of the back end, which Microsoft's tools ask
            // to be 8 at least.
            for part in [0, 0, 0, 0, 8, 0, 0, 0] {
                file.u16(part);
            }
        });

        let mut functions = Vec::with_capacity(index::to_usize(object.functions.len()));
        for (function, rows) in object.functions_with_rows() {
            let start = symbols.bytes.len();
            functions.push(index::from_usize(start));
            let code = &function.code;
            // Where a debugger that stops at the function does: past what makes its frame.
            let body = rows.get(1).map_or(0, |row| row.offset - code.start);
            record(
                &mut symbols,
                S_GPROC32,
                object.text(&function.name).as_bytes(),
                |file| {
                    // Inside no other symbol, where it ends, filled in below, and no next one.
                    file.u32(0);
                    file.u32(0);
                    file.u32(0);
                    file.u32(code.end - code.start);
                    file.u32(body);
                    file.u32(code.end - code.start);
                    // No type is stated.
                    file.u32(0);
                    file.u32(code.start);
                    file.u16(TEXT);
                    file.u8(0);
                },
            );
            let end = index::from_usize(symbols.bytes.len());
            symbols.bytes[start + 8..start + 12].copy_from_slice(&end.to_le_bytes());
            symbols.u16(2);
            symbols.u16(S_END);
        }

        Self {
            symbols,
            lines: lines(object),
            functions,
        }
    }
}

/// The files, then the lines of each function.
fn lines(object: &Object) -> File {
    let mut lines = File::default();
    subsection(&mut lines, DEBUG_S_FILECHKSMS, |file| {
        // As the table of strings has them: the empty one first.
        let mut name = 1;
        for source in &object.sources {
            file.u32(name);
            // No checksum, and zeros up to 4 bytes.
            file.u32(0);
            name += source.name.end - source.name.start + 1;
        }
    });
    for (function, rows) in object.functions_with_rows() {
        let Some(place) = rows[0].place else {
            // No source line wrote it.
            continue;
        };
        // A row for each line, not for each place on it: with a column a line would state where
        // it ends too, which Microsoft's debuggers ask for and no row knows, so LLVM leaves
        // them out as well.
        let line = |row: &Row| row.place.map_or(LINE_HIDDEN, |place| place.line);
        // The second row stays even so: it is where the body begins.
        let rows: Vec<(u32, u32)> = (0..rows.len())
            .filter(|&nth| nth < 2 || line(&rows[nth]) != line(&rows[nth - 1]))
            .map(|nth| (rows[nth].offset - function.code.start, line(&rows[nth])))
            .collect();
        subsection(&mut lines, DEBUG_S_LINES, |file| {
            file.u32(function.code.start);
            file.u16(TEXT);
            // No columns.
            file.u16(0);
            file.u32(function.code.end - function.code.start);
            // One run of lines, of one file, as a function is in one.
            file.u32(place.source.index() * FILE_LEN);
            file.u32(index::from_usize(rows.len()));
            file.u32(12 + 8 * index::from_usize(rows.len()));
            for (offset, line) in rows {
                let line = if line < LINE_SPECIAL_MIN {
                    line
                } else {
                    LINE_HIDDEN
                };
                file.u32(offset);
                file.u32(line | LINE_IS_STATEMENT);
            }
        });
    }
    lines
}

/// A part of the lines: its kind, its length, and what `body` writes, whole words.
fn subsection(file: &mut File, kind: u32, body: impl FnOnce(&mut File)) {
    file.u32(kind);
    let at = file.bytes.len();
    file.u32(0);
    body(file);
    let len = index::from_usize(file.bytes.len() - at - 4);
    debug_assert_eq!(len % 4, 0);
    file.bytes[at..at + 4].copy_from_slice(&len.to_le_bytes());
}

impl SymbolStreams {
    /// `places` is where each function's symbol starts in the module's stream.
    fn new(object: &Object, places: &[u32]) -> Self {
        let mut functions: Vec<(&Function, u32)> = object
            .functions
            .iter()
            .zip(places.iter().copied())
            .collect();
        let name = |function: &Function| object.text(&function.name).as_bytes();
        // By name, as Microsoft's linker has them.
        functions.sort_by_key(|&(function, _)| name(function));

        let mut records = File::default();
        let mut publics = Vec::with_capacity(functions.len());
        for &(function, _) in &functions {
            let offset = index::from_usize(records.bytes.len());
            record(&mut records, S_PUB32, name(function), |file| {
                // It is a function.
                file.u32(2);
                file.u32(function.code.start);
                file.u16(TEXT);
            });
            publics.push((function, offset));
        }
        let mut globals = Vec::with_capacity(functions.len());
        for &(function, place) in &functions {
            let offset = index::from_usize(records.bytes.len());
            record(&mut records, S_PROCREF, name(function), |file| {
                // No sum of the name, its symbol in the module's stream, and the module,
                // counted from 1.
                file.u32(0);
                file.u32(place);
                file.u16(1);
            });
            globals.push(SymbolRecord {
                name: name_of_record(name(function), 12),
                offset,
            });
        }

        let by_name: Vec<SymbolRecord<'_>> = publics
            .iter()
            .map(|&(function, offset)| SymbolRecord {
                name: name_of_record(name(function), 12),
                offset,
            })
            .collect();
        let by_name = symbol_table(&by_name);
        publics.sort_by_key(|(function, _)| function.code.start);
        let mut stream = File::default();
        // The bytes of the table by name, and of the one by address, then what a linker that
        // changes a program in place would need.
        stream.u32(index::from_usize(by_name.bytes.len()));
        stream.u32(4 * index::from_usize(publics.len()));
        stream.pad_to(28);
        stream.bytes(&by_name.bytes);
        for (_, offset) in publics {
            stream.u32(offset);
        }
        Self {
            records,
            globals: symbol_table(&globals),
            publics: stream,
        }
    }
}

/// What the program is made of, the stream every other but the id's is found from: the
/// module, the sections and the files.
fn program_stream(
    object: &Object,
    module: &Module,
    file_count: u16,
    names: &[&[u8]],
    section_headers: &[u8],
) -> File {
    let characteristics = section_headers[36..40].try_into().expect("four bytes");
    let characteristics = u32::from_le_bytes(characteristics);
    // The code as what one module gave: its section, its place there, its length and flags,
    // the module, and no checksums.
    let contribution = |file: &mut File| {
        file.u32(u32::from(TEXT));
        file.u32(0);
        file.u32(object.code_len());
        file.u32(characteristics);
        file.u32(0);
        file.u64(0);
    };

    let mut modules = File::default();
    modules.u32(0);
    contribution(&mut modules);
    modules.u16(0);
    modules.u16(MODULE);
    modules.u32(index::from_usize(module.symbols.bytes.len()));
    // No lines of the form before this one.
    modules.u32(0);
    modules.u32(index::from_usize(module.lines.bytes.len()));
    modules.u32(u32::from(file_count));
    // Nothing of where its files' names are, of its own file and of another PDB.
    modules.u32(0);
    modules.u64(0);
    let main = names.first().copied().unwrap_or_default();
    // Its name, and that of the file it was read from.
    for _ in 0..2 {
        modules.bytes(main);
        modules.u8(0);
    }
    modules.pad_to(modules.len().next_multiple_of(4));

    let mut contributions = File::default();
    contributions.u32(0xeffe_0000 + 19_970_605);
    contribution(&mut contributions);

    let sections = section_map(section_headers);
    let files = files(file_count, names);
    // The names of files changed as they were debugged: none.
    let changed = string_table(&[]);
    // Eleven streams of one kind of data each, of which one is here.
    let mut data = [NO_STREAM; 11];
    data[5] = SECTION_HEADERS;

    let mut file = File::default();
    // The mark, `V70`, then where the symbols are, between the versions of the tools.
    file.u32(u32::MAX);
    file.u32(19_990_903);
    file.u32(AGE);
    file.u16(GLOBALS);
    // The linker's version, 14.11, as LLVM's states: the form of the streams.
    file.u16(0x8000 | 0x0e00 | 0x000b);
    file.u16(PUBLICS);
    file.u16(0);
    file.u16(SYMBOLS);
    file.u16(0);
    for part in [&modules, &contributions, &sections, &files] {
        file.u32(index::from_usize(part.bytes.len()));
    }
    // No other file of types, twice.
    file.u64(0);
    file.u32(2 * index::from_usize(data.len()));
    file.u32(index::from_usize(changed.bytes.len()));
    file.u16(0);
    file.u16(IMAGE_FILE_MACHINE_AMD64);
    file.u32(0);
    debug_assert_eq!(file.len(), 64);
    for part in [modules, contributions, sections, files, changed] {
        file.bytes(&part.bytes);
    }
    for stream in data {
        file.u16(stream);
    }
    file
}

/// The sections in the form an older format had them.
fn section_map(section_headers: &[u8]) -> File {
    let (headers, rest) = section_headers.as_chunks::<40>();
    debug_assert!(rest.is_empty());
    let count = u16::try_from(headers.len() + 1).expect("a few sections");
    let mut file = File::default();
    file.u16(count);
    file.u16(count);
    let mut entry = |flags: u16, nth: u16, size: u32| {
        file.u16(flags);
        file.u32(0);
        file.u16(nth);
        // No name and no class.
        file.u32(u32::MAX);
        file.u32(0);
        file.u32(size);
    };
    for (nth, header) in (1..).zip(headers) {
        let word = |at: usize| {
            let word = header[at..at + 4].try_into();
            u32::from_le_bytes(word.expect("four bytes"))
        };
        // Whether it is read, written and run, then that its addresses have 32 bits and that
        // it is a section.
        let access = [(30, 0), (31, 1), (29, 2)];
        let access = access.map(|(bit, to)| u16::from((word(36) >> bit) & 1 == 1) << to);
        entry(
            access.iter().sum::<u16>() | (1 << 3) | (1 << 8),
            nth,
            word(8),
        );
    }
    // What is at an address of its own.
    entry((1 << 3) | (1 << 9), count, u32::MAX);
    file
}

/// The files of the one module, by where each name is among the names after them.
fn files(count: u16, names: &[&[u8]]) -> File {
    let mut file = File::default();
    file.u16(1);
    file.u16(count);
    // The module's first file, and how many it has.
    file.u16(0);
    file.u16(count);
    let mut offset = 0;
    for name in names {
        file.u32(offset);
        offset += index::from_usize(name.len()) + 1;
    }
    for name in names {
        file.bytes(name);
        file.u8(0);
    }
    file.pad_to(file.len().next_multiple_of(4));
    file
}

/// Whether an executable's debug info fits the 32 bits a PDB has for a size, before one is
/// written: what a function and a row take at most, and each name, which stands six times.
pub(crate) fn fits(object: &Object) -> bool {
    let functions = 256 * u64::from(object.functions.len());
    let sources = 64 * u64::from(object.sources.len());
    let rows = 8 * object.rows.len() as u64;
    let names = 6 * len(object.names.as_bytes());
    functions + sources + rows + names < 1 << 31
}

#[cfg(test)]
mod tests {
    use alloc::format;
    use alloc::string::{String, ToString};

    use hype_corpus::{Executable, Pdb as Read, PdbFunction};
    use hype_target::{Arch, Os, Target};

    use super::*;
    use crate::linked::Linked;
    use crate::row::SourcePlace;

    const WINDOWS: Target = Target {
        arch: Arch::X86_64,
        os: Os::Windows,
    };

    /// `push rbp` and `mov rbp, rsp`, as every function starts, up to `len` bytes.
    fn code(len: usize) -> Vec<u8> {
        let mut code = vec![0x55, 0x48, 0x89, 0xe5];
        code.resize(len, 0x90);
        code
    }

    /// Adds a function of `len` bytes with a row at each offset, of a file, a line and a
    /// column.
    fn add(object: &mut Object, name: &str, len: usize, rows: &[(u32, Option<SourcePlace>)]) {
        let start = object.code_len();
        for (nth, &(at, place)) in rows.iter().enumerate() {
            object.add_row(Row {
                offset: start + at,
                place,
                is_prologue_end: nth == 1,
            });
        }
        object.add_function(name, &code(len));
    }

    fn both(object: &Object) -> (Vec<u8>, Vec<u8>) {
        let Linked { executable, pdb } = object.link(WINDOWS, "pong.pdb").unwrap();
        (executable, pdb.unwrap())
    }

    #[test]
    fn a_debugger_reads_the_functions_and_the_lines_back() {
        let mut object = Object::default();
        let main = object.add_source("src/main.hype");
        let vec = object.add_source("std/src/vec.hype");
        let at = |source, line, col| Some(SourcePlace { source, line, col });
        add(&mut object, "_start", 5, &[(0, None)]);
        // The body on the function's own line, another place on a line, and a line gone back
        // to.
        let rows = [
            (0, at(main, 3, 4)),
            (4, at(main, 3, 20)),
            (5, at(main, 4, 5)),
            (6, at(main, 4, 9)),
            (9, at(main, 3, 20)),
        ];
        add(&mut object, "main.main[Out]", 10, &rows);
        // The last line there is a number for, and one past it.
        let rows = [
            (0, at(vec, 1, 1)),
            (4, at(vec, 0xf0_0eff, 1)),
            (6, at(vec, 0xf0_0f00, 1)),
        ];
        add(&mut object, "std/vec.Vec.push", 7, &rows);

        let (executable, pdb) = both(&object);
        let read = Read::read(&pdb);
        let record = (read.id, 1, String::from("pong.pdb"));
        assert_eq!(read.age, 1);
        assert_eq!(Executable::pdb_record(&executable), Some(record));
        let function =
            |name: &str, offset, len, body, lines: Option<(&str, &[(u32, u32)])>| PdbFunction {
                name: name.to_string(),
                offset,
                len,
                body,
                lines: lines.map(|(file, lines)| (file.to_string(), Vec::from(lines))),
            };
        let main_lines = [(0, 3), (4, 3), (5, 4), (9, 3)];
        let vec_lines = [(0, 1), (4, 0xf0_0eff), (6, LINE_HIDDEN)];
        assert_eq!(
            read.functions,
            [
                function("_start", 0, 5, 0, None),
                function(
                    "main.main[Out]",
                    5,
                    10,
                    4,
                    Some(("src/main.hype", &main_lines))
                ),
                function(
                    "std/vec.Vec.push",
                    15,
                    7,
                    4,
                    Some(("std/src/vec.hype", &vec_lines))
                ),
            ]
        );
        // The headers of the sections are the executable's own.
        let headers = read.section_headers();
        assert_eq!(
            headers.len(),
            40 * Executable::read(&executable).sections().len()
        );
        assert!(
            executable
                .windows(headers.len())
                .any(|bytes| bytes == headers)
        );

        assert_eq!(both(&object), (executable, pdb), "two builds are one");
        // Another line is another program.
        let mut other = Object::default();
        let source = other.add_source("src/main.hype");
        add(&mut other, "_start", 5, &[(0, at(source, 1, 1))]);
        let first = Read::read(&both(&other).1);
        let mut other = Object::default();
        let source = other.add_source("src/main.hype");
        add(&mut other, "_start", 5, &[(0, at(source, 2, 1))]);
        assert_ne!(Read::read(&both(&other).1).id, first.id);
    }

    #[test]
    fn a_function_is_found_by_its_name_among_many() {
        let mut object = Object::default();
        // More than the 4096 buckets, so a chain holds several, and more than one block of
        // every stream; two of one hash by their cases; one past ASCII, and one past what a
        // record holds, which is cut.
        let mut names: Vec<String> = (0..5000).map(|nth| format!("main.f{nth}")).collect();
        names.extend(["main.Load", "main.load", "main.größe"].map(String::from));
        for name in &names {
            add(&mut object, name, 4, &[(0, None)]);
        }
        add(&mut object, &"x".repeat(RECORD_LEN_MAX), 4, &[(0, None)]);
        let read = Read::read(&both(&object).1);
        for (nth, name) in (0..).zip(&names) {
            assert_eq!(read.find(name), Some(4 * nth), "{name}");
        }
        assert_eq!(read.find("main.f5000"), None);
        assert_eq!(read.find("main.LOAD"), None);
        let addresses: Vec<u32> = (0..5004).map(|nth| 4 * nth).collect();
        assert_eq!(read.addresses(), addresses);
        let cut = &read.functions[5003].name;
        assert_eq!(cut.len(), RECORD_LEN_MAX - 37 - 8);
    }

    #[test]
    fn a_program_with_no_rows_has_no_pdb() {
        let mut object = Object::default();
        object.add_function("_start", &code(4));
        let linked = object.link(WINDOWS, "pong.pdb").unwrap();
        assert_eq!(linked.pdb, None);
        assert_eq!(Executable::pdb_record(&linked.executable), None);
    }
}
