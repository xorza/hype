//! A static ELF executable for aarch64 Linux: no interpreter and nothing to relocate at load.
//!
//! The file is the headers, the code, the read-only data, the writable data, then what only a
//! tool reads: a symbol a function, the names, and the section headers. Each of the three
//! parts a program uses is a segment of its own, none both writable and executable. A segment
//! starts in the file where the one before ended, and in memory on the next 64 KiB page at
//! the same place in it, as the loader asks: so the file has no padding between them, and
//! every page size an aarch64 kernel runs keeps them apart.

use alloc::vec::Vec;

use hyperion_collections::index;

use crate::error::LinkError;
use crate::object::{DatumKind, Object};
use crate::relocation::SymbolRef;

/// What a segment is aligned to: the largest page an aarch64 kernel runs.
pub(crate) const SEGMENT_ALIGN: u32 = 0x1_0000;
/// Where the file's first byte is in memory, as GNU ld places an aarch64 executable.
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

/// A length as the file states one. Lossless: no host of the compiler has a `usize` wider
/// than 64 bits.
const fn len(bytes: &[u8]) -> u64 {
    bytes.len() as u64
}

/// The bytes of a file, written from its start, every number low byte first.
#[derive(Debug, Default)]
struct File {
    bytes: Vec<u8>,
}

/// A run of the file that is loaded: where it is in the file and in memory.
#[derive(Debug, Clone, Copy, Default)]
struct Part {
    offset: u64,
    addr: u64,
    size: u64,
    align: u64,
}

/// The datums of one kind, one after another, each at its alignment.
#[derive(Debug, Default)]
struct Data {
    bytes: Vec<u8>,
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

impl File {
    fn len(&self) -> u64 {
        len(&self.bytes)
    }

    fn u8(&mut self, value: u8) {
        self.bytes.push(value);
    }

    fn u16(&mut self, value: u16) {
        self.bytes.extend_from_slice(&value.to_le_bytes());
    }

    fn u32(&mut self, value: u32) {
        self.bytes.extend_from_slice(&value.to_le_bytes());
    }

    fn u64(&mut self, value: u64) {
        self.bytes.extend_from_slice(&value.to_le_bytes());
    }

    fn bytes(&mut self, bytes: &[u8]) {
        self.bytes.extend_from_slice(bytes);
    }

    /// Zeros up to an offset, which is not before the end.
    fn pad_to(&mut self, offset: u64) {
        assert!(self.len() <= offset);
        let len = usize::try_from(offset).expect("a file a host builds fits its memory");
        self.bytes.resize(len, 0);
    }

    /// A program header: what the loader maps, and how.
    fn segment(&mut self, kind: u32, flags: u32, offset: u64, addr: u64, size: u64) {
        self.u32(kind);
        self.u32(flags);
        self.u64(offset);
        // The address in memory, and the physical one, which nothing reads.
        self.u64(addr);
        self.u64(addr);
        // In the file and in memory: nothing is zeros alone.
        self.u64(size);
        self.u64(size);
        self.u64(match kind {
            PT_LOAD => u64::from(SEGMENT_ALIGN),
            _ => 0,
        });
    }

