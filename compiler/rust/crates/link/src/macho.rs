//! A Mach-O executable for aarch64 macOS, which the system's loader, `dyld`, starts: the
//! kernel there runs no static executable, and `dyld` none that does not load the system's
//! library, `libSystem`.
//!
//! The file is its segments, each a run of whole pages at the same place in the file and in
//! memory: `__TEXT`, the header, the commands, the code and the read-only data; `__DATA_CONST`,
//! the eight bytes of each import and the read-only data that holds addresses, which the loader
//! fills and then maps read-only; `__DATA`, the writable data; and `__LINKEDIT`, what the loader
//! and tools read. A segment with nothing in it is left out. The code names every address by its
//! distance, so the loader places the image anywhere and changes nothing in it but that segment.
//! An import is under its C name after an underscore, as the system's library has every C
//! function.
//!
//! The last of `__LINKEDIT` is the signature: the hash of every 4 KiB of the file before it.
//! macOS on arm64 runs no code without one, and one that names no signer, as a linker makes,
//! is enough.
//!
//! The layouts are those of the system's `mach-o/loader.h` and
//! [`mach-o/fixup-chains.h`](https://github.com/apple-oss-distributions/dyld/blob/main/include/mach-o/fixup-chains.h),
//! and the commands are the ones Apple's linker writes for such a program, in its order,
//! less those only a tool reads: where functions start, what in the code is data, the
//! source's version, and the symbols for other images, of which an executable has none.

use alloc::vec::Vec;

use collections::{index, sha256};

use crate::error::LinkError;
use crate::file::{File, len};
use crate::object::{DataLayout, DatumId, DatumKind, Import, ImportId, Object};

/// The page of the loader on arm64, which a segment starts on.
pub(crate) const PAGE_SIZE: u32 = 0x4000;
/// Where the file's first byte is in memory before the loader moves the image: past the
/// 4 GiB no program reaches, `__PAGEZERO`, as Apple's linker places an executable.
const BASE: u64 = 1 << 32;

const HEADER_LEN: u64 = 32;
/// The eight bytes of one import.
const SLOT_LEN: u64 = 8;

const MH_MAGIC_64: u32 = 0xfeed_facf;
const CPU_TYPE_ARM64: u32 = 0x0100_000c;
const MH_EXECUTE: u32 = 2;
/// Nothing is left undefined, the loader is `dyld`, an import names its library, and the
/// image may be placed anywhere.
const MH_FLAGS: u32 = 0x1 | 0x4 | 0x80 | 0x20_0000;

const LC_SEGMENT_64: u32 = 0x19;
const LC_SYMTAB: u32 = 0x2;
const LC_DYSYMTAB: u32 = 0xb;
const LC_LOAD_DYLIB: u32 = 0xc;
const LC_LOAD_DYLINKER: u32 = 0xe;
const LC_UUID: u32 = 0x1b;
const LC_CODE_SIGNATURE: u32 = 0x1d;
const LC_MAIN: u32 = 0x8000_0028;
const LC_BUILD_VERSION: u32 = 0x32;
const LC_DYLD_CHAINED_FIXUPS: u32 = 0x8000_0034;

const VM_PROT_READ: u32 = 1;
const VM_PROT_WRITE: u32 = 2;
const VM_PROT_EXECUTE: u32 = 4;
/// The loader maps the segment read-only once it has filled it.
const SG_READ_ONLY: u32 = 0x10;
/// A section of instructions alone.
const S_TEXT: u32 = 0x8000_0400;
/// A section of addresses the loader fills, each named by an indirect symbol.
const S_NON_LAZY_SYMBOL_POINTERS: u32 = 0x6;

const PLATFORM_MACOS: u32 = 1;
/// macOS 12.0, a byte each for the minor and the patch: the first whose loader reads
/// chained fixups, which Apple's linker writes from that version on. The same stands for the
/// SDK, as the program calls nothing whose behavior a later one changes.
const MACOS_VERSION: u32 = 12 << 16;

const DYLD: &[u8] = b"/usr/lib/dyld";
const LIB_SYSTEM: &[u8] = b"/usr/lib/libSystem.B.dylib";

const UUID_LEN: usize = 16;

/// `dyld_chained_fixups_header`, padded to 8 bytes.
const FIXUPS_HEADER_LEN: u32 = 32;
/// An address the loader fills is 64 bits, and one that needs no import an offset in the
/// image: `DYLD_CHAINED_PTR_64_OFFSET`.
const FIXUP_POINTER_FORMAT: u16 = 6;
/// What the loader fills in a page is a chain: each place holds the distance to the next in units
/// of 4 bytes, at bit 51, and bit 63 says it is an import. One that is not holds how far from the
/// image's start its address is, in the low 36 bits.
const FIXUP_NEXT_BIT: u32 = 51;
const FIXUP_NEXT_UNIT: u64 = 4;
const FIXUP_BIND: u64 = 1 << 63;
/// Where the chain of a page that has none starts: `DYLD_CHAINED_PTR_START_NONE`.
const FIXUP_NO_START: u16 = 0xffff;
/// An import says where its name is among the imports' names in 23 bits.
const FIXUP_NAMES_LEN_MAX: u64 = 1 << 23;

/// What a signature's hashes are of: a run of the file, whatever the loader's page is.
const SIGNATURE_PAGE_BITS: u8 = 12;
/// A hash of a signature is 32 bytes of SHA-256, which the kernel numbers 2.
const HASH_LEN: u8 = 32;
const HASH_SHA256: u8 = 2;
const _: () = assert!(sha256::DIGEST_LEN == 32);
/// The name a signature gives its code, where a linker has none to give: Go's linker signs
/// as this one too.
const SIGNATURE_IDENTIFIER: &[u8] = b"a.out";
/// The three numbers of the signature's list of blobs, the one entry of it, and the
/// `CodeDirectory` before its identifier.
const SIGNATURE_HEAD_LEN: u64 = 12 + 8 + CODE_DIRECTORY_LEN;
const CODE_DIRECTORY_LEN: u64 = 88;
const CSMAGIC_EMBEDDED_SIGNATURE: u32 = 0xfade_0cc0;
const CSMAGIC_CODEDIRECTORY: u32 = 0xfade_0c02;

/// A run of the file. It is at the same offset from [`BASE`] in memory.
#[derive(Debug, Clone, Copy, Default)]
struct Part {
    offset: u64,
    size: u64,
}

/// Where everything of one file is.
#[derive(Debug, Clone, Copy, Default)]
struct Layout {
    text: Part,
    read_only: Part,
    /// The pages of `__TEXT`, which starts at the file's first byte.
    text_segment_size: u64,
    /// `__DATA_CONST`: the eight bytes of each import, then the data that holds addresses.
    data_const: Part,
    slots: Part,
    addresses: Part,
    data: Part,
    /// Then, in `__LINKEDIT`: what the loader fills in, the symbols, which symbol each import
    /// is, the names, and the signature, which ends the file.
    fixups: Part,
    symbols: Part,
    indirect: Part,
    names: Part,
    signature: Part,
}

