//! A PE executable for x86-64 Windows, which loads the system's `kernel32.dll` and nothing
//! else.
//!
//! The file is the headers, then a section for each part of the program, on a page of its own in
//! memory: `.text`, the code; `.rdata`, the read-only data, the imports and the one record of how
//! a function is unwound; `.data`, the writable data; `.pdata`, an entry a function, which a
//! debugger walks the stack by; and `.reloc`, where each address of the data is. A symbol a
//! function and the names end it, which only a tool reads.
//!
//! The code names every address by its distance, so the loader places the image anywhere and
//! changes nothing in it but the imports and what `.reloc` lists. An image that holds no address
//! has none: it is not needed to be placed anywhere, as long as the headers do not say it was
//! removed.
//!
//! The layouts are those of Microsoft's
//! [PE format](https://learn.microsoft.com/en-us/windows/win32/debug/pe-format) and
//! [x64 exception handling](https://learn.microsoft.com/en-us/cpp/build/exception-handling-x64).

use alloc::vec::Vec;

use collections::index;

use crate::error::LinkError;
use crate::file::{File, len};
use crate::object::{DatumId, DatumKind, ImportId, Object};

/// Where the file's first byte is in memory if the loader leaves the image there, as
/// Microsoft's linker places an executable.
const BASE: u64 = 0x1_4000_0000;
/// What a section starts at a multiple of in memory: a page, and the largest alignment a
/// datum has.
const SECTION_ALIGN: u32 = Object::ALIGN_MAX;
/// What a section starts at a multiple of in the file: a sector.
const FILE_ALIGN: u32 = 512;

/// The DOS header, of which the loader reads the first two bytes and the last four.
const DOS_HEADER_LEN: u32 = 64;
/// The signature, the COFF header, then the optional one, which an executable must have.
const COFF_HEADER_LEN: u32 = 4 + 20;
const OPTIONAL_HEADER_LEN: u16 = 112 + 8 * DIRECTORY_COUNT;
const DIRECTORY_COUNT: u16 = 16;
const SECTION_HEADER_LEN: u32 = 40;
/// Every table is found by 32 bits with a sign, so an image has 2 GiB at most.
const IMAGE_SIZE_MAX: u64 = 1 << 31;

const IMAGE_FILE_MACHINE_AMD64: u16 = 0x8664;
/// An image that runs and may be placed past 2 GiB.
const FILE_FLAGS: u16 = 0x2 | 0x20;
const PE32_PLUS: u16 = 0x20b;
/// Windows Vista, which Microsoft's linker states for x64 unless told otherwise: the program asks
/// for nothing by its version.
const WINDOWS_VERSION: u16 = 6;
const IMAGE_SUBSYSTEM_WINDOWS_CUI: u16 = 3;
/// The image may be placed anywhere in 64 bits, its data is not run, and it does not mind a
/// terminal server.
const DLL_FLAGS: u16 = 0x20 | 0x40 | 0x100 | 0x8000;
/// The stack of the program's thread, as deep as Linux and macOS give, and how much of it is
/// there from the start.
const STACK_RESERVE: u64 = 8 << 20;
const STACK_COMMIT: u64 = 0x1000;
/// The heap Windows makes for each process, at its linker's defaults.
const HEAP_RESERVE: u64 = 1 << 20;
const HEAP_COMMIT: u64 = 0x1000;

/// Which of the directories the optional header lists each table is.
const IMPORT_DIRECTORY: usize = 1;
const EXCEPTION_DIRECTORY: usize = 3;
const RELOCATION_DIRECTORY: usize = 5;
const IMPORT_ADDRESS_DIRECTORY: usize = 12;

const CODE: u32 = 0x20 | EXECUTE | READ;
const INITIALIZED_DATA: u32 = 0x40;
const EXECUTE: u32 = 0x2000_0000;
const READ: u32 = 0x4000_0000;
const WRITE: u32 = 0x8000_0000;
/// Read as the image is loaded, and not after.
const DISCARDABLE: u32 = 0x200_0000;

/// What a block of the relocation table is of, whatever a section aligns to: a page.
const RELOCATION_PAGE: u64 = 0x1000;
/// `IMAGE_REL_BASED_DIR64`, in the high four bits of an entry: eight bytes that hold an address.
const RELOCATION_DIR64: u16 = 10 << 12;

