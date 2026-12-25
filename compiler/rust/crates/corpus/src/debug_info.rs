use std::collections::HashMap;

use crate::byte_reader::ByteReader;
use crate::executable::Executable;

/// What the DWARF of a debug file says of its code: its one unit's functions, and the rows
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
    pub calls: Vec<DebugCall>,
}

/// A call that what it calls stands in the place of.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DebugCall {
    /// What it calls, and what declares that.
    pub name: String,
    pub declared: (String, u32),
    /// Where the call is written.
    pub place: (String, u32, u32),
    /// The code that runs for it, each run from its start to its end.
    pub runs: Vec<(u64, u64)>,
    /// The calls in what it calls.
    pub calls: Vec<Self>,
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
const DW_TAG_INLINED_SUBROUTINE: u64 = 0x1d;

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
    /// The debug info of a file. What a unit or a table states and this does not know of is a panic.
    pub fn read(file: &Executable) -> Self {
        let section = |name| file.section(name).unwrap_or_else(|| panic!("no {name}"));
        let [abbrev, info, line, ranges] =
            ["debug_abbrev", "debug_info", "debug_line", "debug_rnglists"].map(section);
        let (files, rows, end) = Self::line_table(&line.bytes);
        let mut unit = Unit {
            reader: ByteReader::at(&info.bytes, 0),
            abbreviations: Self::abbreviations(&abbrev.bytes),
            files: &files,
            ranges: &ranges.bytes,
            start: 0,
            inlined: HashMap::new(),
        };
        let functions = unit.functions();

        let mut table = ByteReader::at(&section("debug_aranges").bytes, 0);
        // The version 2, the first unit, addresses of 8 bytes and no segments, up to a multiple of 16.
        let head = (
            table.u32(),
            table.u16(),
            table.u32(),
            table.u8(),
            table.u8(),
        );
        assert_eq!(head, (44, 2, 0, 8, 0));
        table.skip(4);
        let last = functions.last().unwrap();
        let len = last.addr + u64::from(last.len) - unit.start;
        let ranges = [(); 4].map(|()| table.u64());
        assert_eq!(ranges, [unit.start, len, 0, 0]);
        assert!(table.is_empty());
        Self {
            functions,
            rows,
            end,
        }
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

/// The one unit, as it is read.
struct Unit<'b> {
    reader: ByteReader<'b>,
    abbreviations: HashMap<u64, Abbreviation>,
    files: &'b [String],
    /// The section of the lists of runs.
    ranges: &'b [u8],
    /// Where the unit's code starts, which the runs are counted from.
    start: u64,
    /// What a call names that is replaced, by where its entry starts: the name and the declaration.
    inlined: HashMap<u64, (String, (String, u32))>,
}

