//! A static ELF executable for Linux: no interpreter and nothing to relocate at load.
//!
//! The file is the headers, the code, the read-only data, that of it that holds addresses, the
//! writable data, then what only a tool reads: a symbol a function, the names, and the section
//! headers. Each of the four parts a program uses is a segment of its own, none both writable and
//! executable. A segment starts in the file where the one before ended, and in memory on the next
//! 64 KiB page at the same place in it, as the loader asks: so the file has no padding between
//! them, and every page size a kernel runs keeps them apart.

use alloc::vec::Vec;

use collections::index;
use target::Arch;

use crate::error::LinkError;
use crate::file::{File, len};
use crate::object::{DatumId, DatumKind, Object};

/// What a segment is aligned to: the largest page a kernel runs, an aarch64 one.
const SEGMENT_ALIGN: u32 = 0x1_0000;
const _: () = assert!(Object::ALIGN_MAX <= SEGMENT_ALIGN);
/// Where the file's first byte is in memory, as GNU ld places an executable of either
/// architecture.
const BASE: u64 = 0x40_0000;

const HEADER_LEN: u16 = 64;
const PROGRAM_HEADER_LEN: u16 = 56;
const SECTION_HEADER_LEN: u16 = 64;
const SYMBOL_LEN: u64 = 24;

const PT_LOAD: u32 = 1;
const PT_GNU_STACK: u32 = 0x6474_e551;
const PF_X: u32 = 1;
const PF_W: u32 = 2;
const PF_R: u32 = 4;
const SHT_PROGBITS: u32 = 1;
const SHT_SYMTAB: u32 = 2;
const SHT_STRTAB: u32 = 3;
const SHF_WRITE: u64 = 1;
const SHF_ALLOC: u64 = 2;
const SHF_EXECINSTR: u64 = 4;

/// A run of the file that is loaded: where it is in the file and in memory.
#[derive(Debug, Clone, Copy, Default)]
struct Part {
    offset: u64,
    addr: u64,
    size: u64,
    align: u64,
}

/// One section header, which a disassembler finds the code and its symbols by.
#[derive(Debug, Default)]
struct Section {
    name: u32,
    kind: u32,
    flags: u64,
    addr: u64,
    offset: u64,
    size: u64,
    link: u32,
    info: u32,
    align: u64,
    entry_len: u64,
}

/// A program header: what the loader maps, and how.
fn segment(file: &mut File, kind: u32, flags: u32, offset: u64, addr: u64, size: u64) {
    file.u32(kind);
    file.u32(flags);
    file.u64(offset);
    // The address in memory, and the physical one, which nothing reads.
    file.u64(addr);
    file.u64(addr);
    // In the file and in memory: nothing is zeros alone.
    file.u64(size);
    file.u64(size);
    file.u64(match kind {
        PT_LOAD => u64::from(SEGMENT_ALIGN),
        _ => 0,
    });
}

impl Section {
    fn write(&self, file: &mut File) {
        file.u32(self.name);
        file.u32(self.kind);
        file.u64(self.flags);
        file.u64(self.addr);
        file.u64(self.offset);
        file.u64(self.size);
        file.u32(self.link);
        file.u32(self.info);
        file.u64(self.align);
        file.u64(self.entry_len);
    }
}

impl Part {
    const fn end(self) -> u64 {
        self.offset + self.size
    }

    /// The part of `size` bytes, aligned to `align`, that follows `self` in the file, in a
    /// segment of its own.
    fn next(self, size: u64, align: u64) -> Self {
        let offset = self.end().next_multiple_of(align);
        let page = (self.addr + self.size).next_multiple_of(u64::from(SEGMENT_ALIGN));
        Self {
            offset,
            addr: page + offset % u64::from(SEGMENT_ALIGN),
            size,
            align,
        }
    }

    /// The header of the section this part is.
    fn section(self, name: u32, flags: u64) -> Section {
        Section {
            name,
            kind: SHT_PROGBITS,
            flags,
            addr: self.addr,
            offset: self.offset,
            size: self.size,
            align: self.align,
            ..Section::default()
        }
    }
}

/// The machine a file's header states its code is for.
const fn machine(arch: Arch) -> u16 {
    match arch {
        // EM_AARCH64 and EM_X86_64.
        Arch::Aarch64 => 183,
        Arch::X86_64 => 62,
    }
}

