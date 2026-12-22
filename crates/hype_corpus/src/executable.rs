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
            [b'M', b'Z', ..] => Self::pe(file),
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

    fn pe(file: &[u8]) -> Vec<Section> {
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
        (0..count)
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
            .collect()
    }
}

fn padded(name: &[u8]) -> &str {
    str::from_utf8(name).unwrap().trim_end_matches('\0')
}

fn named(name: &str) -> String {
    let name = name.strip_prefix("__").or_else(|| name.strip_prefix('.'));
    String::from(name.expect("a section's name starts as its format has it"))
}
