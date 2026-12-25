use crate::byte_reader::ByteReader;
use crate::pdb_types::{self, PdbTypes};

/// A PDB, by its streams, and what they say of the program's one module: read apart from what
/// wrote it, as an [`Executable`](crate::Executable) is.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Pdb {
    pub id: [u8; 16],
    pub age: u32,
    pub functions: Vec<PdbFunction>,
    pub types: PdbTypes,
    /// The streams, by their numbers.
    streams: Vec<Vec<u8>>,
}

/// A function's symbol and its lines.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PdbFunction {
    pub name: String,
    /// From the start of the code, the first section.
    pub offset: u32,
    pub len: u32,
    /// How far into it a debugger that stops at the function does.
    pub body: u32,
    /// The file, and the line each run of the code is of, by where the run starts in the
    /// function: `None` for a function no file holds.
    pub lines: Option<(String, Vec<(u32, u32)>)>,
    pub calls: Vec<PdbCall>,
    /// Its own and those of its blocks.
    pub variables: Vec<PdbVariable>,
}

/// A parameter or a local, as it is in one run of the code its name is known in.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PdbVariable {
    pub name: String,
    pub ty: String,
    pub is_param: bool,
    /// That code, or for one of a call the function's, from the start of the function's.
    pub known: (u32, u32),
    pub place: PdbPlace,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PdbPlace {
    /// It is this number, wherever the code is.
    Is(i128),
    /// Where each part of it is: `rbx`, `[rbp-48]`, or `[[rdi+8]+0]` where its address is loaded, after `@` and
    /// how far into it the part starts.
    Moves(Vec<(u32, u32, String)>),
}

/// A call that what it calls stands in the place of.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PdbCall {
    /// What it calls, and the file and the line that declare it.
    pub name: String,
    pub declared: (String, u32),
    /// The code of each line that runs for it, where it starts and where it ends in the program's.
    pub lines: Vec<(u32, u32, u32)>,
    /// The calls in what it calls.
    pub calls: Vec<Self>,
    pub variables: Vec<PdbVariable>,
}

/// A symbol that others are in.
#[derive(Debug)]
struct Open {
    at: u64,
    end: u64,
    /// The code a name in it is known in.
    known: (u32, u32),
    call: Option<PdbCall>,
}

/// The streams with a number of their own, and what the others are found from.
const INFO: usize = 1;
const TYPES: usize = 2;
const PROGRAM: usize = 3;
const IDS: usize = 4;

const S_END: u16 = 0x0006;
const S_OBJNAME: u16 = 0x1101;
const S_BLOCK32: u16 = 0x1103;
const S_CONSTANT: u16 = 0x1107;
const S_PUB32: u16 = 0x110e;
const S_GPROC32: u16 = 0x1110;
const S_PROCREF: u16 = 0x1125;
const S_COMPILE3: u16 = 0x113c;
const S_LOCAL: u16 = 0x113e;
const S_DEFRANGE_REGISTER: u16 = 0x1141;
const S_DEFRANGE_SUBFIELD_REGISTER: u16 = 0x1143;
const S_DEFRANGE_REGISTER_REL: u16 = 0x1145;
const S_DEFRANGE_REGISTER_REL_INDIR: u16 = 0x1177;
const S_INLINESITE: u16 = 0x114d;
const S_INLINESITE_END: u16 = 0x114e;
const LF_FUNC_ID: u16 = 0x1601;
const DEBUG_S_LINES: u32 = 0xf2;
const DEBUG_S_FILECHKSMS: u32 = 0xf4;
const DEBUG_S_INLINEELINES: u32 = 0xf6;

impl Pdb {
    /// The PDB of a program of one module. What it states and this does not know of is a
    /// panic.
    pub fn read(file: &[u8]) -> Self {
        let streams = Self::streams(file);
        let mut info = ByteReader::at(&streams[INFO], 0);
        assert_eq!((info.u32(), info.u32()), (20_000_404, 0));
        let age = info.u32();
        let id = info.bytes(16).try_into().unwrap();
        let mut pdb = Self {
            id,
            age,
            functions: Vec::new(),
            types: PdbTypes::read(Vec::new()),
            streams,
        };
        pdb.types = PdbTypes::read(pdb.records(TYPES));
        pdb.functions = pdb.module();
        pdb
    }

