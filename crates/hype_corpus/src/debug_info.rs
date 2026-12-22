use std::collections::HashMap;

use crate::byte_reader::ByteReader;
use crate::executable::Executable;

/// What the DWARF of an executable says of its code: its one unit's functions, and the rows
/// its line table gives, each as a debugger computes it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DebugInfo {
    pub functions: Vec<DebugFunction>,
    pub rows: Vec<DebugRow>,
    /// Where the rows end.
    pub end: u64,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DebugFunction {
    pub name: String,
    pub addr: u64,
    pub len: u32,
    /// The file and the line that declare it.
    pub declared: Option<(String, u32)>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DebugRow {
    pub addr: u64,
    /// The path of the file, the line and the column, from 1: `None` for code of no file,
    /// whose line is 0.
    pub place: Option<(String, u32, u32)>,
    pub is_prologue_end: bool,
}

const DW_TAG_COMPILE_UNIT: u64 = 0x11;
const DW_TAG_SUBPROGRAM: u64 = 0x2e;

/// The attributes and their forms, of what a kind of entry has.
#[derive(Debug)]
struct Abbreviation {
    tag: u64,
    has_children: bool,
    attributes: Vec<(u64, u64)>,
}

#[derive(Debug)]
enum Attribute<'b> {
    Number(u64),
    Text(&'b str),
}

/// One entry's attributes, by their numbers.
type Entry<'b> = HashMap<u64, Attribute<'b>>;

impl Attribute<'_> {
    fn number(&self) -> u64 {
        let Self::Number(value) = self else {
            panic!("{self:?} is no number");
        };
        *value
    }
}

impl DebugInfo {
    /// The debug info of an executable that has any. What a unit or a table states and this
    /// does not know of is a panic.
    pub fn read(executable: &Executable) -> Option<Self> {
        let names = ["debug_abbrev", "debug_info", "debug_line"];
        let sections = names.map(|name| executable.section(name));
        let [Some(abbrev), Some(info), Some(line)] = sections else {
            assert_eq!(sections, [None; 3], "all of its sections or none");
            return None;
        };
        let (files, rows, end) = Self::line_table(&line.bytes);
        let functions = Self::unit(&info.bytes, &Self::abbreviations(&abbrev.bytes), &files);
        Some(Self {
            functions,
            rows,
            end,
        })
    }

    fn abbreviations(section: &[u8]) -> HashMap<u64, Abbreviation> {
        let mut reader = ByteReader::at(section, 0);
        let mut found = HashMap::new();
        loop {
            let code = reader.uleb();
            if code == 0 {
                assert!(reader.is_empty(), "one table of abbreviations");
                return found;
            }
            let tag = reader.uleb();
            let has_children = reader.u8() == 1;
            let mut attributes = Vec::new();
            loop {
                match (reader.uleb(), reader.uleb()) {
                    (0, 0) => break,
                    attribute => attributes.push(attribute),
                }
            }
            let abbreviation = Abbreviation {
                tag,
                has_children,
                attributes,
            };
            assert!(found.insert(code, abbreviation).is_none());
        }
    }

    /// The functions of the unit, whose children are nothing else.
    fn unit(
        section: &[u8],
        abbreviations: &HashMap<u64, Abbreviation>,
        files: &[String],
    ) -> Vec<DebugFunction> {
        let mut reader = ByteReader::at(section, 0);
        let len = u64::from(reader.u32());
        assert_eq!(len + 4, section.len() as u64, "one unit");
        // The version 5, a unit of a program, addresses of 8 bytes, the first abbreviations.
        assert_eq!((reader.u16(), reader.u8(), reader.u8()), (5, 1, 8));
        assert_eq!(reader.u32(), 0);

        let unit = &abbreviations[&reader.uleb()];
        assert_eq!((unit.tag, unit.has_children), (DW_TAG_COMPILE_UNIT, true));
        let entry = Self::entry(&mut reader, unit);
        // Its line table is the first, and the name is of its first file.
        assert_eq!(entry[&0x10].number(), 0);
        assert!(matches!(entry[&0x03], Attribute::Text(name) if name == files[0]));
        assert!(matches!(entry[&0x1b], Attribute::Text(".")));
        let start = entry[&0x11].number();
        let mut end = start;

        let mut functions = Vec::new();
        loop {
            let code = reader.uleb();
            if code == 0 {
                break;
            }
            let abbreviation = &abbreviations[&code];
            assert_eq!(
                (abbreviation.tag, abbreviation.has_children),
                (DW_TAG_SUBPROGRAM, false)
            );
            let entry = Self::entry(&mut reader, abbreviation);
            let Attribute::Text(name) = entry[&0x03] else {
                panic!("a name is a text");
            };
            let (addr, len) = (entry[&0x11].number(), entry[&0x12].number());
            assert_eq!(addr, end, "a function follows the one before");
            end = addr + len;
            functions.push(DebugFunction {
                name: String::from(name),
                addr,
                len: u32::try_from(len).unwrap(),
                declared: entry.get(&0x3a).map(|file| {
                    let file = usize::try_from(file.number()).unwrap();
                    let line = u32::try_from(entry[&0x3b].number()).unwrap();
                    (files[file].clone(), line)
                }),
            });
        }
        assert!(reader.is_empty(), "nothing follows the unit");
        assert_eq!(end, start + entry[&0x12].number());
        functions
    }