/// A segment, as its command states it.
#[derive(Debug, Clone, Copy)]
struct Segment {
    name: &'static str,
    addr: u64,
    /// In memory: whole pages.
    size: u64,
    offset: u64,
    file_size: u64,
    /// What it is mapped with, which is the most it may be.
    protection: u32,
    flags: u32,
}

/// A section of a segment, as its header states it.
#[derive(Debug, Clone, Copy)]
struct Section<'a> {
    name: &'a str,
    part: Part,
    /// The power of two it aligns to.
    align_bits: u32,
    flags: u32,
}

/// The symbols of an executable, 16 bytes each, and their names.
#[derive(Debug)]
struct Symbols {
    table: Vec<u8>,
    names: Vec<u8>,
}

/// The load commands, as they are written.
#[derive(Debug, Default)]
struct Commands {
    file: File,
    count: u32,
    /// Where among them the 16 bytes of the image's UUID are.
    uuid_at: usize,
}

impl Segment {
    /// The segment of a part of the file: its pages, loaded as they are.
    fn of(name: &'static str, part: Part, protection: u32, flags: u32) -> Self {
        Self {
            name,
            addr: BASE + part.offset,
            size: part.pages(),
            offset: part.offset,
            file_size: part.pages(),
            protection,
            flags,
        }
    }
}

impl Part {
    const fn end(self) -> u64 {
        self.offset + self.size
    }

    /// The pages the part takes as a segment of its own.
    fn pages(self) -> u64 {
        self.size.next_multiple_of(u64::from(PAGE_SIZE))
    }
}

/// A number the format holds in 32 bits: an offset or a size in a file under 4 GiB, which
/// [`link`] holds every file to.
fn u32_of(value: u64) -> u32 {
    u32::try_from(value).expect("a file under 4 GiB")
}

/// A name in the 16 bytes a segment or a section has for one.
fn name16(file: &mut File, name: &str) {
    assert!(name.len() <= 16, "a segment's name is 16 bytes at most");
    let end = file.len() + 16;
    file.bytes(name.as_bytes());
    file.pad_to(end);
}

impl Commands {
    /// One command: its number, its length, which is a multiple of 8, and what `body` writes.
    fn command(&mut self, command: u32, body: impl FnOnce(&mut File)) {
        let start = self.file.bytes.len();
        self.file.u32(command);
        self.file.u32(0);
        body(&mut self.file);
        self.file.pad_to(self.file.len().next_multiple_of(8));
        let size = u32_of(len(&self.file.bytes[start..]));
        self.file.bytes[start + 4..start + 8].copy_from_slice(&size.to_le_bytes());
        self.count += 1;
    }

