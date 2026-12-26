use std::str;

use crate::byte_reader::ByteReader;
use crate::sha256::DIGEST_LEN;

/// An executable of any of the formats the compiler writes, or the debug file of one, by its sections: read
/// apart from what wrote it, so a test holds the bytes to the format and not to the writer.
#[derive(Debug)]
pub struct Executable {
    sections: Vec<Section>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Section {
    /// Without what its format starts a name with: `text`, `debug_line`.
    pub name: String,
    /// Where it is in memory: zero for one that is not loaded.
    pub addr: u64,
    /// How many bytes it has in memory.
    pub size: u64,
    /// None in a debug file, for a section of its executable.
    pub bytes: Vec<u8>,
}

/// A program header of an ELF file, but for its alignment.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Segment {
    pub kind: u32,
    pub flags: u32,
    pub offset: u64,
    pub addr: u64,
    pub file_size: u64,
    pub memory_size: u64,
}

/// What an executable asks of the system that starts it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Stated {
    Elf {
        is_stack_executable: bool,
    },
    MachO {
        /// The oldest macOS that runs it, a byte each for the last two of its numbers.
        system_min: u32,
    },
    Pe {
        /// How large the stack of its first thread may grow.
        stack_reserve_bytes: u64,
    },
}

/// What a Mach-O file says of its own bytes, by which a Mac refuses one that is changed.
#[derive(Debug)]
pub struct Signature {
    /// Where it starts, and what is signed ends.
    pub start: usize,
    pub page_len: usize,
    /// The hash of each page.
    pub hashes: Vec<[u8; DIGEST_LEN]>,
}

impl Executable {
    /// The program headers of an ELF file, in their order.
    pub fn segments(file: &[u8]) -> Vec<Segment> {
        let offset = ByteReader::at(file, 32).u64();
        let mut lens = ByteReader::at(file, 54);
        let (len, count) = (u64::from(lens.u16()), u64::from(lens.u16()));
        let segment = |nth: u64| {
            let mut header = ByteReader::at(file, offset + nth * len);
            let (kind, flags) = (header.u32(), header.u32());
            let (offset, addr) = (header.u64(), header.u64());
            header.skip(8);
            Segment {
                kind,
                flags,
                offset,
                addr,
                file_size: header.u64(),
                memory_size: header.u64(),
            }
        };
        (0..count).map(segment).collect()
    }

    /// The sections of an ELF, a Mach-O or a PE file, a panic for what is none of them.
    pub fn read(file: &[u8]) -> Self {
        let sections = match file {
            [0x7f, b'E', b'L', b'F', ..] => Self::elf(file),
            [0xcf, 0xfa, 0xed, 0xfe, ..] => Self::macho(file),
            [b'M', b'Z', ..] => return Self::pe(file),
            _ => panic!("no format an executable has"),
        };
        Self { sections }
    }

    pub fn stated(file: &[u8]) -> Stated {
        const PT_GNU_STACK: u32 = 0x6474_e551;
        const PF_X: u32 = 1;
        const LC_BUILD_VERSION: u32 = 0x32;
        const PLATFORM_MACOS: u32 = 1;
        match file {
            [0x7f, b'E', b'L', b'F', ..] => {
                let segments = Self::segments(file);
                let stack = segments.iter().find(|segment| segment.kind == PT_GNU_STACK);
                // Linux has a stack executable where the file says nothing of it.
                Stated::Elf {
                    is_stack_executable: stack.is_none_or(|stack| stack.flags & PF_X != 0),
                }
            }
            [b'M', b'Z', ..] => {
                let optional = u64::from(ByteReader::at(file, 60).u32()) + 24;
                let stack_reserve_bytes = ByteReader::at(file, optional + 72).u64();
                Stated::Pe {
                    stack_reserve_bytes,
                }
            }
            _ => {
                let mut command = Self::load_command(file, LC_BUILD_VERSION);
                assert_eq!(command.u32(), PLATFORM_MACOS);
                let system_min = command.u32();
                Stated::MachO { system_min }
            }
        }
    }