    fn entry<'b>(reader: &mut ByteReader<'b>, abbreviation: &Abbreviation) -> Entry<'b> {
        let attributes = abbreviation.attributes.iter();
        attributes
            .map(|&(name, form)| {
                let value = match form {
                    // DW_FORM_addr, data4, string, udata, sec_offset and flag_present.
                    0x01 => Attribute::Number(reader.u64()),
                    0x06 | 0x17 => Attribute::Number(u64::from(reader.u32())),
                    0x08 => Attribute::Text(reader.text()),
                    0x0f => Attribute::Number(reader.uleb()),
                    0x19 => Attribute::Number(1),
                    _ => panic!("the form {form:#x}"),
                };
                (name, value)
            })
            .collect()
    }

    /// The files, the rows, and where they end, of the one table with one run of code.
    fn line_table(section: &[u8]) -> (Vec<String>, Vec<DebugRow>, u64) {
        let mut reader = ByteReader::at(section, 0);
        assert_eq!(u64::from(reader.u32()) + 4, section.len() as u64);
        // The version 5, addresses of 8 bytes and no segments.
        assert_eq!((reader.u16(), reader.u8(), reader.u8()), (5, 8, 0));
        let program = u64::from(reader.u32()) + 12;
        // Addresses by the byte, one operation an instruction, and each row a place to stop.
        assert_eq!([reader.u8(), reader.u8(), reader.u8()], [1; 3]);
        let line_base = reader.u8().cast_signed();
        let line_range = reader.u8();
        let opcode_base = reader.u8();
        assert_eq!(reader.bytes(12), [0, 1, 1, 1, 1, 0, 0, 0, 1, 0, 0, 1]);
        // One directory, a path as a text, then files, each a path and its directory.
        assert_eq!(reader.bytes(3), [1, 1, 8]);
        assert_eq!((reader.uleb(), reader.text()), (1, "."));
        assert_eq!(reader.bytes(5), [2, 1, 8, 2, 0x0f]);
        let files: Vec<String> = (0..reader.uleb())
            .map(|_| {
                let path = String::from(reader.text());
                assert_eq!(reader.uleb(), 0);
                path
            })
            .collect();

        let mut reader = ByteReader::at(section, program);
        let mut rows = Vec::new();
        let (mut addr, mut file, mut line, mut col) = (0, 1, 1_i64, 0);
        let mut is_prologue_end = false;
        loop {
            match reader.u8() {
                0 => match (reader.uleb(), reader.u8()) {
                    (1, 1) => {
                        assert!(reader.is_empty(), "one run of code");
                        return (files, rows, addr);
                    }
                    (9, 2) => addr = reader.u64(),
                    other => panic!("the instruction {other:?}"),
                },
                2 => addr += reader.uleb(),
                3 => line += reader.sleb(),
                4 => file = usize::try_from(reader.uleb()).unwrap(),
                5 => col = u32::try_from(reader.uleb()).unwrap(),
                10 => is_prologue_end = true,
                opcode if opcode >= opcode_base => {
                    let step = opcode - opcode_base;
                    addr += u64::from(step / line_range);
                    line += i64::from(line_base) + i64::from(step % line_range);
                    let line = u32::try_from(line).unwrap();
                    rows.push(DebugRow {
                        addr,
                        place: (line != 0).then(|| (files[file].clone(), line, col)),
                        is_prologue_end,
                    });
                    is_prologue_end = false;
                }
                opcode => panic!("the instruction {opcode}"),
            }
        }
    }
}
