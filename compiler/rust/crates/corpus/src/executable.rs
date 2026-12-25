use std::str;

use crate::byte_reader::ByteReader;

/// An executable of any of the formats the compiler writes, by its sections: read apart from
/// what wrote it, so a test holds the bytes to the format and not to the writer.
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
    pub bytes: Vec<u8>,
}

impl Executable {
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

    /// The id a PE file shares with its PDB, how often that was written, and the PDB's name:
    /// `None` for one that names none.
    pub fn pdb_record(file: &[u8]) -> Option<([u8; 16], u32, String)> {
        let optional = u64::from(ByteReader::at(file, 60).u32()) + 24;
        let mut directory = ByteReader::at(file, optional + 112 + 6 * 8);
        let addr = u64::from(directory.u32());
        let len = directory.u32();
        if len == 0 {
            assert_eq!(addr, 0);
            return None;
        }
        assert_eq!(len, 28, "one entry");
        let base = ByteReader::at(file, optional + 24).u64();
        let executable = Self::read(file);
        let section = executable.section("buildid").unwrap();
        assert_eq!(section.addr, base + addr);
        let mut entry = ByteReader::at(&section.bytes, 12);
        // The kind of the record, how long it is, and where, in memory and in the file.
        assert_eq!(entry.u32(), 2);
        let record_len = u64::from(entry.u32());
        assert_eq!(u64::from(entry.u32()), addr + 28);
        let mut record = ByteReader::at(file, u64::from(entry.u32()));
        assert_eq!(record_len, section.bytes.len() as u64 - 28);
        assert_eq!(record.bytes(4), b"RSDS");
        let id = record.bytes(16).try_into().unwrap();
        Some((id, record.u32(), String::from(record.text())))
    }

    /// The places of an image that the loader adds how far it moved it to, by their addresses, each
    /// with the address it holds. `None` for an ELF file, which is not moved.
    pub fn addresses(file: &[u8]) -> Option<Vec<(u64, u64)>> {
        match file {
            [0x7f, b'E', b'L', b'F', ..] => None,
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
        let headers = ByteReader::at(file, 40).u64();
        let mut counts = ByteReader::at(file, 58);
        let [entry_len, count, names] = [(); 3].map(|()| u64::from(counts.u16()));
        // The name, the address, and the run of the file.
        let header = |nth: u64| {
            let mut reader = ByteReader::at(file, headers + nth * entry_len);
            let name = reader.u32();
            reader.skip(4 + 8);
            let [addr, offset, size] = [(); 3].map(|()| reader.u64());
            (name, addr, ByteReader::at(file, offset).bytes(size))
        };
        let (_, _, names) = header(names);
        (1..count)
            .map(|nth| {
                let (name, addr, bytes) = header(nth);
                Section {
                    name: named(ByteReader::at(names, u64::from(name)).text()),
                    addr,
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
                sections.push(Section {
                    name: named(name),
                    addr,
                    bytes: Vec::from(ByteReader::at(file, offset).bytes(size)),
                });
            }
        }
        sections
    }

    fn pe(file: &[u8]) -> Self {
        const SYMBOL_LEN: u64 = 18;
        let headers = u64::from(ByteReader::at(file, 60).u32());
        let mut reader = ByteReader::at(file, headers + 6);
        let count = reader.u16();
        reader.skip(4);
        let [symbols, symbol_count] = [(); 2].map(|()| u64::from(reader.u32()));
        let optional_len = u64::from(reader.u16());
        let names = symbols + symbol_count * SYMBOL_LEN;
        let optional = headers + 24;
        let base = ByteReader::at(file, optional + 24).u64();
        let mut reader = ByteReader::at(file, optional + optional_len);
        let sections = (0..count)
            .map(|_| {
                let name = padded(reader.bytes(8));
                let name = name.strip_prefix('/').map_or(name, |at| {
                    ByteReader::at(file, names + at.parse::<u64>().unwrap()).text()
                });
                let [size, addr, _, offset] = [(); 4].map(|()| u64::from(reader.u32()));
                reader.skip(16);
                Section {
                    name: named(name),
                    addr: base + addr,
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
            let expected: &[u8] = match self.at(first) {
                [0x55, 0x48, 0x89, 0xe5, ..] => &[1, 4, 2, 5, 4, 3, 1, 0x50],
                [0x48, 0x83, 0xec, 40, ..] => &[1, 4, 1, 0, 4, 0x42],
                [0x56, 0x57, 0x51, ..] => &[1, 3, 3, 0, 3, 2, 2, 0x70, 1, 0x60],
                _ => panic!("no frame at {first:#x}"),
            };
            assert!(end - first >= u64::from(expected[1]));
            assert_eq!(&self.at(info)[..expected.len()], expected, "{first:#x}");
            previous = end;
            covered |= entry == first;
        }
        assert!(covered);
    }
}

fn padded(name: &[u8]) -> &str {
    str::from_utf8(name).unwrap().trim_end_matches('\0')
}

fn named(name: &str) -> String {
    let name = name.strip_prefix("__").or_else(|| name.strip_prefix('.'));
    String::from(name.expect("a section's name starts as its format has it"))
}