pub(crate) fn link(object: &Object, arch: Arch) -> Result<Vec<u8>, LinkError> {
    let mut layout = object.lay_out_data();
    // The data there is, each kind with how it is mapped and what its section is called. A
    // kind with no datum has no segment and no section.
    let datas = [
        (DatumKind::ReadOnly, PF_R, ".rodata", SHF_ALLOC),
        (DatumKind::Addresses, PF_R, ".data.rel.ro", SHF_ALLOC),
        (
            DatumKind::Writable,
            PF_R | PF_W,
            ".data",
            SHF_ALLOC | SHF_WRITE,
        ),
    ];
    let datas: Vec<_> = datas
        .into_iter()
        .filter(|&(kind, ..)| !layout.data(kind).bytes.is_empty())
        .collect();
    let data_count = u16::try_from(datas.len()).expect("three kinds at most");
    // The code and the stack's, then the data.
    let segment_count = 2 + data_count;

    let headers_len = u64::from(HEADER_LEN) + u64::from(PROGRAM_HEADER_LEN * segment_count);
    // The headers' length is a multiple of 8, so an aarch64 instruction starts on one of 4.
    let text = Part {
        offset: headers_len,
        addr: BASE + headers_len,
        size: len(&object.code),
        align: 4,
    };
    let mut parts = Vec::with_capacity(datas.len());
    let mut last = text;
    for &(kind, ..) in &datas {
        let data = layout.data(kind);
        last = last.next(len(&data.bytes), data.align);
        parts.push(last);
    }
    let part_of = |kind: DatumKind| {
        let nth = datas.iter().position(|&(each, ..)| each == kind);
        parts[nth.expect("a kind a datum is of has a part")]
    };
    object.patch_data(&mut layout, text.addr, |kind| part_of(kind).addr)?;

    let datum = |datum: DatumId| {
        let offset = layout.offsets[index::to_usize(datum.index())];
        part_of(object.datums[datum].kind).addr + offset
    };
    let import = |_| unreachable!("a static executable imports nothing");
    let code = object.patched_code(text.addr, datum, import)?;

    // What only a tool reads: a symbol a function after the null one, and the names.
    let mut names = Vec::from([0_u8]);
    let mut symbols = File::default();
    symbols.pad_to(SYMBOL_LEN);
    for function in &object.functions {
        symbols.u32(index::from_usize(names.len()));
        // STB_GLOBAL and STT_FUNC, in the first section after the null one, `.text`.
        symbols.u8((1 << 4) | 2);
        symbols.u8(0);
        symbols.u16(1);
        symbols.u64(text.addr + u64::from(function.code.start));
        symbols.u64(u64::from(function.code.end - function.code.start));
        names.extend_from_slice(object.text(&function.name).as_bytes());
        names.push(0);
    }
    let mut section_names = Vec::from([0_u8]);
    let mut name = |name: &str| {
        let at = index::from_usize(section_names.len());
        section_names.extend_from_slice(name.as_bytes());
        section_names.push(0);
        at
    };
    // The null section, `.text`, the data, then the three tables.
    let mut sections = Vec::from([
        Section::default(),
        text.section(name(".text"), SHF_ALLOC | SHF_EXECINSTR),
    ]);
    for (part, &(_, _, section, flags)) in parts.iter().zip(&datas) {
        sections.push(part.section(name(section), flags));
    }
    let symtab_offset = last.end().next_multiple_of(8);
    let strtab_offset = symtab_offset + symbols.len();
    let shstrtab_offset = strtab_offset + len(&names);
    let table = |name: u32, kind: u32, offset: u64, size: u64| Section {
        name,
        kind,
        offset,
        size,
        align: 1,
        ..Section::default()
    };
    let section_count = 5 + data_count;
    sections.push(Section {
        // Its symbols' names are in the section after it, and the first symbol that is not
        // local is the one after the null symbol.
        link: u32::from(section_count) - 2,
        info: 1,
        align: 8,
        entry_len: SYMBOL_LEN,
        ..table(name(".symtab"), SHT_SYMTAB, symtab_offset, symbols.len())
    });
    sections.push(table(
        name(".strtab"),
        SHT_STRTAB,
        strtab_offset,
        len(&names),
    ));
    // Its own name is among those it holds, so its size waits for that.
    let shstrtab_name = name(".shstrtab");
    sections.push(table(
        shstrtab_name,
        SHT_STRTAB,
        shstrtab_offset,
        len(&section_names),
    ));
    debug_assert_eq!(sections.len(), usize::from(section_count));
    let sections_offset = (shstrtab_offset + len(&section_names)).next_multiple_of(8);

    let entry = object.functions.iter().next();
    let entry = entry.expect("a program starts at a function");
    let mut file = File::default();
    file.bytes(b"\x7fELF");
    // 64 bits, low byte first, version 1, the System V ABI, and zeros up to 16 bytes.
    file.bytes(&[2, 1, 1, 0]);
    file.pad_to(16);
    // ET_EXEC, the machine, version 1.
    file.u16(2);
    file.u16(machine(arch));
    file.u32(1);
    file.u64(text.addr + u64::from(entry.code.start));
    file.u64(u64::from(HEADER_LEN));
    file.u64(sections_offset);
    // No flags.
    file.u32(0);
    file.u16(HEADER_LEN);
    file.u16(PROGRAM_HEADER_LEN);
    file.u16(segment_count);
    file.u16(SECTION_HEADER_LEN);
    file.u16(section_count);
    // The section of the sections' names is the last.
    file.u16(section_count - 1);
    debug_assert_eq!(file.len(), u64::from(HEADER_LEN));

    // The code's segment starts at the file's first byte, so the headers are in it.
    segment(&mut file, PT_LOAD, PF_R | PF_X, 0, BASE, text.end());
    for (part, &(_, flags, ..)) in parts.iter().zip(&datas) {
        segment(&mut file, PT_LOAD, flags, part.offset, part.addr, part.size);
    }
    // A stack that is not executable.
    segment(&mut file, PT_GNU_STACK, PF_R | PF_W, 0, 0, 0);
    debug_assert_eq!(file.len(), text.offset);

    file.bytes(&code);
    for (part, &(kind, ..)) in parts.iter().zip(&datas) {
        file.pad_to(part.offset);
        file.bytes(&layout.data(kind).bytes);
    }
    file.pad_to(symtab_offset);
    file.bytes(&symbols.bytes);
    file.bytes(&names);
    file.bytes(&section_names);
    file.pad_to(sections_offset);
    for section in &sections {
        section.write(&mut file);
    }
    Ok(file.bytes)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::file::le;
    use crate::relocation::{DataRelocation, DataTarget, Relocation, RelocationKind, SymbolRef};
    use target::{Os, Target};

    const LINUX: Target = Target {
        arch: Arch::Aarch64,
        os: Os::Linux,
    };
    /// `ret`.
    const RET: [u8; 4] = [0xc0, 0x03, 0x5f, 0xd6];

    #[test]
    fn the_headers_of_one_function_and_one_datum() {
        let mut object = Object::default();
        object.add_function("f", &RET);
        object.add_datum(b"abc", 1, DatumKind::ReadOnly);
        let file = object.link(LINUX).unwrap();

        // Three segments: 64 + 3 * 56 bytes of headers, so the code is at 0xe8, four bytes,
        // and the datum at 0xec, on the next 64 KiB page at the same place in it.
        // The symbols follow at the next multiple of 8, 0xf0: two of 24 bytes, to 0x120. Then
        // `\0f\0`, to 0x123, and the six names of sections, 1 + 6 + 8 + 8 + 8 + 10 = 41
        // bytes, to 0x14c, where 0x150 is the next multiple of 8.
        let header = le(&[
            (0x464c_457f, 4),
            (0x0001_0102, 4),
            (0, 8),
            (2, 2),
            (183, 2),
            (1, 4),
            (0x40_00e8, 8),
            (64, 8),
            (0x150, 8),
            (0, 4),
            (64, 2),
            (56, 2),
            (3, 2),
            (64, 2),
            (6, 2),
            (5, 2),
        ]);
        assert_eq!(file[..64], header);

        let code = le(&[
            (1, 4),
            (5, 4),
            (0, 8),
            (0x40_0000, 8),
            (0x40_0000, 8),
            (0xec, 8),
            (0xec, 8),
            (0x1_0000, 8),
        ]);
        assert_eq!(file[64..120], code);
        let read_only = le(&[
            (1, 4),
            (4, 4),
            (0xec, 8),
            (0x41_00ec, 8),
            (0x41_00ec, 8),
            (3, 8),
            (3, 8),
            (0x1_0000, 8),
        ]);
        assert_eq!(file[120..176], read_only);
        let stack = le(&[(0x6474_e551, 4), (6, 4), (0, 48)]);
        assert_eq!(file[176..232], stack);

        assert_eq!(file[0xe8..0xec], RET);
        assert_eq!(file[0xec..0xef], *b"abc");
        // The null symbol, then `f`: its name at 1, a global function of section 1.
        let symbols = le(&[
            (0, 24),
            (1, 4),
            (0x12, 1),
            (0, 1),
            (1, 2),
            (0x40_00e8, 8),
            (4, 8),
        ]);
        assert_eq!(file[0xf0..0x120], symbols);
        assert_eq!(file[0x120..0x123], *b"\0f\0");
        let names = b"\0.text\0.rodata\0.symtab\0.strtab\0.shstrtab\0";
        assert_eq!(file[0x123..0x14c], *names);

        // Six section headers of 64 bytes end the file.
        assert_eq!(file.len(), 0x150 + 6 * 64);
        assert_eq!(file[0x150..0x190], [0; 64]);
        // `.text`: its name at 1, PROGBITS, allocated and executable.
        let text = le(&[
            (1, 4),
            (1, 4),
            (6, 8),
            (0x40_00e8, 8),
            (0xe8, 8),
            (4, 8),
            (0, 8),
            (4, 8),
            (0, 8),
        ]);
        assert_eq!(file[0x190..0x1d0], text);
        // `.symtab`: its name at 15, SYMTAB, its names in section 4, one local symbol.
        let symtab = le(&[
            (15, 4),
            (2, 4),
            (0, 8),
            (0, 8),
            (0xf0, 8),
            (48, 8),
            (4, 4),
            (1, 4),
            (8, 8),
            (24, 8),
        ]);
        assert_eq!(file[0x210..0x250], symtab);
        // `.shstrtab`, the last: its name at 31, STRTAB, 41 bytes at 0x123.
        let shstrtab = le(&[
            (31, 4),
            (3, 4),
            (0, 16),
            (0x123, 8),
            (41, 8),
            (0, 8),
            (1, 8),
            (0, 8),
        ]);
        assert_eq!(file[0x290..0x2d0], shstrtab);
    }

    #[test]
    fn an_object_with_no_data_has_two_segments() {
        let mut object = Object::default();
        object.add_function("start", &RET);
        let file = object.link(LINUX).unwrap();
        // 64 + 2 * 56 bytes of headers.
        assert_eq!(file[24..32], 0x40_00b0_u64.to_le_bytes());
        assert_eq!(file[56..58], 2_u16.to_le_bytes());
        assert_eq!(file[0xb0..0xb4], RET);
        // The null section, `.text` and the three tables.
        assert_eq!(file[60..62], 5_u16.to_le_bytes());

        // For x86-64 the header states another machine, and nothing else differs.
        let mut other = object
            .link(Target {
                arch: Arch::X86_64,
                os: Os::Linux,
            })
            .unwrap();
        assert_eq!(other[18..20], 62_u16.to_le_bytes());
        other[18..20].copy_from_slice(&183_u16.to_le_bytes());
        assert_eq!(other, file);
    }

    #[test]
    fn a_distance_is_filled_in_at_any_offset() {
        let mut object = Object::default();
        // `call` of the second function, one byte in, and `ret`.
        object.add_function("first", &[0xe8, 0, 0, 0, 0, 0xc3]);
        let second = object.add_function("second", &[0xc3]);
        object.add_relocation(Relocation {
            offset: 1,
            kind: RelocationKind::Rel32,
            target: SymbolRef::Function(second),
        });
        let file = object.link(LINUX).unwrap();
        // From the `ret` after the call to the function after it.
        assert_eq!(file[0xb0..0xb7], [0xe8, 1, 0, 0, 0, 0xc3, 0xc3]);
    }

    #[test]
    fn each_kind_of_data_is_a_segment_and_each_datum_at_its_alignment() {
        let mut object = Object::default();
        let start = object.add_function("start", &[0; 8]);
        let byte = object.add_datum(&[1], 1, DatumKind::ReadOnly);
        let counter = object.add_datum(&[2; 8], 8, DatumKind::Writable);
        let word = object.add_datum(&[3; 4], 4, DatumKind::ReadOnly);
        // `adrp x0` and `add x0, x0` of each datum, in the eight bytes of the function.
        for (offset, kind) in [(0, RelocationKind::AdrPage21), (4, RelocationKind::AddLo12)] {
            object.add_relocation(Relocation {
                offset,
                kind,
                target: SymbolRef::Datum(word),
            });
        }
        // The distance to the function in the word, and in the second half of the counter.
        for (datum, offset) in [(word, 0), (counter, 4)] {
            object.add_data_relocation(DataRelocation {
                datum,
                offset,
                target: DataTarget::Distance(start),
            });
        }
        let _ = byte;
        let file = object.link(LINUX).unwrap();

        // Four segments: 64 + 4 * 56 = 0x120 bytes of headers, and the code to 0x128. The
        // read-only data is one byte, three of padding and the word: 0x128 to 0x130. The
        // writable datum aligns to 8, at 0x130.
        let segment = |nth: usize| &file[64 + nth * 56..120 + nth * 56];
        let read_only = le(&[
            (1, 4),
            (4, 4),
            (0x128, 8),
            (0x41_0128, 8),
            (0x41_0128, 8),
            (8, 8),
            (8, 8),
            (0x1_0000, 8),
        ]);
        assert_eq!(segment(1), read_only);
        let writable = le(&[
            (1, 4),
            (6, 4),
            (0x130, 8),
            (0x42_0130, 8),
            (0x42_0130, 8),
            (8, 8),
            (8, 8),
            (0x1_0000, 8),
        ]);
        assert_eq!(segment(2), writable);
        // The function is at 0x40_0120, the word at 0x41_012c and the counter at 0x42_0130:
        // -0x1_000c and -0x2_0010.
        let word = (-0x1_000c_i32).to_le_bytes();
        let counter = (-0x2_0010_i32).to_le_bytes();
        assert_eq!(file[0x128..0x12c], [1, 0, 0, 0]);
        assert_eq!(file[0x12c..0x130], word);
        assert_eq!(file[0x130..0x134], [2; 4]);
        assert_eq!(file[0x134..0x138], counter);

        // The word is at 0x41_012c: one 4 KiB page of sixteen past the code's, 0x40_0120, so
        // `adrp` holds 16, its low two bits zero and 4 at bit 5, and `add` holds 0x12c.
        assert_eq!(file[0x120..0x124], (4_u32 << 5).to_le_bytes());
        assert_eq!(file[0x124..0x128], (0x12c_u32 << 10).to_le_bytes());
    }

    #[test]
    fn an_address_in_data_is_the_datums_and_the_offset() {
        let mut object = Object::default();
        object.add_function("start", &RET);
        let text = object.add_datum(b"abc", 1, DatumKind::ReadOnly);
        let table = object.add_datum(&[0; 24], 8, DatumKind::Addresses);
        // The distance to the text in the first four bytes.
        object.add_data_relocation(DataRelocation {
            datum: table,
            offset: 0,
            target: DataTarget::DatumDistance(text),
        });
        for (at, datum, offset) in [(8, text, 1), (16, table, 8)] {
            object.add_data_relocation(DataRelocation {
                datum: table,
                offset: at,
                target: DataTarget::Address { datum, offset },
            });
        }
        let file = object.link(LINUX).unwrap();
        // Four segments: 64 + 4 * 56 = 0x120 bytes of headers and the code to 0x124, where the
        // text is, to 0x127. The table aligns to 8, at 0x128, on the page after the text's.
        let segment = le(&[
            (1, 4),
            (4, 4),
            (0x128, 8),
            (0x42_0128, 8),
            (0x42_0128, 8),
            (24, 8),
            (24, 8),
            (0x1_0000, 8),
        ]);
        assert_eq!(file[64 + 2 * 56..64 + 3 * 56], segment);
        // From the table to the text, at 0x41_0124.
        let distance = u64::from((-0x1_0004_i32).cast_unsigned());
        let expected = le(&[(distance, 4), (0, 4), (0x41_0125, 8), (0x42_0130, 8)]);
        assert_eq!(file[0x128..0x140], expected);
    }

    #[test]
    fn a_call_is_filled_with_the_distance_to_its_function() {
        let mut object = Object::default();
        let first = object.add_function("first", &[0; 8]);
        let second = object.add_function("second", &[0; 4]);
        // From the second instruction of the first function to the second function, and back
        // from there to the first.
        object.add_relocation(Relocation {
            offset: 4,
            kind: RelocationKind::Call26,
            target: SymbolRef::Function(second),
        });
        object.add_relocation(Relocation {
            offset: 8,
            kind: RelocationKind::Call26,
            target: SymbolRef::Function(first),
        });
        assert_eq!(object.code_len(), 12);
        let file = object.link(LINUX).unwrap();
        // One instruction ahead, and two back.
        assert_eq!(file[0xb4..0xb8], 1_u32.to_le_bytes());
        assert_eq!(file[0xb8..0xbc], 0x03ff_fffe_u32.to_le_bytes());
    }
}