/// The library every import is of.
const LIBRARY: &[u8] = b"kernel32.dll\0";
/// The eight bytes of one import, and of its entry in the table that names it.
const SLOT_LEN: u64 = 8;
const IMPORT_DESCRIPTOR_LEN: u64 = 20;

/// `push rbp` and `mov rbp, rsp`, which every function starts with.
const PROLOGUE: [u8; 4] = [0x55, 0x48, 0x89, 0xe5];
/// How a function that starts so is unwound, wherever in it the program is and whatever its
/// frame takes: version 1 and no handler, a prologue of 4 bytes, 2 codes, the frame's
/// register `rbp`. Then the codes, the last first: at 4 `rbp` was set, `UWOP_SET_FPREG`, and
/// at 1 it was pushed, `UWOP_PUSH_NONVOL` with the register 5.
const UNWIND: [u8; 8] = [1, 4, 2, 5, 4, 3, 1, 0x50];
const RUNTIME_FUNCTION_LEN: u64 = 12;

/// `IMAGE_SYM_DTYPE_FUNCTION`, and a symbol other files may name.
const SYMBOL_TYPE: u16 = 0x20;
const IMAGE_SYM_CLASS_EXTERNAL: u8 = 2;

/// A table of the image: where it is from the image's first byte, and its bytes.
#[derive(Debug, Clone, Copy, Default)]
struct Directory {
    addr: u64,
    size: u64,
}

struct Section<'a> {
    name: [u8; 8],
    flags: u32,
    addr: u64,
    bytes: &'a [u8],
}

/// The tables the loader finds the imports by, and the eight bytes of each it fills.
#[derive(Debug, Default)]
struct Imports {
    bytes: File,
    descriptors: Directory,
    slots: Directory,
}

impl Imports {
    /// The tables of the object's imports, for the address `addr`, a multiple of 8.
    fn new(object: &Object, addr: u64) -> Self {
        let count = u64::from(object.imports.len());
        if count == 0 {
            return Self::default();
        }
        // The slots and the entries that name them, each ended by a zero, the descriptor of
        // the one library and a zero one, the library's name, then the imports'.
        let table_len = SLOT_LEN * (count + 1);
        let slots = Directory {
            addr,
            size: table_len,
        };
        let entries_addr = addr + table_len;
        let descriptors = Directory {
            addr: entries_addr + table_len,
            size: 2 * IMPORT_DESCRIPTOR_LEN,
        };
        let library_addr = descriptors.addr + descriptors.size;
        let names_addr = (library_addr + len(LIBRARY)).next_multiple_of(2);

        // Each import is a guess of its place in the library, here none, and its name, at an
        // even address.
        let mut names = File::default();
        let mut entries = File::default();
        for import in &object.imports {
            entries.u64(names_addr + names.len());
            names.u16(0);
            names.bytes(object.text(&import.name).as_bytes());
            names.u8(0);
            names.pad_to(names.len().next_multiple_of(2));
        }
        entries.u64(0);

        // A slot holds what names it until the loader fills it.
        let mut bytes = File::default();
        bytes.bytes(&entries.bytes);
        bytes.bytes(&entries.bytes);
        bytes.u32(u32_of(entries_addr));
        // Not bound to a version of the library, and no import of it is forwarded.
        bytes.u64(0);
        bytes.u32(u32_of(library_addr));
        bytes.u32(u32_of(slots.addr));
        bytes.pad_to(library_addr - addr);
        bytes.bytes(LIBRARY);
        bytes.pad_to(names_addr - addr);
        bytes.bytes(&names.bytes);
        Self {
            bytes,
            descriptors,
            slots,
        }
    }
}

