use alloc::string::String;
use alloc::vec::Vec;
use core::ops::Range;

use collections::{Id, Table, index};
use target::{Arch, Os, Target};

use crate::elf;
use crate::error::LinkError;
use crate::file;
use crate::macho;
use crate::pe;
use crate::relocation::{DataRelocation, DataTarget, Relocation, SymbolRef};

pub type FunctionId = Id<Function>;
pub type DatumId = Id<Datum>;
pub type ImportId = Id<Import>;

/// What a backend made of a program: all its code in one buffer and all its data in another,
/// a function or a datum a run of one, and the places the linker fills with an address.
#[derive(Debug, Default)]
pub struct Object {
    pub(crate) code: Vec<u8>,
    /// The first is where the program starts.
    pub(crate) functions: Table<Function>,
    pub(crate) data: Vec<u8>,
    pub(crate) datums: Table<Datum>,
    /// What the system's library holds for the program, found by name as it is loaded.
    pub(crate) imports: Table<Import>,
    pub(crate) relocations: Vec<Relocation>,
    pub(crate) data_relocations: Vec<DataRelocation>,
    /// The names of the functions and the imports, one after another.
    pub(crate) names: String,
}

/// A run of an object's code, which a symbol of the executable names.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Function {
    pub(crate) code: Range<u32>,
    pub(crate) name: Range<u32>,
}

/// A run of an object's data.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Datum {
    pub(crate) bytes: Range<u32>,
    pub(crate) align: u32,
    pub(crate) kind: DatumKind,
}

/// Whether the loader maps a datum so the program can write to it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DatumKind {
    ReadOnly,
    /// Read-only as the program runs, and holding addresses, which the loader changes where it
    /// places the image elsewhere than it was linked for.
    Addresses,
    Writable,
}

/// A function of the system's library, `libSystem` on macOS and `kernel32.dll` on Windows,
/// which the loader finds by its name and whose address it writes to eight bytes of the
/// executable: a [`SymbolRef::Import`] is the address of those.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Import {
    pub(crate) name: Range<u32>,
}

/// The datums of one kind, one after another, each at its alignment.
#[derive(Debug, Default)]
pub(crate) struct Data {
    pub(crate) bytes: Vec<u8>,
    /// The largest of its datums' alignments.
    pub(crate) align: u64,
}

/// An object's data as an executable holds it.
#[derive(Debug, Default)]
pub(crate) struct DataLayout {
    pub(crate) read_only: Data,
    pub(crate) addresses: Data,
    pub(crate) writable: Data,
    /// Where each datum starts in the data of its kind, by the datum's index.
    pub(crate) offsets: Vec<u64>,
    /// Where each address is in the data of [`DatumKind::Addresses`], in order.
    pub(crate) address_places: Vec<u64>,
}

impl DataLayout {
    pub(crate) const fn data(&self, kind: DatumKind) -> &Data {
        match kind {
            DatumKind::ReadOnly => &self.read_only,
            DatumKind::Addresses => &self.addresses,
            DatumKind::Writable => &self.writable,
        }
    }

    const fn data_mut(&mut self, kind: DatumKind) -> &mut Data {
        match kind {
            DatumKind::ReadOnly => &mut self.read_only,
            DatumKind::Addresses => &mut self.addresses,
            DatumKind::Writable => &mut self.writable,
        }
    }
}

impl Object {
    /// The largest alignment of a datum: what every format keeps as it loads a program.
    /// A Mach-O one is placed by pages of 16 KiB.
    pub const ALIGN_MAX: u32 = macho::PAGE_SIZE;

    /// Adds a function after the others; the first added is where the program starts. A
    /// relocation may name one before it is added, by the id it will have: they count from 0
    /// in the order added.
    pub fn add_function(&mut self, name: &str, code: &[u8]) -> FunctionId {
        let code = Self::append(&mut self.code, code);
        let name = self.name(name);
        self.functions.push(Function { code, name })
    }

    /// Adds a function of the system's library, by the name C has it under: one no import
    /// added before has.
    pub fn add_import(&mut self, name: &str) -> ImportId {
        debug_assert!(
            self.imports
                .iter()
                .all(|import| self.text(&import.name) != name),
            "`{name}` is imported once"
        );
        let name = self.name(name);
        self.imports.push(Import { name })
    }