    /// Where the function `name` starts in the code, as a debugger finds it: by the hash of
    /// its name.
    pub fn find(&self, name: &str) -> Option<u32> {
        let publics = &self.streams[self.stream_at(16)];
        let table_len = u64::from(ByteReader::at(publics, 0).u32());
        let table = ByteReader::at(publics, 28).bytes(table_len);
        let mut record = self.find_in(table, name)?;
        assert_eq!((record.u16(), record.u32()), (S_PUB32, 2));
        let offset = record.u32();
        assert_eq!(record.u16(), 1, "the code's section");

        // The other table finds the function's own symbol, in the module's stream.
        let globals = &self.streams[self.stream_at(12)];
        let mut reference = self.find_in(globals, name).expect("both tables have it");
        assert_eq!((reference.u16(), reference.u32()), (S_PROCREF, 0));
        let at = u64::from(reference.u32());
        assert_eq!(reference.u16(), 1, "the one module");
        let module = &self.streams[self.module_stream()];
        let mut symbol = ByteReader::at(module, at + 2);
        assert_eq!(symbol.u16(), S_GPROC32);
        symbol.skip(28);
        assert_eq!(symbol.u32(), offset);
        Some(offset)
    }

    /// The functions' places in the code by the table a debugger finds one by an address with.
    pub fn addresses(&self) -> Vec<u32> {
        let publics = &self.streams[self.stream_at(16)];
        let mut reader = ByteReader::at(publics, 0);
        let [table_len, map_len] = [(); 2].map(|()| u64::from(reader.u32()));
        let mut map = ByteReader::at(publics, 28 + table_len);
        let addresses = (0..map_len / 4)
            .map(|_| ByteReader::at(self.symbols(), u64::from(map.u32()) + 8).u32())
            .collect();
        assert!(map.is_empty());
        addresses
    }

    /// The headers of the executable's sections.
    pub fn section_headers(&self) -> &[u8] {
        let program = &self.streams[PROGRAM];
        // The numbers of the streams end the program's: the sections' is the sixth of 11.
        let at = program.len() as u64 - 22 + 10;
        &self.streams[usize::from(ByteReader::at(program, at).u16())]
    }