/// The table of where the image holds an address, `places` in their order: a block a page that has
/// any, of the page, how long the block is, and two bytes a place in it.
fn relocation_table(places: impl Iterator<Item = u64>) -> Vec<u8> {
    let mut file = File::default();
    let mut places = places.peekable();
    while let Some(&first) = places.peek() {
        let page = first - first % RELOCATION_PAGE;
        let start = file.bytes.len();
        file.u32(u32_of(page));
        file.u32(0);
        while let Some(place) = places.next_if(|&place| place < page + RELOCATION_PAGE) {
            let inside = u16::try_from(place - page).expect("a place inside a page");
            file.u16(RELOCATION_DIR64 | inside);
        }
        // To a multiple of 4, by an entry that is of nothing.
        file.pad_to(file.len().next_multiple_of(4));
        let size = u32_of(len(&file.bytes[start..]));
        file.bytes[start + 4..start + 8].copy_from_slice(&size.to_le_bytes());
    }
    file.bytes
}

/// An address or an offset, which [`link`] holds to 2 GiB.
fn u32_of(value: u64) -> u32 {
    u32::try_from(value).expect("an image is 2 GiB at most")
}

const fn next_section(end: u64) -> u64 {
    end.next_multiple_of(SECTION_ALIGN as u64)
}

const fn next_sector(end: u64) -> u64 {
    end.next_multiple_of(FILE_ALIGN as u64)
}