    fn name(&mut self, name: &str) -> Range<u32> {
        let start = index::from_usize(self.names.len());
        self.names.push_str(name);
        start..index::from_usize(self.names.len())
    }

    /// A name of a function or of an import.
    pub(crate) fn text(&self, name: &Range<u32>) -> &str {
        &self.names[index::to_usize(name.start)..index::to_usize(name.end)]
    }

    /// Adds a datum, which starts at a multiple of `align`, a power of two no larger than
    /// [`ALIGN_MAX`](Self::ALIGN_MAX).
    pub fn add_datum(&mut self, bytes: &[u8], align: u32, kind: DatumKind) -> DatumId {
        assert!(align.is_power_of_two(), "an alignment is a power of two");
        assert!(
            align <= Self::ALIGN_MAX,
            "a datum aligns to a segment at most"
        );
        let bytes = Self::append(&mut self.data, bytes);
        self.datums.push(Datum { bytes, align, kind })
    }

    /// Adds a place the linker fills in. Its offset is in the object's code, so of an
    /// instruction of a function at [`code_len`](Self::code_len) when the function is added.
    pub fn add_relocation(&mut self, relocation: Relocation) {
        self.relocations.push(relocation);
    }

    /// Adds bytes of a datum the linker fills in: of one added before, inside it.
    pub fn add_data_relocation(&mut self, relocation: DataRelocation) {
        let Datum { bytes, align, kind } = &self.datums[relocation.datum];
        if let DataTarget::Address { .. } = relocation.target {
            assert_eq!(*kind, DatumKind::Addresses, "a datum says it holds one");
            assert_eq!(align % 8, 0, "an address is at a multiple of 8");
            assert_eq!(relocation.offset % 8, 0, "an address is at a multiple of 8");
        }
        let end = u64::from(relocation.offset) + u64::from(relocation.target.size());
        assert!(
            end <= u64::from(bytes.end - bytes.start),
            "a datum holds the bytes filled in"
        );
        self.data_relocations.push(relocation);
    }

    /// How many bytes of code the functions added so far have: where the next one starts.
    pub fn code_len(&self) -> u32 {
        index::from_usize(self.code.len())
    }

    fn append(buffer: &mut Vec<u8>, bytes: &[u8]) -> Range<u32> {
        let start = index::from_usize(buffer.len());
        buffer.extend_from_slice(bytes);
        start..index::from_usize(buffer.len())
    }

    /// The executable for `target`, which starts at the first function. Its code
    /// is of the target's architecture, which nothing here can see, and an object for Linux
    /// has no import: its executable is static.
    pub fn link(&self, target: Target) -> Result<Vec<u8>, LinkError> {
        assert!(!self.functions.is_empty(), "a program starts at a function");
        match target {
            Target {
                arch,
                os: Os::Linux,
            } => {
                assert!(
                    self.imports.is_empty(),
                    "a static executable imports nothing"
                );
                elf::link(self, arch)
            }
            Target {
                arch: Arch::Aarch64,
                os: Os::Macos,
            } => macho::link(self),
            Target {
                arch: Arch::X86_64,
                os: Os::Windows,
            } => pe::link(self),
            _ => Err(LinkError::Unsupported(target)),
        }
    }

    /// The datums gathered by kind, in the order added.
    pub(crate) fn lay_out_data(&self) -> DataLayout {
        let mut layout = DataLayout::default();
        layout.offsets.reserve(index::to_usize(self.datums.len()));
        for datum in &self.datums {
            let data = match datum.kind {
                DatumKind::ReadOnly => &mut layout.read_only,
                DatumKind::Addresses => &mut layout.addresses,
                DatumKind::Writable => &mut layout.writable,
            };
            let align = index::to_usize(datum.align);
            data.bytes
                .resize(data.bytes.len().next_multiple_of(align), 0);
            layout.offsets.push(file::len(&data.bytes));
            let bytes = index::to_usize(datum.bytes.start)..index::to_usize(datum.bytes.end);
            data.bytes.extend_from_slice(&self.data[bytes]);
            data.align = data.align.max(u64::from(datum.align));
        }
        for relocation in &self.data_relocations {
            if let DataTarget::Address { .. } = relocation.target {
                let start = layout.offsets[index::to_usize(relocation.datum.index())];
                let place = start + u64::from(relocation.offset);
                layout.address_places.push(place);
            }
        }
        layout.address_places.sort_unstable();
        layout
    }