    fn segment(&mut self, segment: Segment, sections: &[Section<'_>]) {
        self.command(LC_SEGMENT_64, |file| {
            name16(file, segment.name);
            file.u64(segment.addr);
            file.u64(segment.size);
            file.u64(segment.offset);
            file.u64(segment.file_size);
            file.u32(segment.protection);
            file.u32(segment.protection);
            file.u32(index::from_usize(sections.len()));
            file.u32(segment.flags);
            for section in sections {
                name16(file, section.name);
                name16(file, segment.name);
                file.u64(BASE + section.part.offset);
                file.u64(section.part.size);
                file.u32(u32_of(section.part.offset));
                file.u32(section.align_bits);
                // No relocations: an executable has none.
                file.u32(0);
                file.u32(0);
                file.u32(section.flags);
                // The first indirect symbol of a section of imports is the first there is.
                file.u32(0);
                file.u32(0);
                file.u32(0);
            }
        });
    }

    /// `LC_UUID`: what the system tells one image from another by, in a crash report and in
    /// what a person allowed a program. Zeros here, which [`link`] fills from the file.
    fn uuid(&mut self) {
        self.uuid_at = self.file.bytes.len() + 8;
        self.command(LC_UUID, |file| file.bytes(&[0; UUID_LEN]));
    }

    /// A command that names a run of `__LINKEDIT`.
    fn linkedit(&mut self, command: u32, part: Part) {
        self.command(command, |file| {
            file.u32(u32_of(part.offset));
            file.u32(u32_of(part.size));
        });
    }
}

/// What the loader fills in, as `LC_DYLD_CHAINED_FIXUPS` names it: which pages of which
/// segment hold a chain, and each import's library and name.
/// `filled` is the places the loader fills, from the start of `data_const`, the segment at the
/// position `segment` of `segment_count`.
fn fixups(
    object: &Object,
    segment_count: u32,
    segment: u32,
    data_const: Part,
    filled: &[u64],
) -> Vec<u8> {
    let import_count = object.imports.len();
    let mut file = File::default();
    // The version, where the starts are, then the imports and their names, which are
    // filled in below, the count of imports, each 4 bytes, and names that are not packed.
    file.u32(0);
    file.u32(FIXUPS_HEADER_LEN);
    file.u32(0);
    file.u32(0);
    file.u32(import_count);
    file.u32(1);
    file.u32(0);
    file.pad_to(u64::from(FIXUPS_HEADER_LEN));

    // For each segment, where its chains are told, from here: nowhere for one with none.
    let starts = file.len();
    file.u32(segment_count);
    let of_segments = file.bytes.len();
    file.pad_to((file.len() + 4 * u64::from(segment_count)).next_multiple_of(8));
    if !filled.is_empty() {
        let at = u32_of(file.len() - starts);
        let entry = of_segments + 4 * index::to_usize(segment);
        file.bytes[entry..entry + 4].copy_from_slice(&at.to_le_bytes());
        let page_count = u16::try_from(data_const.pages() / u64::from(PAGE_SIZE));
        let page_count = page_count.expect("`link` holds the segment to fewer pages");
        // This entry's length, the page, how an address is held, where the segment is in
        // the image, nothing for a 32-bit system, and for each page where its first address
        // is.
        file.u32(22 + 2 * u32::from(page_count));
        file.u16(u16::try_from(PAGE_SIZE).expect("16 KiB"));
        file.u16(FIXUP_POINTER_FORMAT);
        file.u64(data_const.offset);
        file.u32(0);
        file.u16(page_count);
        let mut filled = filled.iter().peekable();
        for page in 0..u64::from(page_count) {
            let of_page = |place: &&u64| **place / u64::from(PAGE_SIZE) == page;
            file.u16(
                filled
                    .peek()
                    .copied()
                    .filter(of_page)
                    .map_or(FIXUP_NO_START, |place| {
                        u16::try_from(place % u64::from(PAGE_SIZE)).expect("a page is 16 KiB")
                    }),
            );
            while filled.next_if(|place| of_page(place)).is_some() {}
        }
        file.pad_to(file.len().next_multiple_of(4));
    }

    let imports = u32_of(file.len());
    let mut names = Vec::from([0_u8]);
    for import in &object.imports {
        let name = u32_of(len(&names));
        debug_assert!(u64::from(name) < FIXUP_NAMES_LEN_MAX);
        // The first library loaded, and the name's place among the names.
        file.u32(1 | (name << 9));
        names.push(b'_');
        names.extend_from_slice(object.text(&import.name).as_bytes());
        names.push(0);
    }
    let symbols = u32_of(file.len());
    file.bytes(&names);
    file.pad_to(file.len().next_multiple_of(8));
    file.bytes[8..12].copy_from_slice(&imports.to_le_bytes());
    file.bytes[12..16].copy_from_slice(&symbols.to_le_bytes());
    file.bytes
}

/// The places the loader fills, from the start of `__DATA_CONST`, in order: each import's, then
/// each address of the data that starts at `addresses`, where `places` are from its start.
fn filled_places(import_count: u32, addresses: u64, places: &[u64]) -> Vec<u64> {
    (0..u64::from(import_count))
        .map(|nth| SLOT_LEN * nth)
        .chain(places.iter().map(|place| addresses + place))
        .collect()
}

/// The bytes of `__DATA_CONST` before the loader fills them. An import is named by its position,
/// and an address of `addresses`, which starts at `start`, is told by its distance from the image's
/// first byte. Each holds how far the next of its page is.
fn data_const_bytes(import_count: u32, addresses: &[u8], start: u64, filled: &[u64]) -> Vec<u8> {
    let mut file = File::default();
    for nth in 0..u64::from(import_count) {
        debug_assert!(nth < 1 << 24, "`link` holds the imports to fewer");
        file.u64(FIXUP_BIND | nth);
    }
    file.pad_to(start);
    file.bytes(addresses);
    let page = |place: u64| place / u64::from(PAGE_SIZE);
    for (nth, &place) in filled.iter().enumerate() {
        let next = filled
            .get(nth + 1)
            .filter(|&&next| page(next) == page(place));
        let distance = next.map_or(0, |next| (next - place) / FIXUP_NEXT_UNIT);
        let at = usize::try_from(place).expect("a file a host builds fits its memory");
        let word: &mut [u8; 8] = (&mut file.bytes[at..at + 8])
            .try_into()
            .expect("eight bytes");
        let held = u64::from_le_bytes(*word);
        let held = if held & FIXUP_BIND == 0 {
            held - BASE
        } else {
            held
        };
        *word = (held | (distance << FIXUP_NEXT_BIT)).to_le_bytes();
    }
    file.bytes
}

/// How long the signature of a file is whose signature starts at `offset`.
fn signature_len(offset: u64) -> u64 {
    let hash_count = offset.div_ceil(1 << SIGNATURE_PAGE_BITS);
    SIGNATURE_HEAD_LEN + len(SIGNATURE_IDENTIFIER) + 1 + hash_count * u64::from(HASH_LEN)
}

/// Appends the signature of the file so far, as the kernel's
/// [`cs_blobs.h`](https://github.com/apple-oss-distributions/xnu/blob/main/osfmk/kern/cs_blobs.h)
/// lays one out, every number high byte first: a list of one blob, the `CodeDirectory`, which
/// holds the hash of each 4 KiB of the file. `text_segment_size` is how much of the file is
/// mapped to run.
fn sign(file: &mut File, text_segment_size: u64) {
    let covered = file.bytes.len();
    let code_limit = file.len();
    let size = signature_len(code_limit);
    let hash_offset = CODE_DIRECTORY_LEN + len(SIGNATURE_IDENTIFIER) + 1;

    file.u32_be(CSMAGIC_EMBEDDED_SIGNATURE);
    file.u32_be(u32_of(size));
    file.u32_be(1);
    // The blob of the kind 0, a `CodeDirectory`, starts after this entry.
    file.u32_be(0);
    file.u32_be(u32_of(SIGNATURE_HEAD_LEN - CODE_DIRECTORY_LEN));

    file.u32_be(CSMAGIC_CODEDIRECTORY);
    file.u32_be(u32_of(size - (SIGNATURE_HEAD_LEN - CODE_DIRECTORY_LEN)));
    // The version that has the fields below, and the flags of a signature with no signer
    // that a linker made.
    file.u32_be(0x2_0400);
    file.u32_be(0x2_0002);
    file.u32_be(u32_of(hash_offset));
    file.u32_be(u32_of(CODE_DIRECTORY_LEN));
    // No hash of anything but the file's pages.
    file.u32_be(0);
    file.u32_be(u32_of(code_limit.div_ceil(1 << SIGNATURE_PAGE_BITS)));
    file.u32_be(u32_of(code_limit));
    file.u8(HASH_LEN);
    file.u8(HASH_SHA256);
    file.u8(0);
    file.u8(SIGNATURE_PAGE_BITS);
    file.u32_be(0);
    // No scatter and no team, and the 64-bit limit is for a file past 4 GiB.
    file.u32_be(0);
    file.u32_be(0);
    file.u32_be(0);
    file.u64_be(0);
    // The segment that runs, from the file's start, and that it is a program's own.
    file.u64_be(0);
    file.u64_be(text_segment_size);
    file.u64_be(1);
    file.bytes(SIGNATURE_IDENTIFIER);
    file.u8(0);

    let page_len = 1 << SIGNATURE_PAGE_BITS;
    file.bytes
        .reserve(covered.div_ceil(page_len) * usize::from(HASH_LEN));
    for start in (0..covered).step_by(page_len) {
        let end = covered.min(start + page_len);
        let hash = sha256::digest(&file.bytes[start..end]);
        file.bytes(&hash);
    }
    debug_assert_eq!(file.len(), code_limit + size);
}

impl Symbols {
    /// A symbol a function, for a debugger, then one an import, for the loader. `text` is
    /// where the code is in memory.
    fn new(object: &Object, text: u64) -> Self {
        // A blank and an end first, as Apple's linker starts the names.
        let mut names = Vec::from(*b" \0");
        let mut table = File::default();
        for function in &object.functions {
            table.u32(u32_of(len(&names)));
            // Local, and in the first section, `__text`.
            table.u8(0x0e);
            table.u8(1);
            table.u16(0);
            table.u64(text + u64::from(function.code.start));
            names.extend_from_slice(object.text(&function.name).as_bytes());
            names.push(0);
        }
        for import in &object.imports {
            table.u32(u32_of(len(&names)));
            // Undefined, in no section, and of the first library loaded.
            table.u8(0x01);
            table.u8(0);
            table.u16(1 << 8);
            table.u64(0);
            names.push(b'_');
            names.extend_from_slice(object.text(&import.name).as_bytes());
            names.push(0);
        }
        Self {
            table: table.bytes,
            names,
        }
    }
}

impl Layout {
    /// The load commands of an executable laid out so, in the order Apple's linker writes
    /// them. How long they are does not depend on where anything is.
    fn commands(&self, object: &Object, data: &DataLayout) -> Commands {
        let function_count = object.functions.len();
        let import_count = object.imports.len();
        let mut commands = Commands::default();
        let page_zero = Segment {
            name: "__PAGEZERO",
            addr: 0,
            size: BASE,
            offset: 0,
            file_size: 0,
            protection: 0,
            flags: 0,
        };
        commands.segment(page_zero, &[]);

        let text = Section {
            name: "__text",
            part: self.text,
            align_bits: 2,
            flags: S_TEXT,
        };
        let constants = Section {
            name: "__const",
            part: self.read_only,
            align_bits: data.read_only.align.max(1).trailing_zeros(),
            flags: 0,
        };
        let sections: &[Section<'_>] = if data.read_only.bytes.is_empty() {
            &[text]
        } else {
            &[text, constants]
        };
        let segment = Part {
            offset: 0,
            size: self.text_segment_size,
        };
        let executable = VM_PROT_READ | VM_PROT_EXECUTE;
        commands.segment(Segment::of("__TEXT", segment, executable, 0), sections);

        let writable = VM_PROT_READ | VM_PROT_WRITE;
        if self.data_const.size > 0 {
            let slots = Section {
                name: "__got",
                part: self.slots,
                align_bits: 3,
                flags: S_NON_LAZY_SYMBOL_POINTERS,
            };
            let addresses = Section {
                name: "__const",
                part: self.addresses,
                align_bits: data.addresses.align.max(1).trailing_zeros(),
                flags: 0,
            };
            let sections = [slots, addresses];
            let sections = match (import_count > 0, self.addresses.size > 0) {
                (true, true) => &sections[..],
                (true, false) => &sections[..1],
                (false, _) => &sections[1..],
            };
            let segment = Segment::of("__DATA_CONST", self.data_const, writable, SG_READ_ONLY);
            commands.segment(segment, sections);
        }
        if !data.writable.bytes.is_empty() {
            let section = Section {
                name: "__data",
                part: self.data,
                align_bits: data.writable.align.max(1).trailing_zeros(),
                flags: 0,
            };
            let segment = Segment::of("__DATA", self.data, writable, 0);
            commands.segment(segment, &[section]);
        }
        let linkedit = Part {
            offset: self.fixups.offset,
            size: self.signature.end() - self.fixups.offset,
        };
        // The file ends where the signature does, short of the page's end.
        let segment = Segment {
            file_size: linkedit.size,
            ..Segment::of("__LINKEDIT", linkedit, VM_PROT_READ, 0)
        };
        commands.segment(segment, &[]);

        commands.linkedit(LC_DYLD_CHAINED_FIXUPS, self.fixups);
        commands.command(LC_SYMTAB, |file| {
            file.u32(u32_of(self.symbols.offset));
            file.u32(function_count + import_count);
            file.u32(u32_of(self.names.offset));
            file.u32(u32_of(self.names.size));
        });
        commands.command(LC_DYSYMTAB, |file| {
            // The symbols by kind, each a first and a count: the functions are local, none
            // is defined for another image, and the imports are undefined.
            file.u32(0);
            file.u32(function_count);
            file.u32(function_count);
            file.u32(0);
            file.u32(function_count);
            file.u32(import_count);
            // No table of contents, of modules or of references.
            for _ in 0..6 {
                file.u32(0);
            }
            file.u32(u32_of(self.indirect.offset));
            file.u32(import_count);
            // No relocations.
            for _ in 0..4 {
                file.u32(0);
            }
        });
        commands.command(LC_LOAD_DYLINKER, |file| {
            // The name starts after the command's three numbers.
            file.u32(12);
            file.bytes(DYLD);
            file.u8(0);
        });
        commands.uuid();
        commands.command(LC_BUILD_VERSION, |file| {
            file.u32(PLATFORM_MACOS);
            file.u32(MACOS_VERSION);
            file.u32(MACOS_VERSION);
            // No tool is named.
            file.u32(0);
        });
        commands.command(LC_MAIN, |file| {
            // The first function, and the stack the system gives by itself.
            file.u64(self.text.offset);
            file.u64(0);
        });
        commands.command(LC_LOAD_DYLIB, |file| {
            // The name starts after the command's six numbers; no date and no version of
            // the library is asked for, as Go's linker asks for none.
            file.u32(24);
            file.u32(0);
            file.u32(0);
            file.u32(0);
            file.bytes(LIB_SYSTEM);
            file.u8(0);
        });
        commands.linkedit(LC_CODE_SIGNATURE, self.signature);
        commands
    }
}

pub(crate) fn link(object: &Object) -> Result<Vec<u8>, LinkError> {
    // An import's name is found by 23 bits among the names, each after an underscore and
    // before an end, and the first is at 1. So an import's position fits the 24 bits it
    // has.
    let name_len = |import: &Import| u64::from(import.name.end - import.name.start) + 2;
    let import_names_len = 1 + object.imports.iter().map(name_len).sum::<u64>();
    if import_names_len > FIXUP_NAMES_LEN_MAX {
        return Err(LinkError::TooLarge);
    }
    let page = u64::from(PAGE_SIZE);
    let mut data = object.lay_out_data();
    let import_count = object.imports.len();
    let slots_size = SLOT_LEN * u64::from(import_count);
    let addresses_start = slots_size.next_multiple_of(data.addresses.align.max(1));
    let addresses_size = len(&data.addresses.bytes);
    // With neither an import nor an address there is no segment, and no size.
    let data_const_size = if addresses_size > 0 {
        addresses_start + addresses_size
    } else {
        slots_size
    };
    // The pages of the segment are counted in 16 bits.
    if data_const_size.div_ceil(page) > u64::from(u16::MAX) {
        return Err(LinkError::TooLarge);
    }
    let has_data = !data.writable.bytes.is_empty();
    // `__PAGEZERO`, `__TEXT` and `__LINKEDIT`, and between the last two what there is.
    let segment_count = 3 + u32::from(data_const_size > 0) + u32::from(has_data);
    let data_const_segment = 2;

    // Which sections there are is told by their sizes.
    let sized = |size: u64| Part { offset: 0, size };
    let unplaced = Layout {
        data_const: sized(data_const_size),
        slots: sized(slots_size),
        addresses: sized(addresses_size),
        ..Layout::default()
    };
    let commands_len = unplaced.commands(object, &data).file.len();
    let text = Part {
        // A multiple of 8, so an instruction starts on one of 4.
        offset: HEADER_LEN + commands_len,
        size: len(&object.code),
    };
    let read_only = Part {
        offset: text.end().next_multiple_of(data.read_only.align.max(1)),
        size: len(&data.read_only.bytes),
    };
    let text_segment_size = read_only.end().next_multiple_of(page);
    let data_const = Part {
        offset: text_segment_size,
        size: data_const_size,
    };
    let slots = Part {
        size: slots_size,
        ..data_const
    };
    let addresses = Part {
        offset: data_const.offset + addresses_start,
        size: addresses_size,
    };
    let writable = Part {
        offset: data_const.offset + data_const.pages(),
        size: len(&data.writable.bytes),
    };
    let filled = filled_places(import_count, addresses_start, &data.address_places);
    let fixups_bytes = fixups(
        object,
        segment_count,
        data_const_segment,
        data_const,
        &filled,
    );
    let fixups = Part {
        offset: writable.offset + writable.pages(),
        size: len(&fixups_bytes),
    };
    let symbols_bytes = Symbols::new(object, BASE + text.offset);
    let symbols = Part {
        offset: fixups.end(),
        size: len(&symbols_bytes.table),
    };
    let indirect = Part {
        offset: symbols.end(),
        size: 4 * u64::from(import_count),
    };
    // The names reach to the signature, which starts on a multiple of 16.
    let names_end = (indirect.end() + len(&symbols_bytes.names)).next_multiple_of(16);
    let names = Part {
        offset: indirect.end(),
        size: names_end - indirect.end(),
    };
    let signature = Part {
        offset: names_end,
        size: signature_len(names_end),
    };
    // The format holds an offset in the file in 32 bits.
    if u32::try_from(signature.end()).is_err() {
        return Err(LinkError::TooLarge);
    }
    let layout = Layout {
        text,
        read_only,
        text_segment_size,
        data_const,
        slots,
        addresses,
        data: writable,
        fixups,
        symbols,
        indirect,
        names,
        signature,
    };

    let part_addr = |kind: DatumKind| {
        let part = match kind {
            DatumKind::ReadOnly => read_only,
            DatumKind::Addresses => addresses,
            DatumKind::Writable => writable,
        };
        BASE + part.offset
    };
    object.patch_data(&mut data, BASE + text.offset, part_addr)?;
    let datum = |datum: DatumId| {
        part_addr(object.datums[datum].kind) + data.offsets[index::to_usize(datum.index())]
    };
    let import = |import: ImportId| BASE + slots.offset + SLOT_LEN * u64::from(import.index());
    let code = object.patched_code(BASE + text.offset, datum, import)?;

    let commands = layout.commands(object, &data);
    debug_assert_eq!(commands.file.len(), commands_len);
    let mut file = File::default();
    file.u32(MH_MAGIC_64);
    file.u32(CPU_TYPE_ARM64);
    // Every arm64 processor.
    file.u32(0);
    file.u32(MH_EXECUTE);
    file.u32(commands.count);
    file.u32(u32_of(commands_len));
    file.u32(MH_FLAGS);
    file.u32(0);
    debug_assert_eq!(file.len(), HEADER_LEN);
    let uuid_at = file.bytes.len() + commands.uuid_at;
    file.bytes(&commands.file.bytes);
    debug_assert_eq!(file.len(), text.offset);
    file.bytes(&code);
    file.pad_to(read_only.offset);
    file.bytes(&data.read_only.bytes);
    file.pad_to(data_const.offset);
    if data_const.size > 0 {
        let bytes = &data.addresses.bytes;
        let bytes = data_const_bytes(import_count, bytes, addresses_start, &filled);
        file.bytes(&bytes);
    }
    file.pad_to(writable.offset);
    file.bytes(&data.writable.bytes);
    file.pad_to(fixups.offset);
    file.bytes(&fixups_bytes);
    file.bytes(&symbols_bytes.table);
    // The symbol of each import, in the imports' order: they follow the functions'.
    for nth in 0..import_count {
        file.u32(object.functions.len() + nth);
    }
    file.bytes(&symbols_bytes.names);
    file.pad_to(signature.offset);

    // The UUID is of what the file holds, so two builds of one program are one image: the
    // start of a hash of it, marked as a UUID made of a hash, as LLVM's linker and Go's
    // mark theirs.
    let hash = sha256::digest(&file.bytes);
    let uuid = &mut file.bytes[uuid_at..uuid_at + UUID_LEN];
    uuid.copy_from_slice(&hash[..UUID_LEN]);
    uuid[6] = uuid[6] & 0x0f | 0x30;
    uuid[8] = uuid[8] & 0x3f | 0x80;

    sign(&mut file, text_segment_size);
    debug_assert_eq!(file.len(), signature.end());
    Ok(file.bytes)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::file::le;
    use crate::relocation::{DataRelocation, DataTarget, Relocation, RelocationKind, SymbolRef};
    use alloc::vec;
    use target::{Arch, Os, Target};

    const MACOS: Target = Target {
        arch: Arch::Aarch64,
        os: Os::Macos,
    };
    /// `ret`.
    const RET: [u8; 4] = [0xc0, 0x03, 0x5f, 0xd6];

    /// A name in a field of `width` bytes, zeros after it.
    fn name(text: &str, width: usize) -> Vec<u8> {
        let mut bytes = Vec::from(text.as_bytes());
        assert!(bytes.len() <= width);
        bytes.resize(width, 0);
        bytes
    }

    fn be32(bytes: &[u8], at: usize) -> u32 {
        u32::from_be_bytes(bytes[at..at + 4].try_into().unwrap())
    }

    #[test]
    fn a_datum_holds_the_distance_to_a_function() {
        let mut object = Object::default();
        let f = object.add_function("f", &RET);
        let table = object.add_datum(&[0; 4], 4, DatumKind::ReadOnly);
        object.add_data_relocation(DataRelocation {
            datum: table,
            offset: 0,
            target: DataTarget::Distance(f),
        });
        let file = object.link(MACOS).unwrap();
        // The commands of one function and one datum: the code at 0x2c0, and the datum right
        // after it, at 0x2c4, in the one segment, so 4 bytes back.
        assert_eq!(file[0x2c0..0x2c4], RET);
        assert_eq!(file[0x2c4..0x2c8], (-4_i32).to_le_bytes());
    }

    #[test]
    fn the_commands_of_one_function_and_one_datum() {
        let mut object = Object::default();
        object.add_function("f", &RET);
        object.add_datum(b"abc", 1, DatumKind::ReadOnly);
        let file = object.link(MACOS).unwrap();

        // Twelve commands: three segments of 72 bytes, `__TEXT` with two sections of 80
        // more, and 16 + 24 + 80 + 32 + 24 + 24 + 24 + 56 + 16, in all 672. So the code is at
        // 32 + 672 = 0x2c0 and the datum at 0x2c4, in a `__TEXT` of one page of 16 KiB.
        // `__LINKEDIT` is the next page: 56 bytes of fixups, to 0x4038, one symbol of 16, to
        // 0x4048, and ` \0f\0`, to 0x404c, where 0x4050 is the next multiple of 16. The
        // signature there holds a hash for each of the five 4 KiB the file has begun:
        // 20 + 88 + 6 + 5 * 32 = 274 bytes, to 16738.
        assert_eq!(file.len(), 16738);
        let header = le(&[
            (0xfeed_facf, 4),
            (0x0100_000c, 4),
            (0, 4),
            (2, 4),
            (12, 4),
            (672, 4),
            (0x0020_0085, 4),
            (0, 4),
        ]);
        assert_eq!(file[..32], header);

        let page_zero = [
            le(&[(0x19, 4), (72, 4)]),
            name("__PAGEZERO", 16),
            le(&[(0, 8), (1 << 32, 8), (0, 8), (0, 8), (0, 16)]),
        ];
        assert_eq!(file[32..104], page_zero.concat());
        let text = [
            le(&[(0x19, 4), (232, 4)]),
            name("__TEXT", 16),
            le(&[(1 << 32, 8), (0x4000, 8), (0, 8), (0x4000, 8)]),
            // Read and run, two sections, no flag.
            le(&[(5, 4), (5, 4), (2, 4), (0, 4)]),
            name("__text", 16),
            name("__TEXT", 16),
            le(&[(0x1_0000_02c0, 8), (4, 8), (0x2c0, 4), (2, 4), (0, 8)]),
            le(&[(0x8000_0400, 4), (0, 12)]),
            name("__const", 16),
            name("__TEXT", 16),
            le(&[(0x1_0000_02c4, 8), (3, 8), (0x2c4, 4), (0, 4), (0, 8)]),
            le(&[(0, 4), (0, 12)]),
        ];
        assert_eq!(file[104..336], text.concat());
        let linkedit = [
            le(&[(0x19, 4), (72, 4)]),
            name("__LINKEDIT", 16),
            // A page in memory, and in the file what there is: 16738 - 16384.
            le(&[(0x1_0000_4000, 8), (0x4000, 8), (0x4000, 8), (354, 8)]),
            le(&[(1, 4), (1, 4), (0, 4), (0, 4)]),
        ];
        assert_eq!(file[336..408], linkedit.concat());

        let fixups = le(&[(0x8000_0034, 4), (16, 4), (0x4000, 4), (56, 4)]);
        assert_eq!(file[408..424], fixups);
        let symtab = le(&[(2, 4), (24, 4), (0x4038, 4), (1, 4), (0x4048, 4), (8, 4)]);
        assert_eq!(file[424..448], symtab);
        // One local symbol, no other, and no indirect one.
        let dysymtab = [
            le(&[(0xb, 4), (80, 4)]),
            le(&[(0, 4), (1, 4), (1, 4), (0, 4), (1, 4), (0, 4)]),
            le(&[(0, 24), (0x4048, 4), (0, 4), (0, 16)]),
        ];
        assert_eq!(file[448..528], dysymtab.concat());
        let dylinker = [le(&[(0xe, 4), (32, 4), (12, 4)]), name("/usr/lib/dyld", 20)];
        assert_eq!(file[528..560], dylinker.concat());
        assert_eq!(file[560..568], le(&[(0x1b, 4), (24, 4)]));
        // macOS 12.0 twice, and no tool.
        let build_version = le(&[
            (0x32, 4),
            (24, 4),
            (1, 4),
            (0xc_0000, 4),
            (0xc_0000, 4),
            (0, 4),
        ]);
        assert_eq!(file[584..608], build_version);
        let main = le(&[(0x8000_0028, 4), (24, 4), (0x2c0, 8), (0, 8)]);
        assert_eq!(file[608..632], main);
        let dylib = [
            le(&[(0xc, 4), (56, 4), (24, 4), (0, 12)]),
            name("/usr/lib/libSystem.B.dylib", 32),
        ];
        assert_eq!(file[632..688], dylib.concat());
        let signature = le(&[(0x1d, 4), (16, 4), (0x4050, 4), (274, 4)]);
        assert_eq!(file[688..704], signature);

        assert_eq!(file[0x2c0..0x2c4], RET);
        assert_eq!(file[0x2c4..0x2c7], *b"abc");
        assert!(file[0x2c7..0x4000].iter().all(|&byte| byte == 0));
        // With nothing to fill in, as Apple's linker writes it: the header of 32 bytes, the
        // three segments with no chain, to 0x30, where no import and one empty name are.
        let fixups = [
            le(&[
                (0, 4),
                (0x20, 4),
                (0x30, 4),
                (0x30, 4),
                (0, 4),
                (1, 4),
                (0, 4),
            ]),
            le(&[(0, 4), (3, 4), (0, 12), (0, 8)]),
        ];
        assert_eq!(file[0x4000..0x4038], fixups.concat());
        // The name at 2 in the names, local and in the first section, at its address.
        let symbol = le(&[(2, 4), (0x0e, 1), (1, 1), (0, 2), (0x1_0000_02c0, 8)]);
        assert_eq!(file[0x4038..0x4048], symbol);
        assert_eq!(file[0x4048..0x4050], *b" \0f\0\0\0\0\0");
    }

    #[test]
    fn the_signature_holds_the_hash_of_each_4_kib_before_it() {
        let mut object = Object::default();
        object.add_function("f", &RET);
        object.add_datum(b"abc", 1, DatumKind::ReadOnly);
        let file = object.link(MACOS).unwrap();
        // As in `the_commands_of_one_function_and_one_datum`: it starts at 0x4050.
        let signature = &file[0x4050..];
        assert_eq!(signature.len(), 274);

        // A list of one blob, 20 bytes in: the directory, the rest of the signature.
        let numbers: Vec<u32> = (0..14).map(|nth| be32(signature, 4 * nth)).collect();
        let expected = [
            0xfade_0cc0,
            274,
            1,
            0,
            20,
            0xfade_0c02,
            254,
            // Version 2.4, with no signer and by a linker.
            0x2_0400,
            0x2_0002,
            // The hashes are after the 88 bytes of the directory and `a.out\0`, the name.
            94,
            88,
            0,
            5,
            0x4050,
        ];
        assert_eq!(numbers, expected);
        // 32 bytes of SHA-256 a hash, and a page of 2^12 bytes.
        assert_eq!(signature[56..60], [32, 2, 0, 12]);
        assert!(signature[60..84].iter().all(|&byte| byte == 0));
        // What runs is the file's first 0x4000 bytes, of a program's own executable.
        let runs = [0_u64, 0x4000, 1].map(u64::to_be_bytes);
        assert_eq!(signature[84..108], runs.concat());
        assert_eq!(signature[108..114], *b"a.out\0");
        let hashes: Vec<&[u8]> = signature[114..].chunks(32).collect();
        let pages: Vec<_> = file[..0x4050].chunks(4096).map(sha256::digest).collect();
        assert_eq!(pages.len(), 5);
        assert_eq!(pages[4], sha256::digest(&file[0x4000..0x4050]));
        assert_eq!(hashes, pages);
    }

    #[test]
    fn the_uuid_is_the_hash_of_the_file_before_it_has_one() {
        let mut object = Object::default();
        object.add_function("f", &RET);
        let first = object.link(MACOS).unwrap();
        // Three segments and one section: 80 bytes fewer than with a datum, so the UUID is
        // at 568 - 80.
        let uuid = 488..504;
        assert_eq!(first[uuid.start - 8..uuid.start], le(&[(0x1b, 4), (24, 4)]));

        // The file ends with ` \0f\0` padded to 0x4050, then the signature.
        let mut unmarked = first[..0x4050].to_vec();
        unmarked[uuid.clone()].fill(0);
        let mut expected: [u8; 16] = sha256::digest(&unmarked)[..16].try_into().unwrap();
        // Version 3 in the high half of byte 6, and the variant 0b10 at the top of byte 8.
        expected[6] = expected[6] % 16 + 0x30;
        expected[8] = expected[8] % 64 + 0x80;
        assert_eq!(first[uuid.clone()], expected);

        // Another program is another image.
        let mut other = Object::default();
        other.add_function("g", &RET);
        let second = other.link(MACOS).unwrap();
        assert_ne!(second[uuid.clone()], first[uuid]);
    }

    #[test]
    fn an_import_is_eight_bytes_the_loader_fills() {
        // `adrp x16`, `add x16, x16, #0` for the address of the second import, and the same
        // for the writable datum.
        let address = [0x9000_0010_u32, 0x9100_0210];
        let code: Vec<u8> = [address, address]
            .as_flattened()
            .iter()
            .flat_map(|word| word.to_le_bytes())
            .collect();
        let mut object = Object::default();
        object.add_function("f", &code);
        object.add_import("exit");
        let write = object.add_import("write");
        object.add_datum(&[1, 2, 3], 1, DatumKind::Writable);
        let counter = object.add_datum(&[7], 16, DatumKind::Writable);
        let targets = [SymbolRef::Import(write), SymbolRef::Datum(counter)];
        for (target, at) in targets.into_iter().zip([0, 8]) {
            for (kind, offset) in [RelocationKind::AdrPage21, RelocationKind::AddLo12]
                .into_iter()
                .zip([at, at + 4])
            {
                object.add_relocation(Relocation {
                    offset,
                    kind,
                    target,
                    addend: 0,
                });
            }
        }
        let file = object.link(MACOS).unwrap();

        // Five segments: `__TEXT` with one section, 152 bytes, then `__DATA_CONST` and
        // `__DATA` with one each. 72 + 3 * 152 + 72 + 296 of the other commands are 896, and
        // the header before them 32.
        assert_eq!(file[16..24], le(&[(14, 4), (896, 4)]));
        let data_const = [
            le(&[(0x19, 4), (152, 4)]),
            name("__DATA_CONST", 16),
            le(&[(0x1_0000_4000, 8), (0x4000, 8), (0x4000, 8), (0x4000, 8)]),
            // Read and write, until the loader has filled it: `SG_READ_ONLY`.
            le(&[(3, 4), (3, 4), (1, 4), (0x10, 4)]),
            name("__got", 16),
            name("__DATA_CONST", 16),
            le(&[(0x1_0000_4000, 8), (16, 8), (0x4000, 4), (3, 4), (0, 8)]),
            le(&[(6, 4), (0, 12)]),
        ];
        assert_eq!(file[256..408], data_const.concat());
        let data = [
            le(&[(0x19, 4), (152, 4)]),
            name("__DATA", 16),
            le(&[(0x1_0000_8000, 8), (0x4000, 8), (0x8000, 8), (0x4000, 8)]),
            le(&[(3, 4), (3, 4), (1, 4), (0, 4)]),
            name("__data", 16),
            name("__DATA", 16),
            // The second datum is at 16, and one byte.
            le(&[(0x1_0000_8000, 8), (17, 8), (0x8000, 4), (4, 4), (0, 8)]),
            le(&[(0, 4), (0, 12)]),
        ];
        assert_eq!(file[408..560], data.concat());
        assert_eq!(file[560..568], le(&[(0x19, 4), (72, 4)]));
        assert_eq!(file[568..584], *name("__LINKEDIT", 16));
        assert_eq!(file[584..592], le(&[(0x1_0000_c000, 8)]));

        // The code is at 32 + 896 = 0x3a0. The second import is 4 pages on, at 0x4008 from the
        // page's start, and the datum 8 pages on, at 0x8010.
        let adrp = |pages: u32| 0x9000_0010 | ((pages & 3) << 29) | ((pages >> 2) << 5);
        let add = |low: u32| 0x9100_0210 | (low << 10);
        let words = [adrp(4), add(8), adrp(8), add(0x10)].map(u32::to_le_bytes);
        assert_eq!(file[0x3a0..0x3b0], *words.as_flattened());

        // Each import by its place, marked as one, and the first with the next 8 bytes on:
        // 2 of 4 bytes, at bit 51.
        let slots = le(&[(0x8010_0000_0000_0000, 8), (0x8000_0000_0000_0001, 8)]);
        assert_eq!(file[0x4000..0x4010], slots);
        assert!(file[0x4010..0x8000].iter().all(|&byte| byte == 0));
        assert_eq!(file[0x8000..0x8011], le(&[(0x03_0201, 16), (7, 1)]));

        // Of five segments the third, `__DATA_CONST`, has a chain: told 0x18 on from 0x20,
        // where the segments' starts are, in 24 bytes. It is one page of 16 KiB, at 0x4000 in
        // the image, of 64-bit addresses, and its first is at the page's start. Then the
        // imports, each of the first library and with its name's place at bit 9, and the
        // names, to a multiple of 8. With four segments these are the bytes Apple's linker
        // writes for the two imports.
        let fixups = [
            le(&[
                (0, 4),
                (0x20, 4),
                (0x50, 4),
                (0x58, 4),
                (2, 4),
                (1, 4),
                (0, 8),
            ]),
            le(&[(5, 4), (0, 8), (0x18, 4), (0, 8)]),
            le(&[
                (24, 4),
                (0x4000, 2),
                (6, 2),
                (0x4000, 8),
                (0, 4),
                (1, 2),
                (0, 2),
            ]),
            le(&[(1 | (1 << 9), 4), (1 | (7 << 9), 4)]),
            name("\0_exit\0_write\0", 16),
        ];
        let fixups = fixups.concat();
        assert_eq!(fixups.len(), 0x68);
        assert_eq!(file[0xc000..0xc068], fixups);
        // The function, then the imports: undefined, of the first library.
        let symbols = [
            le(&[(2, 4), (0x0e, 1), (1, 1), (0, 2), (0x1_0000_03a0, 8)]),
            le(&[(4, 4), (0x01, 1), (0, 1), (0x100, 2), (0, 8)]),
            le(&[(10, 4), (0x01, 1), (0, 1), (0x100, 2), (0, 8)]),
        ];
        assert_eq!(file[0xc068..0xc098], symbols.concat());
        // Which symbol each import is, and the names: 17 bytes, to the next multiple of 16.
        assert_eq!(file[0xc098..0xc0a0], le(&[(1, 4), (2, 4)]));
        assert_eq!(file[0xc0a0..0xc0c0], *name(" \0f\0_exit\0_write\0", 32));
        // `LC_SYMTAB` and `LC_DYSYMTAB` say where those are.
        let symtab = le(&[(2, 4), (24, 4), (0xc068, 4), (3, 4), (0xc0a0, 4), (32, 4)]);
        assert_eq!(file[648..672], symtab);
        let dysymtab = [
            le(&[(0xb, 4), (80, 4)]),
            le(&[(0, 4), (1, 4), (1, 4), (0, 4), (1, 4), (2, 4)]),
            le(&[(0, 24), (0xc098, 4), (2, 4), (0, 16)]),
        ];
        assert_eq!(file[672..752], dysymtab.concat());
    }

    fn address(datum: DatumId, at: u32, to: DatumId, offset: u32) -> DataRelocation {
        DataRelocation {
            datum,
            offset: at,
            target: DataTarget::Address { datum: to, offset },
        }
    }

    #[test]
    fn an_address_in_data_is_in_the_chain_of_its_page() {
        let mut object = Object::default();
        object.add_function("f", &RET);
        object.add_import("exit");
        let text = object.add_datum(b"abc", 1, DatumKind::ReadOnly);
        let short = object.add_datum(&[0; 16], 8, DatumKind::Addresses);
        let long = object.add_datum(&vec![0; 0x8000], 8, DatumKind::Addresses);
        object.add_data_relocation(address(long, 0x7ff0, short, 8));
        object.add_data_relocation(address(short, 0, text, 1));
        object.add_data_relocation(address(short, 8, short, 0));
        let file = object.link(MACOS).unwrap();

        // Four segments, `__TEXT` and `__DATA_CONST` with two sections: 72 + 232 + 232 + 72 and
        // 296 of the other commands are 904. So the code is at 0x3a8 and the text at 0x3ac.
        assert_eq!(file[16..24], le(&[(13, 4), (904, 4)]));
        assert_eq!(file[0x3ac..0x3af], *b"abc");
        // The import's 8 bytes, 16 and 0x8000 are 0x8018, three pages from the second on.
        let data_const = [
            le(&[(0x19, 4), (232, 4)]),
            name("__DATA_CONST", 16),
            le(&[(0x1_0000_4000, 8), (0xc000, 8), (0x4000, 8), (0xc000, 8)]),
            le(&[(3, 4), (3, 4), (2, 4), (0x10, 4)]),
            name("__got", 16),
            name("__DATA_CONST", 16),
            le(&[(0x1_0000_4000, 8), (8, 8), (0x4000, 4), (3, 4), (0, 8)]),
            le(&[(6, 4), (0, 12)]),
            name("__const", 16),
            name("__DATA_CONST", 16),
            le(&[(0x1_0000_4008, 8), (0x8010, 8), (0x4008, 4), (3, 4), (0, 8)]),
            le(&[(0, 4), (0, 12)]),
        ];
        assert_eq!(file[336..568], data_const.concat());

        // The import, the text's second byte and the short datum itself, each 8 bytes before the
        // next, 2 of 4 at bit 51, and the last of the page with none.
        let first = le(&[
            (0x8010_0000_0000_0000, 8),
            (0x0010_0000_0000_03ad, 8),
            (0x4008, 8),
        ]);
        assert_eq!(file[0x4000..0x4018], first);
        // 24 + 0x7ff0 is 8 bytes into the third page, and it holds the second word of the short.
        assert_eq!(file[0xc008..0xc010], le(&[(0x4010, 8)]));
        // The third segment's entry is 24 bytes past the segments' starts at 0x20: three pages,
        // whose first places are at 0, nowhere and 8.
        assert_eq!(
            file[0x1_0020..0x1_0038],
            le(&[(4, 4), (0, 8), (0x18, 4), (0, 8)])
        );
        let starts = le(&[
            (28, 4),
            (0x4000, 2),
            (6, 2),
            (0x4000, 8),
            (0, 4),
            (3, 2),
            (0, 2),
            (0xffff, 2),
            (8, 2),
        ]);
        assert_eq!(file[0x1_0038..0x1_0054], starts);
    }

    #[test]
    fn addresses_with_no_import_are_a_segment_with_one_section() {
        let mut object = Object::default();
        object.add_function("f", &RET);
        let datum = object.add_datum(&[0; 8], 8, DatumKind::Addresses);
        object.add_data_relocation(address(datum, 0, datum, 0));
        let file = object.link(MACOS).unwrap();
        // 72 + 152 + 152 + 72 + 296 of commands.
        assert_eq!(file[16..24], le(&[(13, 4), (744, 4)]));
        assert_eq!(file[320..328], le(&[(1, 4), (0x10, 4)]));
        assert_eq!(file[328..344], *name("__const", 16));
        assert_eq!(file[0x4000..0x4008], le(&[(0x4000, 8)]));
    }

    #[test]
    fn the_names_of_the_imports_are_found_by_23_bits() {
        // The names start with an empty one, and each is after an underscore and before
        // an end: with one of two bytes, 2^23 - 7 more fill what 23 bits find.
        let link = |len: usize| {
            let mut object = Object::default();
            object.add_function("f", &RET);
            object.add_import("ab");
            object.add_import(&"c".repeat(len));
            object.link(MACOS)
        };
        let at_bound = link((1 << 23) - 7).unwrap();
        // The imports are the second page's, so the names are in the third: the second
        // import of the two at 0x50 there has its name at 5, after `\0_ab\0`.
        let import = le(&[(1 | (5 << 9), 4)]);
        assert_eq!(at_bound[0x8054..0x8058], import);
        assert_eq!(link((1 << 23) - 6).err(), Some(LinkError::TooLarge));
    }

    #[test]
    fn the_imports_past_a_page_start_a_chain_of_their_own() {
        // 2048 of 8 bytes fill a page of 16 KiB.
        let filled = filled_places(2049, 8 * 2049, &[]);
        let bytes = data_const_bytes(2049, &[], 8 * 2049, &filled);
        let slot = |nth: usize| u64::from_le_bytes(bytes[8 * nth..][..8].try_into().unwrap());
        assert_eq!(bytes.len(), 8 * 2049);
        assert_eq!(slot(2046), (1 << 63) + (2 << 51) + 2046);
        assert_eq!(slot(2047), (1 << 63) + 2047);
        assert_eq!(slot(2048), (1 << 63) + 2048);
    }
}