    fn streams(file: &[u8]) -> Vec<Vec<u8>> {
        let mut reader = ByteReader::at(file, 0);
        assert_eq!(
            reader.bytes(32),
            b"Microsoft C/C++ MSF 7.00\r\n\x1aDS\0\0\0"
        );
        let block_size = reader.u32();
        let map = reader.u32();
        let block_count = reader.u32();
        let directory_len = reader.u32();
        reader.skip(4);
        let directory_map = reader.u32();
        assert_eq!(
            file.len() as u64,
            u64::from(block_count) * u64::from(block_size)
        );

        // Each block is of one thing: the header, a map of the free ones, or what is read.
        let mut taken = vec![false; block_count as usize];
        let mut take = |block: u32| {
            assert!(!taken[block as usize], "the block {block} is of two things");
            taken[block as usize] = true;
            let start = u64::from(block) * u64::from(block_size);
            ByteReader::at(file, start).bytes(u64::from(block_size))
        };
        take(0);
        let mut free = Vec::new();
        for first in (0..block_count).step_by(block_size as usize) {
            free.extend_from_slice(take(first + map));
            take(first + 3 - map);
        }
        for block in 0..free.len() * 8 {
            let is_free = (free[block / 8] >> (block % 8)) & 1 == 1;
            assert_eq!(is_free, block >= block_count as usize, "the block {block}");
        }

        let mut read = |places: &mut ByteReader<'_>, len: u32| {
            let mut bytes = Vec::new();
            for _ in 0..len.div_ceil(block_size) {
                bytes.extend_from_slice(take(places.u32()));
            }
            assert!(bytes[len as usize..].iter().all(|&byte| byte == 0));
            bytes.truncate(len as usize);
            bytes
        };
        let places = read(
            &mut ByteReader::at(&directory_map.to_le_bytes(), 0),
            block_size,
        );
        let directory = read(&mut ByteReader::at(&places, 0), directory_len);
        let mut reader = ByteReader::at(&directory, 0);
        let count = reader.u32();
        let lens: Vec<u32> = (0..count).map(|_| reader.u32()).collect();
        let streams = lens.iter().map(|&len| read(&mut reader, len)).collect();
        assert!(reader.is_empty());
        streams
    }

    /// The stream whose number is at an offset of the program's.
    fn stream_at(&self, offset: u64) -> usize {
        usize::from(ByteReader::at(&self.streams[PROGRAM], offset).u16())
    }

    fn symbols(&self) -> &[u8] {
        &self.streams[self.stream_at(20)]
    }

    fn module_stream(&self) -> usize {
        // After the header, the module's place in memory, its code, and its flags.
        self.stream_at(64 + 4 + 28 + 2)
    }

    /// The stream found by its name, through the table of the first.
    fn named(&self, name: &str) -> &[u8] {
        let mut reader = ByteReader::at(&self.streams[INFO], 28);
        let len = u64::from(reader.u32());
        let names = reader.bytes(len);
        let count = reader.u32();
        let places = reader.u32();
        let mut taken = Vec::new();
        for _ in 0..reader.u32() {
            let word = reader.u32();
            taken.extend((0..32).map(|bit| (word >> bit) & 1 == 1));
        }
        assert_eq!(reader.u32(), 0, "no name was removed");
        taken.resize(places as usize, false);
        let entries: Vec<Option<(u32, u32)>> = taken
            .iter()
            .map(|&is_taken| is_taken.then(|| (reader.u32(), reader.u32())))
            .collect();
        assert_eq!(entries.iter().flatten().count(), count as usize);
        let mut place = (hash(name.as_bytes()) & 0xffff) as usize % entries.len();
        while let Some((at, stream)) = entries[place] {
            if ByteReader::at(names, u64::from(at)).text() == name {
                return &self.streams[stream as usize];
            }
            place = (place + 1) % entries.len();
        }
        panic!("no stream is named `{name}`");
    }

    /// A string of `/names`, which its own table of hashes finds too.
    fn string(&self, offset: u32) -> String {
        let mut reader = ByteReader::at(self.named("/names"), 0);
        assert_eq!((reader.u32(), reader.u32()), (0xeffe_effe, 1));
        let len = u64::from(reader.u32());
        let strings = reader.bytes(len);
        let text = ByteReader::at(strings, u64::from(offset)).text();
        let count = reader.u32();
        let places: Vec<u32> = (0..count).map(|_| reader.u32()).collect();
        let mut place = hash(text.as_bytes()) as usize % places.len();
        while places[place] != offset {
            assert_ne!(places[place], 0, "`{text}` is not found");
            place = (place + 1) % places.len();
        }
        String::from(text)
    }

    /// The record of the symbols' stream a hash table finds a name by, after its length.
    fn find_in(&self, table: &[u8], name: &str) -> Option<ByteReader<'_>> {
        const BUCKET_COUNT: u32 = 4096;
        let mut reader = ByteReader::at(table, 0);
        assert_eq!((reader.u32(), reader.u32()), (u32::MAX, 0xf12f_091a));
        let [records_len, buckets_len] = [(); 2].map(|()| u64::from(reader.u32()));
        let records = reader.bytes(records_len);
        let buckets = reader.bytes(buckets_len);
        assert!(reader.is_empty());
        let words = u64::from(BUCKET_COUNT / 32 + 1);
        let mut bitmap = ByteReader::at(buckets, 0);
        let bitmap: Vec<u32> = (0..words).map(|_| bitmap.u32()).collect();

        let bucket = hash(name.as_bytes()) % BUCKET_COUNT;
        let (word, bit) = (bucket as usize / 32, bucket % 32);
        if (bitmap[word] >> bit) & 1 == 0 {
            return None;
        }
        let words_before: u32 = bitmap[..word].iter().map(|word| word.count_ones()).sum();
        let before = u64::from(words_before + (bitmap[word] & ((1 << bit) - 1)).count_ones());
        let mut starts = ByteReader::at(buckets, 4 * words + 4 * before);
        // A record takes 12 bytes in a reader's memory and 8 here.
        let start = u64::from(starts.u32()) / 12 * 8;
        let end = if starts.is_empty() {
            records_len
        } else {
            u64::from(starts.u32()) / 12 * 8
        };
        let mut chain = ByteReader::at(records, start).bytes(end - start);
        while !chain.is_empty() {
            let mut reader = ByteReader::at(chain, 0);
            let at = u64::from(reader.u32() - 1);
            assert_eq!(reader.u32(), 1);
            let record = ByteReader::at(self.symbols(), at + 2);
            // Both kinds have 12 bytes and the name after them.
            if ByteReader::at(self.symbols(), at + 14).text() == name {
                return Some(record);
            }
            chain = &chain[8..];
        }
        None
    }

    fn module(&self) -> Vec<PdbFunction> {
        let program = &self.streams[PROGRAM];
        let mut sizes = ByteReader::at(program, 64 + 4 + 28 + 4);
        let symbols_len = u64::from(sizes.u32());
        assert_eq!(sizes.u32(), 0);
        let lines_len = u64::from(sizes.u32());
        let stream = &self.streams[self.module_stream()];
        assert_eq!(stream.len() as u64, symbols_len + lines_len + 4);

        let mut reader = ByteReader::at(stream, 0);
        assert_eq!(reader.u32(), 4);
        let mut at = 4;
        let mut functions: Vec<PdbFunction> = Vec::new();
        let mut open: Vec<Open> = Vec::new();
        let ids = self.ids();
        let inlinees = self.inlinees(symbols_len, lines_len);
        while at < symbols_len {
            let mut record = ByteReader::at(stream, at);
            let len = u64::from(record.u16());
            assert_eq!((len + 2) % 4, 0);
            let kind = record.u16();
            let mut record = ByteReader::at(record.bytes(len - 2), 0);
            match kind {
                S_OBJNAME | S_COMPILE3 => assert!(open.is_empty()),
                S_END | S_INLINESITE_END => {
                    let closed = open.pop().expect("a symbol is open");
                    assert_eq!(closed.end, at);
                    assert_eq!(kind == S_INLINESITE_END, closed.call.is_some());
                    if let Some(call) = closed.call {
                        match open.iter_mut().rev().find_map(|open| open.call.as_mut()) {
                            Some(above) => above.calls.push(call),
                            None => functions.last_mut().unwrap().calls.push(call),
                        }
                    }
                }
                S_INLINESITE => {
                    let function = functions.last().unwrap();
                    let above = open.last().expect("a function is open");
                    assert_eq!(u64::from(record.u32()), above.at);
                    let end = u64::from(record.u32());
                    let id = record.u32() as usize - 0x1000;
                    let declared = inlinees[id].clone();
                    let code = record.bytes(len - 14);
                    let call = PdbCall {
                        name: ids[id].clone(),
                        lines: Self::lines_of_call(code, function.offset, declared.1),
                        declared,
                        calls: Vec::new(),
                        variables: Vec::new(),
                    };
                    open.push(Open {
                        at,
                        end,
                        known: (0, function.len),
                        call: Some(call),
                    });
                }
                S_BLOCK32 => {
                    let function = functions.last().unwrap();
                    let above = open.last().expect("a function is open");
                    assert_eq!(u64::from(record.u32()), above.at);
                    assert!(above.call.is_none(), "a debugger finds no block of a call");
                    let end = u64::from(record.u32());
                    let len = record.u32();
                    let start = record.u32() - function.offset;
                    assert_eq!((record.u16(), record.text()), (1, ""));
                    let known = (start, start + len);
                    assert!(start < known.1);
                    assert!(above.known.0 <= start && known.1 <= above.known.1);
                    open.push(Open {
                        at,
                        end,
                        known,
                        call: None,
                    });
                }
                S_GPROC32 => {
                    assert!(open.is_empty());
                    assert_eq!(record.u32(), 0);
                    let end = u64::from(record.u32());
                    assert_eq!(record.u32(), 0);
                    let len = record.u32();
                    let body = record.u32();
                    assert_eq!((record.u32(), record.u32()), (len, 0));
                    let offset = record.u32();
                    assert_eq!((record.u16(), record.u8()), (1, 0));
                    functions.push(PdbFunction {
                        name: String::from(record.text()),
                        offset,
                        len,
                        body,
                        lines: None,
                        calls: Vec::new(),
                        variables: Vec::new(),
                    });
                    open.push(Open {
                        at,
                        end,
                        known: (0, len),
                        call: None,
                    });
                }
                S_LOCAL | S_CONSTANT => {
                    let known = open.last().expect("a function is open").known;
                    let ty = self.types.name(record.u32());
                    let (is_param, place) = if kind == S_LOCAL {
                        let flags = record.u16();
                        assert_eq!(flags & !0x101, 0);
                        // It says itself that no record of a place follows.
                        let next = ByteReader::at(stream, at + len + 4).u16();
                        let has_place = (S_DEFRANGE_REGISTER..=S_DEFRANGE_REGISTER_REL)
                            .contains(&next)
                            || next == S_DEFRANGE_REGISTER_REL_INDIR;
                        assert_eq!(flags & 0x100 == 0, has_place);
                        (flags & 1 == 1, PdbPlace::Moves(Vec::new()))
                    } else {
                        (false, PdbPlace::Is(pdb_types::signed_number(&mut record)))
                    };
                    let variable = PdbVariable {
                        name: String::from(record.text()),
                        ty,
                        is_param,
                        known,
                        place,
                    };
                    variables(&mut open, &mut functions).push(variable);
                }
                S_DEFRANGE_REGISTER
                | S_DEFRANGE_SUBFIELD_REGISTER
                | S_DEFRANGE_REGISTER_REL
                | S_DEFRANGE_REGISTER_REL_INDIR => {
                    let place = place(kind, &mut record);
                    let offset = functions.last().unwrap().offset;
                    let mut start = record.u32() - offset;
                    assert_eq!(record.u16(), 1);
                    let end = start + u32::from(record.u16());
                    let variable = variables(&mut open, &mut functions).last_mut().unwrap();
                    let PdbPlace::Moves(places) = &mut variable.place else {
                        panic!("a number is in no place");
                    };
                    let first = start;
                    while !record.is_empty() {
                        let gap = first + u32::from(record.u16());
                        places.push((start, gap, place.clone()));
                        start = gap + u32::from(record.u16());
                    }
                    places.push((start, end, place));
                }
                kind => panic!("the symbol {kind:#x}"),
            }
            at += len + 2;
        }
        assert_eq!(at, symbols_len);
        assert!(open.is_empty());

        let files = self.files(symbols_len, lines_len);
        while at < symbols_len + lines_len {
            let mut part = ByteReader::at(stream, at);
            let kind = part.u32();
            let len = part.u32();
            let mut part = ByteReader::at(part.bytes(u64::from(len)), 0);
            match kind {
                DEBUG_S_FILECHKSMS | DEBUG_S_INLINEELINES => {}
                DEBUG_S_LINES => {
                    let offset = part.u32();
                    let mut functions = functions.iter_mut();
                    let function = functions.find(|function| function.offset == offset);
                    let function = function.expect("lines are of a function");
                    assert_eq!((part.u16(), part.u16()), (1, 0));
                    assert_eq!(part.u32(), function.len);
                    let file = files[part.u32() as usize / 8].clone();
                    let count = part.u32();
                    assert_eq!(part.u32(), 12 + 8 * count);
                    let lines = (0..count).map(|_| {
                        let offset = part.u32();
                        let line = part.u32();
                        assert_eq!(line >> 24, 0x80, "a place to stop, of one line");
                        (offset, line & 0xff_ffff)
                    });
                    function.lines = Some((file, lines.collect()));
                    assert!(part.is_empty());
                }
                kind => panic!("the lines {kind:#x}"),
            }
            at += u64::from(len) + 8;
        }
        functions
    }

    /// The one part of the lines of a kind.
    fn part(&self, kind: u32, symbols_len: u64, lines_len: u64) -> ByteReader<'_> {
        let stream = &self.streams[self.module_stream()];
        let mut lines = ByteReader::at(ByteReader::at(stream, symbols_len).bytes(lines_len), 0);
        while !lines.is_empty() {
            let found = lines.u32();
            let len = u64::from(lines.u32());
            let part = lines.bytes(len);
            if found == kind {
                return ByteReader::at(part, 0);
            }
        }
        panic!("no lines of the kind {kind:#x}");
    }

    fn files(&self, symbols_len: u64, lines_len: u64) -> Vec<String> {
        let mut part = self.part(DEBUG_S_FILECHKSMS, symbols_len, lines_len);
        let mut files = Vec::new();
        while !part.is_empty() {
            files.push(self.string(part.u32()));
            assert_eq!(part.u32(), 0, "no checksum");
        }
        files
    }

    /// The file and the line that declare each function in the place of a call, by its id.
    fn inlinees(&self, symbols_len: u64, lines_len: u64) -> Vec<(String, u32)> {
        let files = self.files(symbols_len, lines_len);
        let mut part = self.part(DEBUG_S_INLINEELINES, symbols_len, lines_len);
        assert_eq!(part.u32(), 0, "each has one file");
        let mut inlinees = Vec::new();
        while !part.is_empty() {
            assert_eq!(part.u32() as usize, 0x1000 + inlinees.len());
            inlinees.push((files[part.u32() as usize / 8].clone(), part.u32()));
        }
        inlinees
    }

    /// The name of each id, each a function's.
    fn ids(&self) -> Vec<String> {
        let ids = self.records(IDS).into_iter();
        ids.map(|(kind, mut record)| {
            assert_eq!((kind, record.u64()), (LF_FUNC_ID, 0));
            String::from(record.text())
        })
        .collect()
    }

    /// The records of the types or of the ids, each its kind and what follows that, which its hash and its place
    /// are stated of.
    fn records(&self, stream: usize) -> Vec<(u16, ByteReader<'_>)> {
        let mut reader = ByteReader::at(&self.streams[stream], 0);
        assert_eq!(
            [(); 3].map(|()| reader.u32()),
            [20_040_203, 56, PdbTypes::FIRST],
            "the header"
        );
        let count = reader.u32() - PdbTypes::FIRST;
        let len = u64::from(reader.u32());
        let hashes = &self.streams[usize::from(reader.u16())];
        assert_eq!((reader.u16(), reader.u32()), (0xffff, 4));
        let buckets = reader.u32();
        let places = [(); 6].map(|()| reader.u32());
        let offsets_len = u32::try_from(hashes.len()).unwrap() - 4 * count;
        let expected = [0, 4 * count, 4 * count, offsets_len];
        assert_eq!(places[..4], expected);
        assert_eq!(places[5], 0, "no changes");
        let mut offsets = ByteReader::at(hashes, u64::from(4 * count));
        let mut hashes = ByteReader::at(hashes, 0);

        let bytes = reader.bytes(len);
        assert!(reader.is_empty());
        let mut at = 0;
        let mut records = Vec::new();
        let mut stated = None;
        while at < len {
            // The first record that starts 8 KiB or more past the one stated last.
            if stated.is_none_or(|stated| at - stated >= 8192) {
                let number = PdbTypes::FIRST + u32::try_from(records.len()).unwrap();
                assert_eq!((offsets.u32(), u64::from(offsets.u32())), (number, at));
                stated = Some(at);
            }
            let mut record = ByteReader::at(bytes, at);
            let record_len = u64::from(record.u16()) + 2;
            assert_eq!(record_len % 4, 0);
            let kind = record.u16();
            let body = ByteReader::at(record.bytes(record_len - 4), 0);
            let whole = ByteReader::at(bytes, at).bytes(record_len);
            // What says what a name holds is found by that.
            let hash = pdb_types::defined_name(kind, body.clone())
                .map_or_else(|| record_hash(whole), |name| hash(name.as_bytes()));
            assert_eq!(hashes.u32(), hash % buckets);
            records.push((kind, body));
            at += record_len;
        }
        assert_eq!((records.len(), offsets.is_empty()), (count as usize, true));
        records
    }

    /// A file that the PDB holds itself, by the one record there is of such.
    pub fn added_file(&self, name: &str) -> &[u8] {
        let bytes = self.named(&format!("/src/files/{name}"));
        let mut header = ByteReader::at(self.named("/src/headerblock"), 0);
        assert_eq!((header.u32(), header.u32()), (19_980_827, 128));
        header.skip(56);
        // One of two places is taken, and none was.
        assert_eq!([(); 3].map(|()| header.u32()), [1, 2, 1]);
        let taken = header.u32();
        assert_eq!(header.u32(), 0);
        let key = header.u32();
        assert_eq!(taken, 1 << (key % 2));
        assert_eq!(self.string(key), name);
        assert_eq!((header.u32(), header.u32()), (40, 19_980_827));
        assert_eq!(header.u32(), record_hash(bytes));
        assert_eq!(header.u32() as usize, bytes.len());
        assert_eq!([(); 3].map(|()| header.u32()), [key, 1, key]);
        bytes
    }

    /// The code of a call by its annotations, for a function that starts at `offset`.
    fn lines_of_call(code: &[u8], mut offset: u32, mut line: u32) -> Vec<(u32, u32, u32)> {
        let mut reader = ByteReader::at(code, 0);
        let mut number = move || {
            if reader.is_empty() {
                return 0;
            }
            let first = u32::from(reader.u8());
            let count = match first {
                0..0x80 => 0,
                0x80..0xc0 => 1,
                _ => 3,
            };
            let kept = if count == 3 { 0x1f } else { 0x7f >> count };
            (0..count).fold(first & kept, |all, _| (all << 8) | u32::from(reader.u8()))
        };
        let signed = |number: u32| {
            let value = (number >> 1).cast_signed();
            if number & 1 == 1 { -value } else { value }
        };
        let mut lines: Vec<(u32, u32, u32)> = Vec::new();
        let mut is_open = false;
        loop {
            let kind = number();
            if kind == 0 {
                assert!(!is_open, "the last line has an end");
                return lines;
            }
            let value = number();
            match kind {
                4 => {
                    offset += value;
                    lines.last_mut().unwrap().1 = offset;
                    is_open = false;
                    continue;
                }
                6 => {
                    line = line.checked_add_signed(signed(value)).unwrap();
                    continue;
                }
                3 => offset += value,
                11 => {
                    offset += value & 0xf;
                    line = line.checked_add_signed(signed(value >> 4)).unwrap();
                }
                _ => panic!("the annotation {kind}"),
            }
            if is_open {
                lines.last_mut().unwrap().1 = offset;
            }
            lines.push((offset, offset, line));
            is_open = true;
        }
    }
}