    /// Fills in every place of the data. `text` is where the code starts in memory, and `data`
    /// where the data of a kind does.
    pub(crate) fn patch_data(
        &self,
        layout: &mut DataLayout,
        text: u64,
        data: impl Fn(DatumKind) -> u64,
    ) -> Result<(), LinkError> {
        let start_of = |layout: &DataLayout, datum: DatumId| {
            data(self.datums[datum].kind) + layout.offsets[index::to_usize(datum.index())]
        };
        for relocation in &self.data_relocations {
            let kind = self.datums[relocation.datum].kind;
            let start = layout.offsets[index::to_usize(relocation.datum.index())];
            let at = usize::try_from(start + u64::from(relocation.offset))
                .expect("a datum's bytes are in memory");
            let target = match relocation.target {
                DataTarget::Distance(function) => {
                    text + u64::from(self.functions[function].code.start)
                }
                DataTarget::DatumDistance(datum) => start_of(layout, datum),
                DataTarget::Address { datum, offset } => {
                    let target = start_of(layout, datum) + u64::from(offset);
                    let bytes = &mut layout.data_mut(kind).bytes[at..at + 8];
                    bytes.copy_from_slice(&target.to_le_bytes());
                    continue;
                }
            };
            // Both are addresses of one executable, far below 2^63.
            let distance = target.cast_signed() - (data(kind) + start).cast_signed();
            let distance = i32::try_from(distance).map_err(|_| LinkError::TooLarge)?;
            let bytes = &mut layout.data_mut(kind).bytes[at..at + 4];
            bytes.copy_from_slice(&distance.to_le_bytes());
        }
        Ok(())
    }

    /// The code with every address in it. `text` is where the code starts in memory, and
    /// `datum` and `import` give where a datum and the eight bytes of an import are.
    pub(crate) fn patched_code(
        &self,
        text: u64,
        datum: impl Fn(DatumId) -> u64,
        import: impl Fn(ImportId) -> u64,
    ) -> Result<Vec<u8>, LinkError> {
        let mut code = self.code.clone();
        for relocation in &self.relocations {
            let target = match relocation.target {
                SymbolRef::Function(function) => {
                    text + u64::from(self.functions[function].code.start)
                }
                SymbolRef::Datum(id) => datum(id),
                SymbolRef::Import(id) => import(id),
            };
            let at = index::to_usize(relocation.offset);
            let instruction = code.get_mut(at..at + 4);
            let instruction: &mut [u8; 4] = instruction
                .and_then(|bytes| bytes.try_into().ok())
                .expect("a relocation is of an instruction of the object");
            let place = text + u64::from(relocation.offset);
            let patched = relocation
                .kind
                .patch(u32::from_le_bytes(*instruction), place, target)?;
            *instruction = patched.to_le_bytes();
        }
        Ok(code)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// `ret`.
    const RET: [u8; 4] = [0xc0, 0x03, 0x5f, 0xd6];

    #[test]
    fn an_executable_is_of_the_format_of_its_target() {
        let mut object = Object::default();
        // What a function of a PE file starts with.
        object.add_function("start", &[0x55, 0x48, 0x89, 0xe5]);
        for arch in [Arch::Aarch64, Arch::X86_64] {
            for os in [Os::Linux, Os::Macos, Os::Windows] {
                let target = Target { arch, os };
                let start: &[u8] = match (arch, os) {
                    (_, Os::Linux) => b"\x7fELF",
                    (Arch::Aarch64, Os::Macos) => &[0xcf, 0xfa, 0xed, 0xfe],
                    (Arch::X86_64, Os::Windows) => b"MZ\0\0",
                    _ => {
                        assert_eq!(object.link(target), Err(LinkError::Unsupported(target)));
                        continue;
                    }
                };
                assert_eq!(object.link(target).unwrap()[..4], *start, "{target}");
            }
        }
    }

    #[test]
    #[should_panic(expected = "a static executable imports nothing")]
    fn an_object_with_an_import_is_none_for_linux() {
        let mut object = Object::default();
        object.add_function("start", &RET);
        object.add_import("write");
        let linux = Target {
            arch: Arch::Aarch64,
            os: Os::Linux,
        };
        drop(object.link(linux));
    }
}
