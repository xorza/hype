use crate::byte_reader::ByteReader;

/// What the loader of an ELF executable reads, found as it finds it: by the segments, and by no section.
#[derive(Debug, PartialEq, Eq)]
pub struct Dynamic {
    /// The path of the loader.
    pub loader: String,
    /// The libraries, in the order they are searched.
    pub libraries: Vec<String>,
    /// The name of each function, and the address of the eight bytes the loader fills with where that is.
    pub functions: Vec<(String, u64)>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Segment {
    kind: u32,
    flags: u32,
    offset: u64,
    addr: u64,
    file_len: u64,
    memory_len: u64,
}

impl Dynamic {
    /// `None` for an executable that is static.
    pub fn read(file: &[u8]) -> Option<Self> {
        const PT_LOAD: u32 = 1;
        const PT_DYNAMIC: u32 = 2;
        const PT_INTERP: u32 = 3;
        const PT_PHDR: u32 = 6;
        const PT_GNU_RELRO: u32 = 0x6474_e552;
        const WRITABLE: u32 = 6;
        /// The largest page a kernel runs.
        const PAGE: u64 = 0x1_0000;

        let is_x86_64 = match ByteReader::at(file, 18).u16() {
            62 => true,
            183 => false,
            machine => panic!("{machine} is no machine the compiler builds for"),
        };
        let headers = ByteReader::at(file, 32).u64();
        let count = u64::from(ByteReader::at(file, 56).u16());
        let segments: Vec<_> = (0..count)
            .map(|nth| {
                let mut reader = ByteReader::at(file, headers + 56 * nth);
                let [kind, flags] = [(); 2].map(|()| reader.u32());
                let [offset, addr, _, file_len, memory_len] = [(); 5].map(|()| reader.u64());
                Segment {
                    kind,
                    flags,
                    offset,
                    addr,
                    file_len,
                    memory_len,
                }
            })
            .collect();
        let of = |kind| segments.iter().find(|segment| segment.kind == kind);
        let Some(loader) = of(PT_INTERP) else {
            assert!(of(PT_DYNAMIC).is_none());
            return None;
        };
        // By where its headers are and where the file has them, the loader learns how far it was moved.
        assert_eq!(
            segments[0],
            Segment {
                kind: PT_PHDR,
                flags: 4,
                offset: headers,
                addr: headers,
                file_len: 56 * count,
                memory_len: 56 * count,
            }
        );
        let loaded: Vec<_> = segments.iter().filter(|it| it.kind == PT_LOAD).collect();
        for pair in loaded.windows(2) {
            let end = pair[0].addr + pair[0].memory_len;
            assert!(end.next_multiple_of(PAGE) <= pair[1].addr / PAGE * PAGE);
        }
        let at = |addr: u64| {
            let holds = |it: &&&Segment| (it.addr..it.addr + it.file_len).contains(&addr);
            let segment = loaded.iter().find(holds).unwrap();
            ByteReader::at(file, segment.offset + addr - segment.addr)
        };
        let entries = of(PT_DYNAMIC).unwrap();
        // What the loader writes is mapped for it to, and whole pages of it are made read-only.
        let protected = of(PT_GNU_RELRO).unwrap();
        let end = protected.addr + protected.memory_len;
        assert_eq!(end % PAGE, 0);
        let mapped = loaded.iter().find(|it| it.addr == protected.addr).unwrap();
        assert_eq!(
            (mapped.memory_len, mapped.flags),
            (protected.memory_len, WRITABLE)
        );
        let is_protected = |addr: u64| (protected.addr..end).contains(&addr);
        assert!(is_protected(entries.addr));

        let mut reader = at(entries.addr);
        let mut libraries = Vec::new();
        let mut known = [0; 12];
        for nth in 1.. {
            let [tag, value] = [(); 2].map(|()| reader.u64());
            match tag {
                0 => {
                    assert_eq!(16 * nth, entries.file_len);
                    break;
                }
                1 => libraries.push(value),
                // For a debugger.
                21 => assert_eq!(value, 0),
                // That it is no library.
                0x6fff_fffb => assert_eq!(value, 0x0800_0000),
                _ => known[usize::try_from(tag).unwrap()] = value,
            }
        }
        let [
            _,
            _,
            _,
            _,
            hash,
            names,
            symbols,
            relocations,
            relocations_len,
            relocation_len,
            _,
            symbol_len,
        ] = known;
        assert_eq!((relocation_len, symbol_len), (24, 24));
        let name = |offset: u64| String::from(at(names + offset).text());
        let functions: Vec<_> = (0..relocations_len / relocation_len)
            .map(|nth| {
                let mut relocation = at(relocations + 24 * nth);
                let slot = relocation.u64();
                assert!(is_protected(slot));
                assert_eq!(at(slot).u64(), 0);
                // The address of the symbol.
                assert_eq!(relocation.u32(), if is_x86_64 { 6 } else { 1025 });
                let mut symbol = at(symbols + 24 * u64::from(relocation.u32()));
                assert_eq!(relocation.u64(), 0);
                let name = name(u64::from(symbol.u32()));
                // A global function, of no section, address or size.
                assert_eq!((symbol.u32(), symbol.u64(), symbol.u64()), (0x12, 0, 0));
                (name, slot)
            })
            .collect();
        // One list with nothing in it, of every symbol and the null one.
        let mut hash = at(hash);
        let [lists, symbol_count, first] = [(); 3].map(|()| hash.u32());
        assert_eq!((lists, first), (1, 0));
        assert_eq!(u64::from(symbol_count), functions.len() as u64 + 1);
        Some(Self {
            loader: String::from(ByteReader::at(file, loader.offset).text()),
            libraries: libraries.into_iter().map(name).collect(),
            functions,
        })
    }
}