impl<'b> Unit<'b> {
    /// The functions of the unit, whose children are nothing else.
    fn functions(&mut self) -> Vec<DebugFunction> {
        let section_len = self.reader.len();
        let len = u64::from(self.reader.u32());
        assert_eq!(len + 4, section_len as u64, "one unit");
        // The version 5, a unit of a program, addresses of 8 bytes, the first abbreviations.
        let head = (self.reader.u16(), self.reader.u8(), self.reader.u8());
        assert_eq!(head, (5, 1, 8));
        assert_eq!(self.reader.u32(), 0);
        let mut ranges = ByteReader::at(self.ranges, 0);
        assert_eq!(u64::from(ranges.u32()) + 4, self.ranges.len() as u64);
        // The version 5, addresses of 8 bytes, no segments, and no table of the lists.
        assert_eq!((ranges.u16(), ranges.u8(), ranges.u8()), (5, 8, 0));
        assert_eq!(ranges.u32(), 0);

        let (tag, has_children, entry) = self.entry().expect("a unit has an entry");
        assert_eq!((tag, has_children), (DW_TAG_COMPILE_UNIT, true));
        // Its line table is the first, and the name is of its first file.
        assert_eq!(entry[&0x10].number(), 0);
        assert!(matches!(entry[&0x03], Attribute::Text(name) if name == self.files[0]));
        assert!(matches!(entry[&0x1b], Attribute::Text(".")));
        self.start = entry[&0x11].number();
        let unit_end = self.start + entry[&0x12].number();
        let mut end = self.start;

        let mut functions = Vec::new();
        loop {
            let at = (section_len - self.reader.len()) as u64;
            let Some((tag, has_children, entry)) = self.entry() else {
                break;
            };
            assert_eq!(tag, DW_TAG_SUBPROGRAM);
            let Attribute::Text(name) = entry[&0x03] else {
                panic!("a name is a text");
            };
            let name = String::from(name);
            let declared = entry
                .get(&0x3a)
                .map(|file| (self.file(file), entry[&0x3b].number().try_into().unwrap()));
            if let Some(inline) = entry.get(&0x20) {
                assert_eq!((inline.number(), has_children), (1, false));
                self.inlined.insert(at, (name, declared.unwrap()));
                continue;
            }
            let (addr, len) = (entry[&0x11].number(), entry[&0x12].number());
            assert_eq!(addr, end, "a function follows the one before");
            end = addr + len;
            functions.push(DebugFunction {
                name,
                addr,
                len: u32::try_from(len).unwrap(),
                declared,
                calls: self.calls(has_children),
            });
        }
        assert!(self.reader.is_empty(), "nothing follows the unit");
        assert_eq!(end, unit_end);
        functions
    }

    /// The calls that are the children of the entry read last, where it has some.
    fn calls(&mut self, has_children: bool) -> Vec<DebugCall> {
        let mut calls = Vec::new();
        if !has_children {
            return calls;
        }
        while let Some((tag, has_children, entry)) = self.entry() {
            assert_eq!(tag, DW_TAG_INLINED_SUBROUTINE);
            let (name, declared) = self.inlined[&entry[&0x31].number()].clone();
            let [line, col] = [0x59, 0x57].map(|at| entry[&at].number().try_into().unwrap());
            calls.push(DebugCall {
                name,
                declared,
                place: (self.file(&entry[&0x58]), line, col),
                runs: self.runs(entry[&0x55].number()),
                calls: self.calls(has_children),
            });
        }
        assert!(!calls.is_empty());
        calls
    }

    fn runs(&self, at: u64) -> Vec<(u64, u64)> {
        let mut reader = ByteReader::at(self.ranges, at);
        let mut runs = Vec::new();
        loop {
            match reader.u8() {
                0 => return runs,
                4 => runs.push((self.start + reader.uleb(), self.start + reader.uleb())),
                kind => panic!("the run {kind}"),
            }
        }
    }

    fn file(&self, number: &Attribute<'_>) -> String {
        self.files[usize::try_from(number.number()).unwrap()].clone()
    }

    /// The next entry with its tag and whether it has children, or `None` at the end of a list.
    fn entry(&mut self) -> Option<(u64, bool, Entry<'b>)> {
        let code = self.reader.uleb();
        if code == 0 {
            return None;
        }
        let abbreviation = &self.abbreviations[&code];
        let reader = &mut self.reader;
        let attributes = abbreviation.attributes.iter();
        let entry = attributes
            .map(|&(name, form)| {
                let value = match form {
                    // DW_FORM_addr, data4, sec_offset, ref4, string, data1, udata and flag_present.
                    0x01 => Attribute::Number(reader.u64()),
                    0x06 | 0x13 | 0x17 => Attribute::Number(u64::from(reader.u32())),
                    0x08 => Attribute::Text(reader.text()),
                    0x0b => Attribute::Number(u64::from(reader.u8())),
                    0x0f => Attribute::Number(reader.uleb()),
                    0x19 => Attribute::Number(1),
                    _ => panic!("the form {form:#x}"),
                };
                (name, value)
            })
            .collect();
        Some((abbreviation.tag, abbreviation.has_children, entry))
    }
}