    /// The one load command of its kind of a Mach-O file, from behind its kind and its length.
    fn load_command(file: &[u8], kind: u32) -> ByteReader<'_> {
        let mut at = 32;
        for _ in 0..ByteReader::at(file, 16).u32() {
            let mut command = ByteReader::at(file, at);
            let found = command.u32();
            let len = u64::from(command.u32());
            if found == kind {
                return command;
            }
            at += len;
        }
        panic!("the file has no load command {kind:#x}");
    }

    /// The id an ELF or a Mach-O file shares with its debug file.
    pub fn id(file: &[u8]) -> [u8; 16] {
        const LC_UUID: u32 = 0x1b;
        if file[0] == 0x7f {
            let read = Self::read(file);
            let note = read.section("note.gnu.build-id").unwrap();
            // The lengths of the owner's name and of the id, and its kind.
            let head = b"\x04\0\0\0\x10\0\0\0\x03\0\0\0GNU\0";
            return note.bytes.strip_prefix(head).unwrap().try_into().unwrap();
        }
        Self::load_command(file, LC_UUID)
            .bytes(16)
            .try_into()
            .unwrap()
    }

    /// The id a PE file shares with its PDB, how often that was written, and the PDB's name.
    pub fn pdb_record(file: &[u8]) -> ([u8; 16], u32, String) {
        let optional = u64::from(ByteReader::at(file, 60).u32()) + 24;
        let mut directory = ByteReader::at(file, optional + 112 + 6 * 8);
        let addr = u64::from(directory.u32());
        assert_eq!(directory.u32(), 28, "one entry");
        let base = ByteReader::at(file, optional + 24).u64();
        let executable = Self::read(file);
        let loaded = executable.at(base + addr);
        let mut entry = ByteReader::at(loaded, 12);
        // The kind of the record, how long it is, and where, in memory and in the file.
        assert_eq!(entry.u32(), 2);
        let record_len = u64::from(entry.u32());
        assert_eq!(u64::from(entry.u32()), addr + 28);
        let record = ByteReader::at(file, u64::from(entry.u32())).bytes(record_len);
        assert!(loaded[28..].starts_with(record));
        let mut record = ByteReader::at(record, 0);
        assert_eq!(record.bytes(4), b"RSDS");
        let id = record.bytes(16).try_into().unwrap();
        let read = (id, record.u32(), String::from(record.text()));
        assert!(record.is_empty());
        read
    }

    /// The places of an image that how far it was moved is added to, by their addresses, each with the
    /// address it holds. `None` for an ELF file of a bootstrap, which is not moved.
    pub fn addresses(file: &[u8]) -> Option<Vec<(u64, u64)>> {
        match file {
            [0x7f, b'E', b'L', b'F', ..] => {
                let is_moved = ByteReader::at(file, 16).u16() == 3;
                is_moved.then(|| Self::elf_addresses(file))
            }
            [b'M', b'Z', ..] => Some(Self::pe_addresses(file)),
            _ => Some(Self::macho_addresses(file)),
        }
    }

    /// The libraries a PE file loads, each with the functions it takes of it: the name of one, and the
    /// address of the eight bytes the loader fills with where that is.
    pub fn pe_imports(file: &[u8]) -> Vec<(String, Vec<(String, u64)>)> {
        let optional = u64::from(ByteReader::at(file, 60).u32()) + 24;
        let base = ByteReader::at(file, optional + 24).u64();
        let directory = |nth: u64| {
            let mut directory = ByteReader::at(file, optional + 112 + nth * 8);
            (u64::from(directory.u32()), u64::from(directory.u32()))
        };
        let (addr, len) = directory(1);
        // Where every slot is, for the loader to write to.
        let (slots, slots_len) = directory(12);
        let executable = Self::read(file);
        let mut descriptors = ByteReader::at(executable.at(base + addr), 0);
        let mut libraries = Vec::new();
        loop {
            let entries = u64::from(descriptors.u32());
            // Bound to no version, and nothing of it forwarded.
            assert_eq!((descriptors.u32(), descriptors.u32()), (0, 0));
            let library = u64::from(descriptors.u32());
            let first_slot = u64::from(descriptors.u32());
            if entries == 0 {
                assert_eq!((library, first_slot), (0, 0));
                assert_eq!((libraries.len() as u64 + 1) * 20, len);
                return libraries;
            }
            let mut functions = Vec::new();
            loop {
                let at = 8 * functions.len() as u64;
                let entry = ByteReader::at(executable.at(base + entries + at), 0).u64();
                let slot = first_slot + at;
                assert!((slots..slots + slots_len).contains(&slot));
                assert_eq!(ByteReader::at(executable.at(base + slot), 0).u64(), entry);
                if entry == 0 {
                    break;
                }
                let mut name = ByteReader::at(executable.at(base + entry), 0);
                // No guess of its place in the library, at an even address.
                assert_eq!((name.u16(), entry % 2), (0, 0));
                functions.push((String::from(name.text()), base + slot));
            }
            let library = ByteReader::at(executable.at(base + library), 0).text();
            libraries.push((String::from(library), functions));
        }
    }

    /// The bytes of the image from `addr` on, to the end of the section they are in.
    pub fn at(&self, addr: u64) -> &[u8] {
        let holds = |section: &&Section| {
            let end = section.addr + section.bytes.len() as u64;
            section.addr > 0 && (section.addr..end).contains(&addr)
        };
        let section = self.sections.iter().find(holds);
        let section = section.unwrap_or_else(|| panic!("{addr:#x} is in no section"));
        &section.bytes[usize::try_from(addr - section.addr).unwrap()..]
    }

    /// Each address of the table that the program reads as it starts, whose words stand after four: where the
    /// table is, where the data that is then made read-only starts, how many bytes that has, and how many words
    /// there are.
    fn elf_addresses(file: &[u8]) -> Vec<(u64, u64)> {
        let executable = Self::read(file);
        let Some(words) = executable.section("relr.dyn") else {
            return Vec::new();
        };
        let table = words.addr - 32;
        let mut header = ByteReader::at(file, table);
        let [own, start, len, count] = [(); 4].map(|()| header.u64());
        assert_eq!((own, count), (table, words.bytes.len() as u64 / 8));
        let held = |place: u64| ByteReader::at(executable.at(place), 0).u64();
        let mut addresses = Vec::new();
        let mut next = 0;
        let mut words = ByteReader::at(&words.bytes, 0);
        for _ in 0..count {
            let word = words.u64();
            if word % 2 == 0 {
                addresses.push((word, held(word)));
                next = word + 8;
                continue;
            }
            for nth in 0..63 {
                if (word >> (nth + 1)) & 1 == 1 {
                    let place = next + 8 * nth;
                    addresses.push((place, held(place)));
                }
            }
            next += 8 * 63;
        }
        if let Some(data) = executable.section("data.rel.ro") {
            assert_eq!(start % 0x1000, 0);
            assert_eq!(start + len, data.addr + data.bytes.len() as u64);
            assert!(start <= data.addr);
        } else {
            assert_eq!((start, len, count), (0, 0, 0));
        }
        addresses
    }

    /// Each entry of the relocation table, which is of eight bytes.
    fn pe_addresses(file: &[u8]) -> Vec<(u64, u64)> {
        let optional = u64::from(ByteReader::at(file, 60).u32()) + 24;
        let base = ByteReader::at(file, optional + 24).u64();
        let mut directory = ByteReader::at(file, optional + 112 + 5 * 8);
        let addr = u64::from(directory.u32());
        let len = u64::from(directory.u32());
        let executable = Self::read(file);
        let mut addresses = Vec::new();
        if len == 0 {
            return addresses;
        }
        let mut table = ByteReader::at(executable.at(base + addr), 0).bytes(len);
        while !table.is_empty() {
            let mut block = ByteReader::at(table, 0);
            let page = u64::from(block.u32());
            let len = block.u32();
            assert_eq!((page % 0x1000, len % 4), (0, 0));
            for _ in 0..(len - 8) / 2 {
                let entry = block.u16();
                // One of nothing fills a block up.
                if entry == 0 {
                    continue;
                }
                assert_eq!(entry >> 12, 10, "eight bytes");
                let place = base + page + u64::from(entry & 0xfff);
                addresses.push((place, ByteReader::at(executable.at(place), 0).u64()));
            }
            table = &table[len as usize..];
        }
        addresses
    }

    /// The libraries a Mach-O file loads, each with the names of the functions it takes of it: by what the
    /// loader fills in, which the symbols agree with.
    pub fn macho_imports(file: &[u8]) -> Vec<(String, Vec<String>)> {
        const LC_SYMTAB: u32 = 2;
        const LC_LOAD_DYLIB: u32 = 0xc;
        const LC_DYLD_CHAINED_FIXUPS: u32 = 0x8000_0034;
        /// A symbol that no section here has, for other files to name.
        const UNDEFINED: u8 = 1;
        let mut libraries: Vec<(String, Vec<String>)> = Vec::new();
        let (mut fixups, mut symbols) = (Vec::new(), Vec::new());
        let mut at = 32;
        for _ in 0..ByteReader::at(file, 16).u32() {
            let mut command = ByteReader::at(file, at);
            let kind = command.u32();
            let len = u64::from(command.u32());
            match kind {
                LC_LOAD_DYLIB => {
                    let name = u64::from(command.u32());
                    let path = ByteReader::at(file, at + name).text();
                    libraries.push((String::from(path), Vec::new()));
                }
                LC_DYLD_CHAINED_FIXUPS => {
                    let start = u64::from(command.u32());
                    let mut header = ByteReader::at(file, start + 8);
                    let [imports, names, count] = [(); 3].map(|()| u64::from(header.u32()));
                    for nth in 0..count {
                        let import = ByteReader::at(file, start + imports + 4 * nth).u32();
                        // Not a weak one, which may be missing.
                        assert_eq!((import >> 8) & 1, 0);
                        let name = start + names + u64::from(import >> 9);
                        fixups.push((
                            import & 0xff,
                            String::from(ByteReader::at(file, name).text()),
                        ));
                    }
                }
                LC_SYMTAB => {
                    let [first, count, names] = [(); 3].map(|()| u64::from(command.u32()));
                    for nth in 0..count {
                        let mut symbol = ByteReader::at(file, first + 16 * nth);
                        let name = names + u64::from(symbol.u32());
                        if symbol.u8() == UNDEFINED {
                            symbol.skip(1);
                            let library = u32::from(symbol.u16() >> 8);
                            let name = ByteReader::at(file, name).text();
                            symbols.push((library, String::from(name)));
                        }
                    }
                }
                _ => {}
            }
            at += len;
        }
        assert_eq!(fixups, symbols);
        for (library, name) in fixups {
            // They count from 1.
            let library = usize::try_from(library).unwrap() - 1;
            libraries[library].1.push(name);
        }
        libraries
    }

    /// The signature of a Mach-O file, which is held to be the last of it and of all before it.
    pub fn macho_signature(file: &[u8]) -> Signature {
        const LC_CODE_SIGNATURE: u32 = 0x1d;
        const CSMAGIC_EMBEDDED_SIGNATURE: u32 = 0xfade_0cc0;
        const CSMAGIC_CODEDIRECTORY: u32 = 0xfade_0c02;
        let mut at = 32;
        for _ in 0..ByteReader::at(file, 16).u32() {
            let mut command = ByteReader::at(file, at);
            let kind = command.u32();
            at += u64::from(command.u32());
            if kind != LC_CODE_SIGNATURE {
                continue;
            }
            let [start, len] = [(); 2].map(|()| u64::from(command.u32()));
            assert_eq!(start + len, file.len() as u64);
            // Every number has its high byte first.
            let numbers = |at: u64| {
                let mut reader = ByteReader::at(file, at);
                move || reader.u32().swap_bytes()
            };
            let mut head = numbers(start);
            assert_eq!(
                [head(), head()],
                [CSMAGIC_EMBEDDED_SIGNATURE, u32::try_from(len).unwrap()]
            );
            assert_eq!([head(), head()], [1, 0], "one blob, of the kind 0");
            let directory = start + u64::from(head());
            let mut fields = numbers(directory);
            assert_eq!(fields(), CSMAGIC_CODEDIRECTORY);
            assert_eq!(directory + u64::from(fields()), file.len() as u64);
            // The version and the flags.
            fields();
            fields();
            let hashes = directory + u64::from(fields());
            // Where the identifier is, and how many hashes are of something other than the pages.
            fields();
            assert_eq!(fields(), 0);
            let count = u64::from(fields());
            assert_eq!(u64::from(fields()), start, "all before it is signed");
            let mut kinds = ByteReader::at(file, directory + 36);
            let [hash_len, hash_kind, _, page_bits] = [(); 4].map(|()| kinds.u8());
            assert_eq!((usize::from(hash_len), hash_kind), (DIGEST_LEN, 2));
            let mut table = ByteReader::at(file, hashes);
            let hashes = (0..count).map(|_| table.bytes(DIGEST_LEN as u64).try_into().unwrap());
            let hashes = hashes.collect();
            assert!(table.is_empty());
            return Signature {
                start: usize::try_from(start).unwrap(),
                page_len: 1 << page_bits,
                hashes,
            };
        }
        panic!("it is not signed");
    }

    /// Each place of the chains of a Mach-O file that no import is of.
    fn macho_addresses(file: &[u8]) -> Vec<(u64, u64)> {
        const LC_DYLD_CHAINED_FIXUPS: u32 = 0x8000_0034;
        // Where the image starts in memory. It is at the same offsets as the file.
        const BASE: u64 = 1 << 32;
        let mut addresses = Vec::new();
        let mut at = 32;
        for _ in 0..ByteReader::at(file, 16).u32() {
            let mut command = ByteReader::at(file, at);
            let kind = command.u32();
            at += u64::from(command.u32());
            if kind != LC_DYLD_CHAINED_FIXUPS {
                continue;
            }
            let fixups = u64::from(command.u32());
            let starts = fixups + u64::from(ByteReader::at(file, fixups + 4).u32());
            let mut segments = ByteReader::at(file, starts);
            for _ in 0..segments.u32() {
                let offset = u64::from(segments.u32());
                if offset == 0 {
                    continue;
                }
                let mut segment = ByteReader::at(file, starts + offset);
                segment.skip(4);
                let page_size = u64::from(segment.u16());
                assert_eq!(segment.u16(), 6, "offsets of 64 bits");
                let segment_offset = segment.u64();
                segment.skip(4);
                for page in 0..u64::from(segment.u16()) {
                    let start = u64::from(segment.u16());
                    if start == 0xffff {
                        continue;
                    }
                    let mut place = segment_offset + page * page_size + start;
                    loop {
                        let held = ByteReader::at(file, place).u64();
                        if held >> 63 == 0 {
                            addresses.push((BASE + place, BASE + (held & 0xf_ffff_ffff)));
                        }
                        let next = (held >> 51) & 0xfff;
                        if next == 0 {
                            break;
                        }
                        place += 4 * next;
                    }
                }
            }
        }
        addresses
    }

    pub fn sections(&self) -> &[Section] {
        &self.sections
    }

    pub fn section(&self, name: &str) -> Option<&Section> {
        self.sections.iter().find(|section| section.name == name)
    }

    fn elf(file: &[u8]) -> Vec<Section> {
        const SHT_NOBITS: u32 = 8;
        let headers = ByteReader::at(file, 40).u64();
        let mut counts = ByteReader::at(file, 58);
        let [entry_len, count, names] = [(); 3].map(|()| u64::from(counts.u16()));
        // The name, the address, the size, and the run of the file.
        let header = |nth: u64| {
            let mut reader = ByteReader::at(file, headers + nth * entry_len);
            let name = reader.u32();
            let has_bytes = reader.u32() != SHT_NOBITS;
            reader.skip(8);
            let [addr, offset, size] = [(); 3].map(|()| reader.u64());
            let run = ByteReader::at(file, offset).bytes(if has_bytes { size } else { 0 });
            (name, addr, size, run)
        };
        let (_, _, _, names) = header(names);
        (1..count)
            .map(|nth| {
                let (name, addr, size, bytes) = header(nth);
                Section {
                    name: named(ByteReader::at(names, u64::from(name)).text()),
                    addr,
                    size,
                    bytes: Vec::from(bytes),
                }
            })
            .collect()
    }

    fn macho(file: &[u8]) -> Vec<Section> {
        const LC_SEGMENT_64: u32 = 0x19;
        let command_count = ByteReader::at(file, 16).u32();
        let mut at = 32;
        let mut sections = Vec::new();
        for _ in 0..command_count {
            let mut reader = ByteReader::at(file, at);
            let command = reader.u32();
            at += u64::from(reader.u32());
            if command != LC_SEGMENT_64 {
                continue;
            }
            reader.skip(16 + 4 * 8 + 2 * 4);
            let section_count = reader.u32();
            reader.skip(4);
            for _ in 0..section_count {
                let name = padded(reader.bytes(16));
                reader.skip(16);
                let [addr, size] = [(); 2].map(|()| reader.u64());
                let offset = u64::from(reader.u32());
                reader.skip(7 * 4);
                // A section starts past the header, so at 0 is none.
                let held = if offset == 0 { 0 } else { size };
                sections.push(Section {
                    name: named(name),
                    addr,
                    size,
                    bytes: Vec::from(ByteReader::at(file, offset).bytes(held)),
                });
            }
        }
        sections
    }

    fn pe(file: &[u8]) -> Self {
        let headers = u64::from(ByteReader::at(file, 60).u32());
        let mut reader = ByteReader::at(file, headers + 6);
        let count = reader.u16();
        reader.skip(4);
        // Where the symbols are, and how many.
        reader.skip(8);
        let optional_len = u64::from(reader.u16());
        let optional = headers + 24;
        let base = ByteReader::at(file, optional + 24).u64();
        let mut reader = ByteReader::at(file, optional + optional_len);
        let sections = (0..count)
            .map(|_| {
                let name = padded(reader.bytes(8));
                let [size, addr, _, offset] = [(); 4].map(|()| u64::from(reader.u32()));
                reader.skip(16);
                Section {
                    name: named(name),
                    addr: base + addr,
                    size,
                    bytes: Vec::from(ByteReader::at(file, offset).bytes(size)),
                }
            })
            .collect();
        let image = Self { sections };
        image.check_frames(file, optional, base);
        image
    }

    /// An x64 runtime function describes exactly the pushes and frame setup at its start.
    /// Leaf functions that never change the stack may have no entry.
    fn check_frames(&self, file: &[u8], optional: u64, base: u64) {
        let mut exceptions = ByteReader::at(file, optional + 112 + 3 * 8);
        let start = base + u64::from(exceptions.u32());
        let size = u64::from(exceptions.u32());
        let pdata = self.section("pdata").unwrap();
        assert_eq!(start, pdata.addr);
        assert_eq!(size, pdata.bytes.len() as u64);
        let (rows, trailing) = pdata.bytes.as_chunks::<12>();
        assert!(trailing.is_empty());
        let code = self.section("text").unwrap();
        let entry = base + u64::from(ByteReader::at(file, optional + 16).u32());
        let mut covered = false;
        let mut previous = code.addr;
        for row in rows {
            let mut row = ByteReader::at(row, 0);
            let [first, end, info] = [(); 3].map(|()| base + u64::from(row.u32()));
            assert!(previous <= first);
            assert!(first < end);
            assert!(end <= code.addr + code.bytes.len() as u64);
            assert_eq!(info % 4, 0);
            let record = self.at(info);
            let prologue = u64::from(record[1]);
            assert!(prologue <= end - first);
            let bytes = &self.at(first)[..usize::from(record[1])];
            let unwind = &record[..4 + 2 * usize::from(record[2])];
            match bytes {
                [0x55, 0x48, 0x89, 0xe5, ..] => check_rbp_frame(bytes, unwind),
                [0x48, 0x83, 0xec, 40] => assert_eq!(unwind, [1, 4, 1, 0, 4, 0x42]),
                [0x56, 0x57, 0x51] => assert_eq!(unwind, [1, 3, 3, 0, 3, 2, 2, 0x70, 1, 0x60]),
                _ => panic!("no frame at {first:#x}"),
            }
            previous = end;
            covered |= entry == first;
        }
        assert!(covered);
    }
}