/// Every address here is a distance from the image's first byte, as the format states them.
pub(crate) fn link(object: &Object) -> Result<Vec<u8>, LinkError> {
    let mut data = object.lay_out_data();
    let text_addr = u64::from(SECTION_ALIGN);
    let read_only_addr = next_section(text_addr + len(&object.code));
    let addresses_addr =
        (read_only_addr + len(&data.read_only.bytes)).next_multiple_of(data.addresses.align.max(1));
    let imports_addr = (addresses_addr + len(&data.addresses.bytes)).next_multiple_of(SLOT_LEN);
    // The names an import table holds are found by 31 bits, so before one is written the
    // object is held to a size that keeps it in them: a function's name is there but once.
    let import_len = |name: u32| 2 * SLOT_LEN + u64::from(name) + 4;
    let imports_len_max: u64 = object
        .imports
        .iter()
        .map(|import| import_len(import.name.end - import.name.start))
        .sum();
    let pdata_len = RUNTIME_FUNCTION_LEN * u64::from(object.functions.len());
    // An address is in a block of its own at the most.
    let relocations_len_max = 12 * u64::from(index::from_usize(data.address_places.len()));
    let rest = imports_len_max + len(&data.writable.bytes) + pdata_len + relocations_len_max;
    // Five sections' ends, and the tables' fixed part, are less than a page each.
    if imports_addr + rest + 6 * u64::from(SECTION_ALIGN) > IMAGE_SIZE_MAX {
        return Err(LinkError::TooLarge);
    }
    let imports = Imports::new(object, imports_addr);
    let unwind_addr = (imports_addr + imports.bytes.len()).next_multiple_of(4);
    let writable_addr = next_section(unwind_addr + len(&UNWIND));
    let pdata_addr = next_section(writable_addr + len(&data.writable.bytes));

    let places = data.address_places.iter().map(|at| addresses_addr + at);
    let relocations = relocation_table(places);
    let relocations_addr = next_section(pdata_addr + pdata_len);

    let data_addr = |kind: DatumKind| match kind {
        DatumKind::ReadOnly => read_only_addr,
        DatumKind::Addresses => addresses_addr,
        DatumKind::Writable => writable_addr,
    };
    object.patch_data(&mut data, BASE + text_addr, |kind| BASE + data_addr(kind))?;
    let datum =
        |id: DatumId| data_addr(object.datums[id].kind) + data.offsets[index::to_usize(id.index())];
    let import = |id: ImportId| imports.slots.addr + SLOT_LEN * u64::from(id.index());
    let code = object.patched_code(text_addr, datum, import)?;

    let mut read_only = File::default();
    read_only.bytes(&data.read_only.bytes);
    read_only.pad_to(addresses_addr - read_only_addr);
    read_only.bytes(&data.addresses.bytes);
    read_only.pad_to(imports_addr - read_only_addr);
    read_only.bytes(&imports.bytes.bytes);
    read_only.pad_to(unwind_addr - read_only_addr);
    read_only.bytes(&UNWIND);

    let mut pdata = File::default();
    let mut symbols = File::default();
    // The names, after how many bytes they take, these four among them.
    let mut names = File::default();
    for function in &object.functions {
        let bytes = index::to_usize(function.code.start)..index::to_usize(function.code.end);
        assert!(
            code[bytes].starts_with(&PROLOGUE),
            "a function starts as its unwind record states"
        );
        pdata.u32(u32_of(text_addr) + function.code.start);
        pdata.u32(u32_of(text_addr) + function.code.end);
        pdata.u32(u32_of(unwind_addr));
        // A name of any length is where it is among the names, after four bytes of zeros.
        symbols.u32(0);
        symbols.u32(4 + u32_of(names.len()));
        symbols.u32(function.code.start);
        // The first section, `.text`.
        symbols.u16(1);
        symbols.u16(SYMBOL_TYPE);
        symbols.u8(IMAGE_SYM_CLASS_EXTERNAL);
        symbols.u8(0);
        names.str(object.text(&function.name));
    }

    let sections = [
        Section {
            name: *b".text\0\0\0",
            flags: CODE,
            addr: text_addr,
            bytes: &code,
        },
        Section {
            name: *b".rdata\0\0",
            flags: INITIALIZED_DATA | READ,
            addr: read_only_addr,
            bytes: &read_only.bytes,
        },
        Section {
            name: *b".data\0\0\0",
            flags: INITIALIZED_DATA | READ | WRITE,
            addr: writable_addr,
            bytes: &data.writable.bytes,
        },
        Section {
            name: *b".pdata\0\0",
            flags: INITIALIZED_DATA | READ,
            addr: pdata_addr,
            bytes: &pdata.bytes,
        },
        Section {
            name: *b".reloc\0\0",
            flags: INITIALIZED_DATA | READ | DISCARDABLE,
            addr: relocations_addr,
            bytes: &relocations,
        },
    ];
    // The loader refuses a section of no bytes.
    let sections: Vec<_> = sections
        .into_iter()
        .filter(|section| !section.bytes.is_empty())
        .collect();
    let last = sections.last().expect("the code is a section");
    let image_end = next_section(last.addr + len(last.bytes));
    let mut directories = [Directory::default(); DIRECTORY_COUNT as usize];
    directories[IMPORT_DIRECTORY] = imports.descriptors;
    directories[IMPORT_ADDRESS_DIRECTORY] = imports.slots;
    directories[EXCEPTION_DIRECTORY] = Directory {
        addr: pdata_addr,
        size: pdata.len(),
    };
    if !relocations.is_empty() {
        directories[RELOCATION_DIRECTORY] = Directory {
            addr: relocations_addr,
            size: len(&relocations),
        };
    }
    let section_count = u16::try_from(sections.len()).expect("five sections at most");
    let headers_len = DOS_HEADER_LEN
        + COFF_HEADER_LEN
        + u32::from(OPTIONAL_HEADER_LEN)
        + SECTION_HEADER_LEN * u32::from(section_count);
    let headers_size = next_sector(u64::from(headers_len));
    let raw_size = |section: &Section<'_>| next_sector(len(section.bytes));
    let data_size: u64 = sections[1..].iter().map(raw_size).sum();
    let symbols_offset = headers_size + raw_size(&sections[0]) + data_size;

    let mut file = File::default();
    file.bytes(b"MZ");
    file.pad_to(u64::from(DOS_HEADER_LEN) - 4);
    file.u32(DOS_HEADER_LEN);

    file.bytes(b"PE\0\0");
    file.u16(IMAGE_FILE_MACHINE_AMD64);
    file.u16(section_count);
    // No time, so two builds of one program are one file.
    file.u32(0);
    file.u32(u32_of(symbols_offset));
    file.u32(object.functions.len());
    file.u16(OPTIONAL_HEADER_LEN);
    file.u16(FILE_FLAGS);

    let entry = object.functions.iter().next();
    let entry = entry.expect("a program starts at a function");
    file.u16(PE32_PLUS);
    // No version of the linker.
    file.u16(0);
    file.u32(u32_of(raw_size(&sections[0])));
    file.u32(u32_of(data_size));
    // Nothing is zeros alone.
    file.u32(0);
    file.u32(u32_of(text_addr) + entry.code.start);
    file.u32(u32_of(text_addr));
    file.u64(BASE);
    file.u32(SECTION_ALIGN);
    file.u32(FILE_ALIGN);
    // The system's version, the image's own, and the subsystem's, each with a minor one.
    file.u32(u32::from(WINDOWS_VERSION));
    file.u32(0);
    file.u32(u32::from(WINDOWS_VERSION));
    file.u32(0);
    file.u32(u32_of(image_end));
    file.u32(u32_of(headers_size));
    // A checksum, which the loader reads of a driver alone.
    file.u32(0);
    file.u16(IMAGE_SUBSYSTEM_WINDOWS_CUI);
    file.u16(DLL_FLAGS);
    file.u64(STACK_RESERVE);
    file.u64(STACK_COMMIT);
    file.u64(HEAP_RESERVE);
    file.u64(HEAP_COMMIT);
    file.u32(0);
    file.u32(u32::from(DIRECTORY_COUNT));
    for directory in directories {
        file.u32(u32_of(directory.addr));
        file.u32(u32_of(directory.size));
    }

    let mut offset = headers_size;
    for section in &sections {
        file.bytes(&section.name);
        file.u32(u32_of(len(section.bytes)));
        file.u32(u32_of(section.addr));
        file.u32(u32_of(raw_size(section)));
        file.u32(u32_of(offset));
        // No relocations and no line numbers, and none of either.
        file.pad_to(file.len() + 12);
        file.u32(section.flags);
        offset += raw_size(section);
    }
    debug_assert_eq!(file.len(), u64::from(headers_len));
    file.pad_to(headers_size);
    for section in &sections {
        file.bytes(section.bytes);
        file.pad_to(next_sector(file.len()));
    }
    debug_assert_eq!(file.len(), symbols_offset);
    file.bytes(&symbols.bytes);
    file.u32(4 + u32_of(names.len()));
    file.bytes(&names.bytes);
    Ok(file.bytes)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::file::le;
    use crate::relocation::{DataRelocation, DataTarget, Relocation, RelocationKind, SymbolRef};
    use target::{Arch, Os, Target};

    const WINDOWS: Target = Target {
        arch: Arch::X86_64,
        os: Os::Windows,
    };

    /// [`PROLOGUE`], `call qword ptr [rip]`, `lea rax, [rip]`, then `int3`.
    const CODE_BYTES: [u8; 18] = [
        0x55, 0x48, 0x89, 0xe5, 0xff, 0x15, 0, 0, 0, 0, 0x48, 0x8d, 0x05, 0, 0, 0, 0, 0xcc,
    ];

    fn relocation(offset: u32, target: SymbolRef) -> Relocation {
        Relocation {
            offset,
            kind: RelocationKind::Rel32,
            target,
            addend: 0,
        }
    }

    #[test]
    fn every_part_of_a_small_image() {
        let mut object = Object::default();
        let start = object.add_function("start", &CODE_BYTES);
        object.add_function("f", &PROLOGUE);
        let exit = object.add_import("ExitProcess");
        let write = object.add_import("WriteFile");
        object.add_datum(b"abc", 1, DatumKind::ReadOnly);
        let table = object.add_datum(&[0; 4], 4, DatumKind::ReadOnly);
        let counter = object.add_datum(&[7; 8], 8, DatumKind::Writable);
        object.add_relocation(relocation(6, SymbolRef::Import(write)));
        object.add_relocation(relocation(13, SymbolRef::Datum(counter)));
        object.add_data_relocation(DataRelocation {
            datum: table,
            offset: 0,
            target: DataTarget::Distance(start),
        });
        let _ = exit;
        let file = object.link(WINDOWS).unwrap();

        // 64 + 24 + 240 + 4 * 40 = 488 bytes of headers, which take one sector. In memory the
        // sections are 16 KiB apart: the code at 0x4000, `.rdata` at 0x8000, `.data` at
        // 0xc000 and `.pdata` at 0x1_0000; in the file each is a sector, from 0x200 to 0xa00.
        assert_eq!(file[..2], *b"MZ");
        assert_eq!(file[2..60], [0; 58]);
        let header = le(&[
            (64, 4),
            (0x4550, 4),
            (0x8664, 2),
            (4, 2),
            (0, 4),
            (0xa00, 4),
            (2, 4),
            (240, 2),
            (0x22, 2),
        ]);
        assert_eq!(file[60..88], header);
        let optional = le(&[
            (0x20b, 2),
            (0, 2),
            (0x200, 4),
            (0x600, 4),
            (0, 4),
            (0x4000, 4),
            (0x4000, 4),
            (0x1_4000_0000, 8),
            (0x4000, 4),
            (0x200, 4),
            (6, 4),
            (0, 4),
            (6, 4),
            (0, 4),
            (0x1_4000, 4),
            (0x200, 4),
            (0, 4),
            (3, 2),
            (0x8160, 2),
            (0x80_0000, 8),
            (0x1000, 8),
            (0x10_0000, 8),
            (0x1000, 8),
            (0, 4),
            (16, 4),
        ]);
        assert_eq!(file[88..200], optional);
        // The seven bytes of data end at 0x8008, a table of three slots is 24 bytes, so the
        // slots are at 0x8008, their entries at 0x8020 and the descriptors at 0x8038.
        let directories = le(&[
            (0, 8),
            (0x8038, 4),
            (40, 4),
            (0, 8),
            (0x1_0000, 4),
            (24, 4),
            (0, 8 * 8),
            (0x8008, 4),
            (24, 4),
            (0, 3 * 8),
        ]);
        assert_eq!(file[200..328], directories);
        // The library's name is at 0x8060, 13 bytes, and the first import at 0x806e: two of
        // zeros, 11 of its name and an end, 14 to 0x807c. The second is 12, to 0x8088, where
        // the unwind record's 8 bytes end the section.
        let section = |name: &[u8; 8], size, addr, offset, flags| {
            let mut bytes = Vec::from(name);
            let fields = [
                (size, 4),
                (addr, 4),
                (0x200, 4),
                (offset, 4),
                (0, 12),
                (flags, 4),
            ];
            bytes.extend_from_slice(&le(&fields));
            bytes
        };
        let sections = [
            section(b".text\0\0\0", 22, 0x4000, 0x200, 0x6000_0020),
            section(b".rdata\0\0", 0x90, 0x8000, 0x400, 0x4000_0040),
            section(b".data\0\0\0", 8, 0xc000, 0x600, 0xc000_0040),
            section(b".pdata\0\0", 24, 0x1_0000, 0x800, 0x4000_0040),
        ]
        .concat();
        assert_eq!(file[328..488], sections);
        assert_eq!(file[488..512], [0; 24]);

        // The call ends at 0x400a and its slot is the second, 0x8010; the `lea` ends at
        // 0x4011 and the counter is at 0xc000.
        let mut code = Vec::from(CODE_BYTES);
        code[6..10].copy_from_slice(&0x4006_u32.to_le_bytes());
        code[13..17].copy_from_slice(&0x7fef_u32.to_le_bytes());
        code.extend_from_slice(&PROLOGUE);
        assert_eq!(file[0x200..0x216], code);
        assert_eq!(file[0x216..0x400], [0; 0x1ea]);

        // The word is at 0x8004, 0x4004 past the function.
        let mut read_only = Vec::from(b"abc\0");
        read_only.extend_from_slice(&(-0x4004_i32).to_le_bytes());
        read_only.extend_from_slice(&le(&[
            (0x806e, 8),
            (0x807c, 8),
            (0, 8),
            (0x806e, 8),
            (0x807c, 8),
            (0, 8),
            (0x8020, 4),
            (0, 8),
            (0x8060, 4),
            (0x8008, 4),
            (0, 20),
        ]));
        read_only.extend_from_slice(b"kernel32.dll\0\0\0\0ExitProcess\0\0\0WriteFile\0");
        read_only.extend_from_slice(&[1, 4, 2, 5, 4, 3, 1, 0x50]);
        assert_eq!(file[0x400..0x490], read_only);
        assert_eq!(file[0x600..0x608], [7; 8]);
        let pdata = le(&[
            (0x4000, 4),
            (0x4012, 4),
            (0x8088, 4),
            (0x4012, 4),
            (0x4016, 4),
            (0x8088, 4),
        ]);
        assert_eq!(file[0x800..0x818], pdata);

        // A symbol is 18 bytes, and the names are after their length, 4 + 6 + 2.
        let symbols = le(&[
            (0, 4),
            (4, 4),
            (0, 4),
            (1, 2),
            (0x20, 2),
            (2, 1),
            (0, 1),
            (0, 4),
            (10, 4),
            (18, 4),
            (1, 2),
            (0x20, 2),
            (2, 1),
            (0, 1),
            (12, 4),
        ]);
        assert_eq!(file[0xa00..0xa28], symbols);
        assert_eq!(file[0xa28..], *b"start\0f\0");
    }

    #[test]
    fn an_address_in_data_is_listed_in_the_block_of_its_page() {
        let mut object = Object::default();
        object.add_function("start", &PROLOGUE);
        let text = object.add_datum(b"abc", 1, DatumKind::ReadOnly);
        let table = object.add_datum(&[0; 0x1008], 8, DatumKind::Addresses);
        for (at, datum, offset) in [(0x1000, table, 0), (0, text, 1), (8, table, 16)] {
            object.add_data_relocation(DataRelocation {
                datum: table,
                offset: at,
                target: DataTarget::Address { datum, offset },
            });
        }
        let file = object.link(WINDOWS).unwrap();
        // `.rdata` is at 0x8000 in memory and 0x400 in the file: the text, the table at 0x8008,
        // to 0x9010, and the unwind record. An address is for the image at 0x1_4000_0000.
        assert_eq!(file[0x400..0x408], *b"abc\0\0\0\0\0");
        let start = le(&[(0x1_4000_8001, 8), (0x1_4000_8018, 8)]);
        assert_eq!(file[0x408..0x418], start);
        assert_eq!(file[0x1408..0x1410], le(&[(0x1_4000_8008, 8)]));
        assert_eq!(file[0x1410..0x1418], UNWIND);

        // Its 0x1018 bytes take nine sectors, to 0x1600, and `.pdata` one. The page at 0x8000
        // has two addresses, and the next one, whose block an entry of nothing pads.
        let relocations = le(&[
            (0x8000, 4),
            (12, 4),
            (0xa008, 2),
            (0xa010, 2),
            (0x9000, 4),
            (12, 4),
            (0xa008, 2),
            (0, 2),
        ]);
        assert_eq!(file[0x1800..0x1818], relocations);
        // With no writable data `.pdata` is at 0xc000, and the table at 0x1_0000 ends the image.
        let mut section = Vec::from(*b".reloc\0\0");
        section.extend_from_slice(&le(&[
            (24, 4),
            (0x1_0000, 4),
            (0x200, 4),
            (0x1800, 4),
            (0, 12),
            (0x4200_0040, 4),
        ]));
        assert_eq!(file[328 + 3 * 40..328 + 4 * 40], section);
        assert_eq!(file[144..148], 0x1_4000_u32.to_le_bytes());
        // The sixth directory.
        assert_eq!(file[240..248], le(&[(0x1_0000, 4), (24, 4)]));
    }

    #[test]
    fn what_a_program_has_none_of_is_left_out() {
        let mut object = Object::default();
        object.add_function("start", &PROLOGUE);
        let file = object.link(WINDOWS).unwrap();
        // `.text`, `.rdata` with the unwind record alone, and `.pdata`.
        assert_eq!(file[70..72], 3_u16.to_le_bytes());
        let names: Vec<_> = (0..3).map(|nth| &file[328 + 40 * nth..][..8]).collect();
        assert_eq!(names, [b".text\0\0\0", b".rdata\0\0", b".pdata\0\0"]);
        assert_eq!(file[0x400..0x408], UNWIND);
        // No address, and no imports, neither their descriptors nor their slots.
        assert_eq!(file[240..248], [0; 8]);
        assert_eq!(file[208..216], [0; 8]);
        assert_eq!(file[296..304], [0; 8]);
    }

    #[test]
    #[should_panic(expected = "a function starts as its unwind record states")]
    fn a_function_starts_with_the_prologue() {
        let mut object = Object::default();
        object.add_function("start", &[0xc3]);
        drop(object.link(WINDOWS));
    }
}