    fn section(&mut self, section: &Section) {
        self.u32(section.name);
        self.u32(section.kind);
        self.u64(section.flags);
        self.u64(section.addr);
        self.u64(section.offset);
        self.u64(section.size);
        self.u32(section.link);
        self.u32(section.info);
        self.u64(section.align);
        self.u64(section.entry_len);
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

pub(crate) fn link(object: &Object) -> Result<Vec<u8>, LinkError> {
    // Where each datum starts in the data of its kind.
    let mut datum_offsets = Vec::with_capacity(index::to_usize(object.datums.len()));
    let (mut read_only, mut writable) = (Data::default(), Data::default());
    for datum in &object.datums {
        let data = match datum.kind {
            DatumKind::ReadOnly => &mut read_only,
            DatumKind::Writable => &mut writable,
        };
        let align = index::to_usize(datum.align);
        data.bytes
            .resize(data.bytes.len().next_multiple_of(align), 0);
        datum_offsets.push(len(&data.bytes));
        let bytes = index::to_usize(datum.bytes.start)..index::to_usize(datum.bytes.end);
        data.bytes.extend_from_slice(&object.data[bytes]);
        data.align = data.align.max(u64::from(datum.align));
    }
    // The data there is, each kind with how it is mapped and what its section is called. A
    // kind with no datum has no segment and no section.
    let datas = [
        (&read_only, PF_R, ".rodata", SHF_ALLOC),
        (&writable, PF_R | PF_W, ".data", SHF_ALLOC | SHF_WRITE),
    ];
    let datas: Vec<_> = datas
        .into_iter()
        .filter(|(data, ..)| !data.bytes.is_empty())
        .collect();
    let data_count = u16::try_from(datas.len()).expect("two kinds at most");
    // The code and the stack's, then the data.
    let segment_count = 2 + data_count;

    let headers_len = u64::from(HEADER_LEN) + u64::from(PROGRAM_HEADER_LEN * segment_count);
    // The headers' length is a multiple of 8, so an instruction starts on one of 4.
    let text = Part {
        offset: headers_len,
        addr: BASE + headers_len,
        size: len(&object.code),
        align: 4,
    };
    let mut parts = Vec::with_capacity(datas.len());
    let mut last = text;
    for (data, ..) in &datas {
        last = last.next(len(&data.bytes), data.align);
        parts.push(last);
    }
    let part_of = |kind: DatumKind| {
        let nth = match kind {
            DatumKind::ReadOnly => 0,
            DatumKind::Writable => usize::from(!read_only.bytes.is_empty()),
        };
        parts[nth]
    };

    let mut code = object.code.clone();
    for relocation in &object.relocations {
        let target = match relocation.target {
            SymbolRef::Function(function) => {
                text.addr + u64::from(object.functions[function].code.start)
            }
            SymbolRef::Datum(datum) => {
                let offset = datum_offsets[index::to_usize(datum.index())];
                part_of(object.datums[datum].kind).addr + offset
            }
        };
        let at = index::to_usize(relocation.offset);
        assert_eq!(at % 4, 0, "a relocation is of an instruction");
        let instruction = code.get_mut(at..at + 4);
        let instruction: &mut [u8; 4] = instruction
            .and_then(|bytes| bytes.try_into().ok())
            .expect("a relocation is of an instruction of the object");
        let place = text.addr + u64::from(relocation.offset);
        let target = target.wrapping_add_signed(relocation.addend);
        let patched = relocation
            .kind
            .patch(u32::from_le_bytes(*instruction), place, target)?;
        *instruction = patched.to_le_bytes();
    }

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
        let name = index::to_usize(function.name.start)..index::to_usize(function.name.end);
        names.extend_from_slice(&object.names.as_bytes()[name]);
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
    // ET_EXEC, EM_AARCH64, version 1.
    file.u16(2);
    file.u16(183);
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
    file.segment(PT_LOAD, PF_R | PF_X, 0, BASE, text.end());
    for (part, &(_, flags, ..)) in parts.iter().zip(&datas) {
        file.segment(PT_LOAD, flags, part.offset, part.addr, part.size);
    }
    // A stack that is not executable.
    file.segment(PT_GNU_STACK, PF_R | PF_W, 0, 0, 0);
    debug_assert_eq!(file.len(), text.offset);

    file.bytes(&code);
    for (part, (data, ..)) in parts.iter().zip(&datas) {
        file.pad_to(part.offset);
        file.bytes(&data.bytes);
    }
    file.pad_to(symtab_offset);
    file.bytes(&symbols.bytes);
    file.bytes(&names);
    file.bytes(&section_names);
    file.pad_to(sections_offset);
    for section in &sections {
        file.section(section);
    }
    Ok(file.bytes)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::relocation::{Relocation, RelocationKind};
    use crate::target::{Arch, Os, Target};

    const LINUX: Target = Target {
        arch: Arch::Aarch64,
        os: Os::Linux,
    };
    /// `ret`.
    const RET: [u8; 4] = [0xc0, 0x03, 0x5f, 0xd6];

    /// The bytes of numbers low byte first, each given with how many bytes it takes: zeros
    /// past the eighth.
    fn le(fields: &[(u64, usize)]) -> Vec<u8> {
        let mut bytes = Vec::new();
        for &(value, width) in fields {
            let value = value.to_le_bytes();
            let low = width.min(value.len());
            assert!(value[low..].iter().all(|&byte| byte == 0), "{value:?}");
            bytes.extend_from_slice(&value[..low]);
            bytes.resize(bytes.len() + width - low, 0);
        }
        bytes
    }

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
    }

    #[test]
    fn each_kind_of_data_is_a_segment_and_each_datum_at_its_alignment() {
        let mut object = Object::default();
        object.add_function("start", &[0; 8]);
        let byte = object.add_datum(&[1], 1, DatumKind::ReadOnly);
        let counter = object.add_datum(&[2; 8], 8, DatumKind::Writable);
        let word = object.add_datum(&[3; 4], 4, DatumKind::ReadOnly);
        // `adrp x0` and `add x0, x0` of each datum, in the eight bytes of the function.
        for (offset, kind) in [(0, RelocationKind::AdrPage21), (4, RelocationKind::AddLo12)] {
            object.add_relocation(Relocation {
                offset,
                kind,
                target: SymbolRef::Datum(word),
                addend: 0,
            });
        }
        let _ = (byte, counter);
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
        assert_eq!(
            file[0x128..0x138],
            [1, 0, 0, 0, 3, 3, 3, 3, 2, 2, 2, 2, 2, 2, 2, 2]
        );

        // The word is at 0x41_012c: one 4 KiB page of sixteen past the code's, 0x40_0120, so
        // `adrp` holds 16, its low two bits zero and 4 at bit 5, and `add` holds 0x12c.
        assert_eq!(file[0x120..0x124], (4_u32 << 5).to_le_bytes());
        assert_eq!(file[0x124..0x128], (0x12c_u32 << 10).to_le_bytes());
    }

    #[test]
    fn a_call_is_filled_with_the_distance_to_its_function() {
        let mut object = Object::default();
        let first = object.add_function("first", &[0; 8]);
        let second = object.add_function("second", &[0; 4]);
        // From the second instruction of the first function to the second function, and back
        // from there to the first, with an addend of one instruction.
        object.add_relocation(Relocation {
            offset: 4,
            kind: RelocationKind::Call26,
            target: SymbolRef::Function(second),
            addend: 0,
        });
        object.add_relocation(Relocation {
            offset: 8,
            kind: RelocationKind::Call26,
            target: SymbolRef::Function(first),
            addend: 4,
        });
        assert_eq!(object.code_len(), 12);
        let file = object.link(LINUX).unwrap();
        // One instruction ahead, and one back: 26 bits of ones.
        assert_eq!(file[0xb4..0xb8], 1_u32.to_le_bytes());
        assert_eq!(file[0xb8..0xbc], 0x03ff_ffff_u32.to_le_bytes());
    }

    #[test]
    fn every_other_target_is_unsupported() {
        let mut object = Object::default();
        object.add_function("start", &RET);
        for arch in [Arch::Aarch64, Arch::X86_64] {
            for os in [Os::Linux, Os::Macos, Os::Windows] {
                let target = Target { arch, os };
                if target != LINUX {
                    assert_eq!(object.link(target), Err(LinkError::Unsupported(target)));
                }
            }
        }
    }
}
