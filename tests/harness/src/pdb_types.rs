use std::collections::HashMap;

use crate::byte_reader::ByteReader;

/// The types of a PDB, by the names a debugger finds them under.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PdbTypes {
    /// By their numbers, from [`FIRST`](Self::FIRST) on.
    records: Vec<Record>,
    /// Where each struct and union says what it holds.
    definitions: HashMap<String, usize>,
}

/// What a struct or a union holds.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PdbLayout {
    pub is_union: bool,
    pub size: u64,
    /// The name of each field, its type's, and where in it the field is.
    pub fields: Vec<(String, String, u64)>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
enum Record {
    Pointer(u32),
    Array {
        of: u32,
        size: u64,
    },
    Fields {
        fields: Vec<(String, u32, u64)>,
        rest: Option<u32>,
    },
    Named {
        name: String,
        is_union: bool,
        size: u64,
        /// The number of its fields, unless it is told of by its name alone.
        fields: Option<u32>,
    },
}

const LF_POINTER: u16 = 0x1002;
const LF_FIELDLIST: u16 = 0x1203;
const LF_INDEX: u16 = 0x1404;
const LF_ARRAY: u16 = 0x1503;
const LF_STRUCTURE: u16 = 0x1505;
const LF_UNION: u16 = 0x1506;
const LF_MEMBER: u16 = 0x150d;

/// The types that each PDB has, by their numbers, and their sizes.
const SIMPLE: [(u32, &str, u64); 14] = [
    (0x03, "void", 0),
    (0x11, "i16", 2),
    (0x13, "i64", 8),
    (0x21, "u16", 2),
    (0x23, "u64", 8),
    (0x30, "bool", 1),
    (0x40, "f32", 4),
    (0x41, "f64", 8),
    (0x46, "f16", 2),
    (0x70, "i8", 1),
    (0x20, "u8", 1),
    (0x74, "i32", 4),
    (0x75, "u32", 4),
    (0x7b, "char", 4),
];

impl PdbTypes {
    /// What the numbers of a program's own types start at.
    pub(crate) const FIRST: u32 = 0x1000;