/// With `rbp` established, the offset in each SAVE is measured up from the base
/// in [UNWIND_INFO](https://learn.microsoft.com/en-us/cpp/build/exception-handling-x64).
fn check_rbp_frame(code: &[u8], record: &[u8]) {
    assert_eq!(record[0], 1);
    assert_eq!(record[3] & 15, 5);
    let base = record[3] & 0xf0;
    let ops = record[4..].strip_suffix(&[1, 0x50]).unwrap();
    let ops = match base {
        0 => ops,
        16..=128 => ops.strip_suffix(&[4, ((base / 8 - 1) << 4) | 2]).unwrap(),
        _ => ops.strip_suffix(&[4, 1, base / 8, 0]).unwrap(),
    };
    let saves = ops.strip_suffix(&[4, 3]).unwrap();
    let (saves, trailing) = saves.as_chunks::<4>();
    assert!(trailing.is_empty());
    let mut end = 4;
    let mut words = 0_u8;
    let mut vectors = 0_u8;
    // Saves are listed from the last instruction to the first.
    for &[after, op, offset, high] in saves.iter().rev() {
        let register = op >> 4;
        let next = usize::from(after);
        assert_eq!(high, 0);
        assert!(end < next);
        match op & 15 {
            4 => {
                assert_eq!(vectors, 0);
                let push = &code[end..next];
                if register < 8 {
                    assert_eq!(push, [0x50 + register]);
                } else {
                    assert_eq!(push, [0x41, 0x50 + register - 8]);
                }
                words += 1;
                assert_eq!(offset + words, base / 8);
            }
            8 => {
                assert!(register >= 6);
                assert_eq!(offset, vectors);
                vectors += 1;
            }
            _ => panic!("unexpected unwind operation {op:#x}"),
        }
        end = next;
    }
    assert_eq!(end, code.len());
    assert_eq!(base / 16, words.div_ceil(2) + vectors);
}

fn padded(name: &[u8]) -> &str {
    str::from_utf8(name).unwrap().trim_end_matches('\0')
}

fn named(name: &str) -> String {
    let name = name.strip_prefix("__").or_else(|| name.strip_prefix('.'));
    String::from(name.expect("a section's name starts as its format has it"))
}