/// Those of the innermost symbol that is open.
const fn variables<'a>(
    open: &'a mut [Open],
    functions: &'a mut [PdbFunction],
) -> &'a mut Vec<PdbVariable> {
    match &mut open.last_mut().expect("a function is open").call {
        Some(call) => &mut call.variables,
        None => &mut functions.last_mut().unwrap().variables,
    }
}

/// Where a record says a part of a variable is, read up to its code.
fn place(kind: u16, record: &mut ByteReader<'_>) -> String {
    const GENERAL: [&str; 16] = [
        "rax", "rbx", "rcx", "rdx", "rsi", "rdi", "rbp", "rsp", "r8", "r9", "r10", "r11", "r12",
        "r13", "r14", "r15",
    ];
    let register = match record.u16() {
        number @ 328..=343 => String::from(GENERAL[usize::from(number) - 328]),
        number @ 154..=161 => format!("xmm{}", number - 154),
        number @ 252..=259 => format!("xmm{}", number - 244),
        number => panic!("the register {number}"),
    };
    let flags = record.u16();
    let part = |offset: u32| format!("@{offset} ");
    match kind {
        S_DEFRANGE_REGISTER => {
            assert_eq!(flags, 0);
            register
        }
        S_DEFRANGE_SUBFIELD_REGISTER => {
            assert_eq!(flags, 0);
            format!("{}{register}", part(record.u32()))
        }
        _ => {
            let part = if flags == 0 {
                String::new()
            } else {
                assert_eq!(flags & 0xf, 1);
                part(u32::from(flags >> 4))
            };
            let offset = record.u32().cast_signed();
            let at = format!("[{register}{offset:+}]");
            if kind == S_DEFRANGE_REGISTER_REL_INDIR {
                let past = record.u32().cast_signed();
                format!("{part}[{at}{past:+}]")
            } else {
                format!("{part}{at}")
            }
        }
    }
}

/// The hash of a record of a type or an id: CRC-32 from zero, its bits as they end.
fn record_hash(record: &[u8]) -> u32 {
    record.iter().fold(0, |hash, &byte| {
        (0..8).fold(hash ^ u32::from(byte), |hash, _| {
            (hash >> 1) ^ (0xedb8_8320 * (hash & 1))
        })
    })
}

/// The hash of a name every table of a PDB takes.
fn hash(name: &[u8]) -> u32 {
    let mut reader = ByteReader::at(name, 0);
    let mut hash = 0;
    for _ in 0..name.len() / 4 {
        hash ^= reader.u32();
    }
    if name.len() % 4 >= 2 {
        hash ^= u32::from(reader.u16());
    }
    if !reader.is_empty() {
        hash ^= u32::from(reader.u8());
    }
    hash |= 0x2020_2020;
    hash ^= hash >> 11;
    hash ^ (hash >> 16)
}