    /// Of the records of the types' stream, each its kind and what follows that. One names only those before it.
    pub(crate) fn read(records: Vec<(u16, ByteReader<'_>)>) -> Self {
        let mut types = Self {
            records: Vec::new(),
            definitions: HashMap::new(),
        };
        for (kind, reader) in records {
            let record = types.record(kind, reader);
            let at = types.records.len();
            types.records.push(record);
            if let Record::Named {
                name,
                fields: Some(_),
                ..
            } = &types.records[at]
            {
                // Two that differ for the program alone, as in the effects of a `fn`, are one to a debugger.
                let &mut first = types.definitions.entry(name.clone()).or_insert(at);
                assert_eq!(types.layout_at(first), types.layout_at(at), "`{name}`");
            }
        }
        types
    }

    fn record(&self, kind: u16, mut reader: ByteReader<'_>) -> Record {
        let known = |number: u32| {
            assert!(number < Self::FIRST + u32::try_from(self.records.len()).unwrap());
            number
        };
        let record = match kind {
            LF_POINTER => {
                let to = known(reader.u32());
                assert_eq!(reader.u32(), 0x1_000c);
                Record::Pointer(to)
            }
            LF_ARRAY => {
                let of = known(reader.u32());
                assert_eq!(reader.u32(), 0x23);
                let size = number(&mut reader);
                assert_eq!(reader.text(), "");
                Record::Array { of, size }
            }
            LF_FIELDLIST => {
                let (mut fields, mut rest) = (Vec::new(), None);
                while !reader.is_empty() {
                    assert_eq!(rest, None, "the rest is last");
                    match reader.u16() {
                        LF_MEMBER => {
                            assert_eq!(reader.u16(), 3);
                            let ty = known(reader.u32());
                            let offset = number(&mut reader);
                            fields.push((String::from(reader.text()), ty, offset));
                        }
                        LF_INDEX => {
                            assert_eq!(reader.u16(), 0);
                            rest = Some(known(reader.u32()));
                        }
                        kind => panic!("the field {kind:#x}"),
                    }
                    skip_padding(&mut reader);
                }
                Record::Fields { fields, rest }
            }
            LF_STRUCTURE | LF_UNION => {
                let count = reader.u16();
                let is_forward = match reader.u16() {
                    0 => false,
                    0x80 => true,
                    flags => panic!("the flags {flags:#x}"),
                };
                let fields = reader.u32();
                if kind == LF_STRUCTURE {
                    assert_eq!(reader.u64(), 0);
                }
                let size = number(&mut reader);
                let fields = if is_forward {
                    assert_eq!((count, fields, size), (0, 0, 0));
                    None
                } else {
                    let count = usize::from(count);
                    assert_eq!(self.fields(known(fields)).len(), count);
                    Some(fields)
                };
                Record::Named {
                    name: String::from(reader.text()),
                    is_union: kind == LF_UNION,
                    size,
                    fields,
                }
            }
            kind => panic!("the type {kind:#x}"),
        };
        skip_padding(&mut reader);
        assert!(reader.is_empty());
        record
    }

    fn get(&self, number: u32) -> &Record {
        &self.records[(number - Self::FIRST) as usize]
    }

    fn fields(&self, number: u32) -> Vec<(String, u32, u64)> {
        let mut all = Vec::new();
        let mut next = Some(number);
        while let Some(number) = next {
            let Record::Fields { fields, rest } = self.get(number) else {
                panic!("{number:#x} is no list of fields");
            };
            all.extend_from_slice(fields);
            next = *rest;
        }
        all
    }

    /// The type by its number: `main::Point`, `main::Point*`, `u16[3]`.
    pub(crate) fn name(&self, number: u32) -> String {
        if number < Self::FIRST {
            let (to, pointer) = (number & 0xff, number & 0xf00);
            let (_, name, _) = SIMPLE.iter().find(|it| it.0 == to).unwrap();
            return match pointer {
                0 => String::from(*name),
                0x600 => format!("{name}*"),
                _ => panic!("the type {number:#x}"),
            };
        }
        match self.get(number) {
            Record::Pointer(to) => format!("{}*", self.name(*to)),
            Record::Array { of, size } => {
                let count = size.checked_div(self.size(*of)).unwrap_or(0);
                format!("{}[{count}]", self.name(*of))
            }
            Record::Named { name, .. } => name.clone(),
            Record::Fields { .. } => panic!("{number:#x} is no type"),
        }
    }

    pub(crate) fn size(&self, number: u32) -> u64 {
        if number < Self::FIRST {
            let simple = SIMPLE.iter().find(|it| it.0 == number);
            return simple.map_or(8, |it| it.2);
        }
        match self.get(number) {
            Record::Pointer(_) => 8,
            Record::Array { size, .. } => *size,
            Record::Named { name, .. } => self.layout(name).map_or(0, |layout| layout.size),
            Record::Fields { .. } => panic!("{number:#x} is no type"),
        }
    }

    /// What the struct or the union `name` holds, or `None` where the program knows its name alone.
    pub fn layout(&self, name: &str) -> Option<PdbLayout> {
        Some(self.layout_at(*self.definitions.get(name)?))
    }

    fn layout_at(&self, at: usize) -> PdbLayout {
        let Record::Named {
            is_union,
            size,
            fields: Some(fields),
            ..
        } = self.records[at]
        else {
            panic!("no definition is at {at}");
        };
        let fields = self.fields(fields).into_iter();
        PdbLayout {
            is_union,
            size,
            fields: fields
                .map(|(name, ty, offset)| (name, self.name(ty), offset))
                .collect(),
        }
    }

    /// The names of the structs and the unions that say what they hold.
    pub fn defined(&self) -> impl Iterator<Item = &str> {
        self.definitions.keys().map(String::as_str)
    }
}

/// The name that a record says all of what it holds of.
pub(crate) fn defined_name(kind: u16, mut reader: ByteReader<'_>) -> Option<&str> {
    let head_len = match kind {
        LF_STRUCTURE => 12,
        LF_UNION => 4,
        _ => return None,
    };
    reader.skip(2);
    let is_forward = reader.u16() == 0x80;
    reader.skip(head_len);
    signed_number(&mut reader);
    (!is_forward).then(|| reader.text())
}

/// A number that starts with its kind, unless it is small.
pub(crate) fn signed_number(reader: &mut ByteReader<'_>) -> i128 {
    match reader.u16() {
        small @ 0..0x8000 => i128::from(small),
        0x8002 => i128::from(reader.u16()),
        0x8004 => i128::from(reader.u32()),
        0x8009 => i128::from(reader.u64().cast_signed()),
        0x800a => i128::from(reader.u64()),
        kind => panic!("the number {kind:#x}"),
    }
}

fn number(reader: &mut ByteReader<'_>) -> u64 {
    signed_number(reader).try_into().unwrap()
}

/// Steps over what fills a record up to 4 bytes, each byte of which says how many are left.
fn skip_padding(reader: &mut ByteReader<'_>) {
    let mut ahead = reader.clone();
    if !ahead.is_empty() {
        let first = ahead.u8();
        if first > 0xf0 {
            for left in (0xf1..=first).rev() {
                assert_eq!(reader.u8(), left);
            }
        }
    }
}
