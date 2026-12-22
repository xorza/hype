use alloc::string::String;
use alloc::vec;
use alloc::vec::Vec;
use core::fmt::Write;

use hype_collections::{Id, IndexMap, index};
use hype_link::{
    DataRelocation, DatumId, DatumKind, FunctionId, ImportId, Object, Row, SourceId, SourcePlace,
    SymbolRef,
};
use hype_sema::{GlobalId, InstanceId, Intrinsic, PanicKind, Program, VTableId};
use hype_source::{FileId, Location};

use crate::error::CodegenError;
use crate::rows::CodeRow;
use crate::system::System;

/// What the program's code names: its functions, each with the id the object gives it, in
/// the order they were first named, which is the order they are written in; the lines its
/// panics print; the text of its string literals; and the bytes of its comptime values. A
/// function is written because one before it names it, so the object
/// holds what `main` reaches and nothing else.
#[derive(Debug, Default)]
pub(crate) struct Symbols {
    pub(crate) object: Object,
    functions: IndexMap<Item, FunctionId>,
    /// The functions named, in the order they were.
    queue: Vec<Item>,
    /// How many of them the object holds: the first ones.
    written: usize,
    lines: IndexMap<(PanicKind, FileId, u32), Text>,
    texts: IndexMap<Id<str>, Text>,
    /// The bytes of each comptime value a body copies.
    globals: IndexMap<GlobalId, DatumId>,
    /// The table of each type a body makes a `dyn` of.
    tables: IndexMap<VTableId, DatumId>,
    /// The block the library's heap keeps its state in, where a call of the heap is
    /// written.
    heap_state: Option<DatumId>,
    /// The words the program's start writes, `start_data`'s.
    start_data: Option<DatumId>,
    /// The functions of the system's library the code calls, by their names.
    imports: IndexMap<String, ImportId>,
    /// The files the functions are written in.
    sources: IndexMap<FileId, SourceId>,
    /// A buffer for a line and for a name.
    text: String,
}

/// A function of the executable.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub(crate) enum Item {
    /// Where the program starts: it calls `main` and ends the program.
    Start,
    /// What a failed check calls.
    Panic,
    /// Where macOS and Windows start a thread: it calls the library's `runtime_thread`, this
    /// instance.
    ThreadEntry(InstanceId),
    /// What `heap_alloc` or `heap_free` calls: the library's `runtime_alloc` or
    /// `runtime_free`, this instance, given the runtime's block before the call's arguments.
    Heap(InstanceId),
    /// An instance of a function with a body.
    Instance(InstanceId),
}

/// A function of the system's C library the runtime calls.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub(crate) enum Import {
    /// `write(fd, bytes, len)`
    Write,
    /// `_exit(status)`: the program ends at once.
    Exit,
}

impl Import {
    /// The name C has it under.
    pub(crate) const fn name(self) -> &'static str {
        match self {
            Self::Write => "write",
            Self::Exit => "_exit",
        }
    }
}

/// Text as data of the executable: a line a panic prints, or a string literal's.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Text {
    pub(crate) datum: DatumId,
    /// Its bytes.
    pub(crate) len: u32,
}

impl Symbols {
    /// The bytes of a slot of a table.
    pub(crate) const SLOT_SIZE: u32 = 4;

    /// Where a table holds the size of its type, and where the alignment, eight bytes each.
    pub(crate) const SIZE: u64 = 0;
    pub(crate) const ALIGN: u64 = 8;

    /// Where a table's slots begin.
    pub(crate) const SLOTS: u32 = 16;

    /// The id a function has in the object, or will have when it is written.
    pub(crate) fn function(&mut self, item: Item) -> FunctionId {
        if let Some(&id) = self.functions.get(&item) {
            return id;
        }
        let id = FunctionId::new(self.functions.len());
        self.functions.insert(item, id);
        self.queue.push(item);
        id
    }

    /// What a call of `callee` on `system` reaches: its own function, or for an external
    /// function the one of the system's library, which a program for Linux links none of.
    pub(crate) fn callee(
        &mut self,
        program: &Program,
        callee: InstanceId,
        system: System,
    ) -> Result<SymbolRef, CodegenError> {
        if let Some(intrinsic) = program.intrinsic_of(callee) {
            let runtime = Self::runtime(program, callee, intrinsic)?;
            // The heap's functions are given the runtime's block too.
            let item = match intrinsic {
                Intrinsic::HeapAlloc | Intrinsic::HeapFree => Item::Heap(runtime),
                _ => Item::Instance(runtime),
            };
            return Ok(SymbolRef::Function(self.function(item)));
        }
        if !program.is_extern(callee) {
            return Ok(SymbolRef::Function(self.function(Item::Instance(callee))));
        }
        let callee = program.instance(callee).def;
        match system {
            System::Macos | System::Windows => {
                Ok(SymbolRef::Import(self.import(program.name(callee))))
            }
            System::Linux => Err(CodegenError::NoExtern { callee }),
        }
    }

    /// The library's function that `intrinsic`, which `callee` is, runs.
    pub(crate) fn runtime(
        program: &Program,
        callee: InstanceId,
        intrinsic: Intrinsic,
    ) -> Result<InstanceId, CodegenError> {
        let runtime = program.runtime_function(intrinsic);
        runtime.ok_or_else(|| CodegenError::NoRuntime {
            callee: program.instance(callee).def,
        })
    }

    /// The function of the system's library of the name C has it under: imported once,
    /// however many calls name it.
    pub(crate) fn import(&mut self, name: &str) -> ImportId {
        let name = String::from(name);
        if let Some(&id) = self.imports.get(&name) {
            return id;
        }
        let id = self.object.add_import(&name);
        self.imports.insert(name, id);
        id
    }

    /// The first function named that the object does not hold yet, where there is one.
    pub(crate) fn next(&self) -> Option<Item> {
        self.queue.get(self.written).copied()
    }

    /// Adds the code of the next function named, under the name it has in the
    /// executable's symbols.
    pub(crate) fn add(&mut self, program: &Program, item: Item, code: &[u8]) {
        self.text.clear();
        match item {
            Item::Start => self.text.push_str("_start"),
            Item::Panic => self.text.push_str("panic"),
            Item::ThreadEntry(_) => self.text.push_str("thread"),
            Item::Heap(runtime) => {
                let path = program.instance_path(runtime);
                write!(self.text, "heap.{path}").expect("a `String` takes it");
            }
            Item::Instance(instance) => {
                let path = program.instance_path(instance);
                write!(self.text, "{path}").expect("a `String` takes it");
            }
        }
        assert_eq!(Some(item), self.next(), "written in the order named");
        let id = self.object.add_function(&self.text, code);
        debug_assert_eq!(Some(&id), self.functions.get(&item));
        self.written += 1;
    }

    /// Adds where the code of the next function named was written, before it.
    pub(crate) fn add_rows(&mut self, program: &Program, item: Item, rows: &[CodeRow]) {
        let start = self.object.code_len();
        let Item::Instance(instance) = item else {
            debug_assert!(rows.is_empty(), "the runtime is in no source file");
            self.object.add_row(Row {
                offset: start,
                place: None,
                is_prologue_end: false,
            });
            return;
        };
        let file = program.def_location(program.instance(instance).def).file;
        let source = self.source(program, file);
        for (nth, row) in rows.iter().enumerate() {
            let at = program.files()[file].line_col(row.source);
            self.object.add_row(Row {
                offset: start + row.at,
                place: Some(SourcePlace {
                    source,
                    line: at.line + 1,
                    col: at.col + 1,
                }),
                is_prologue_end: nth == 1,
            });
        }
    }

    fn source(&mut self, program: &Program, file: FileId) -> SourceId {
        if let Some(&source) = self.sources.get(&file) {
            return source;
        }
        self.text.clear();
        write!(self.text, "{}", program.run_file(file)).expect("a `String` takes it");
        let source = self.object.add_source(&self.text);
        self.sources.insert(file, source);
        source
    }

    /// The line a panic of a kind at a place prints: one datum, however many checks print
    /// it.
    pub(crate) fn panic_line(&mut self, program: &Program, kind: PanicKind, at: Location) -> Text {
        let key = (kind, at.file, at.span.start());
        if let Some(&line) = self.lines.get(&key) {
            return line;
        }
        self.text.clear();
        writeln!(self.text, "{}", program.panic_line(kind, at)).expect("a `String` takes it");
        let line = Self::add_text(&mut self.object, &self.text);
        self.lines.insert(key, line);
        line
    }

    /// The text of a string literal: one datum, however many places name it.
    pub(crate) fn text(&mut self, program: &Program, text: Id<str>) -> Text {
        if let Some(&datum) = self.texts.get(&text) {
            return datum;
        }
        let datum = Self::add_text(&mut self.object, program.text(text));
        self.texts.insert(text, datum);
        datum
    }

    /// The bytes a `comptime` binding computed: one datum, however many places name it.
    pub(crate) fn global(&mut self, program: &Program, global: GlobalId) -> DatumId {
        if let Some(&datum) = self.globals.get(&global) {
            return datum;
        }
        let (ty, bytes) = program.global(global);
        let align = program
            .layout(ty)
            .expect("a comptime value's type is no error")
            .align;
        // A power of two no larger than a value's size, which fits a `u32`.
        let align = u32::try_from(align).expect("an alignment fits a `u32`");
        let datum = self.object.add_datum(bytes, align, DatumKind::ReadOnly);
        self.globals.insert(global, datum);
        datum
    }

    /// The table of a `dyn` or a `fn`: the size and the alignment of the type it is made of,
    /// then four bytes a slot, each the distance from the table's start to the function it
    /// calls, which a call adds to the table's address. One datum, however many places make it.
    pub(crate) fn table(&mut self, program: &Program, table: VTableId) -> DatumId {
        if let Some(&datum) = self.tables.get(&table) {
            return datum;
        }
        let instances = program.vtable_instances(table);
        let layout = program
            .layout(program.vtable_ty(table))
            .expect("a type a table is of has its layout");
        let size = Self::SLOTS + index::from_usize(instances.len()) * Self::SLOT_SIZE;
        let mut bytes = Vec::with_capacity(index::to_usize(size));
        bytes.extend_from_slice(&layout.size.to_le_bytes());
        bytes.extend_from_slice(&layout.align.to_le_bytes());
        bytes.resize(index::to_usize(size), 0);
        let datum = self.object.add_datum(&bytes, 8, DatumKind::ReadOnly);
        for (nth, &instance) in (0..).zip(instances) {
            let target = self.function(Item::Instance(instance));
            self.object.add_data_relocation(DataRelocation {
                datum,
                offset: Self::SLOTS + nth * Self::SLOT_SIZE,
                target,
            });
        }
        self.tables.insert(table, datum);
        datum
    }

    /// The block of the library's heap, of the type `runtime`, `runtime_alloc` or
    /// `runtime_free`, takes a `*mut` to first: every byte zero as the program starts, the
    /// one state the library declares so. One datum, however many calls name it.
    pub(crate) fn heap_state(&mut self, program: &Program, runtime: InstanceId) -> DatumId {
        if let Some(datum) = self.heap_state {
            return datum;
        }
        let (params, _) = program.signature_types(runtime);
        let state = program.pointee(params[0]);
        let layout = program
            .layout(state)
            .expect("the heap's state is a struct with no error");
        let size = usize::try_from(layout.size).expect("a struct's size fits a `usize`");
        let align = u32::try_from(layout.align).expect("an alignment fits a `u32`");
        let datum = self
            .object
            .add_datum(&vec![0; size], align, DatumKind::Writable);
        self.heap_state = Some(datum);
        datum
    }

    /// The words `start_data` gives, every byte zero as the program starts.
    pub(crate) fn start_data(&mut self) -> DatumId {
        let words = [0; 8 * Intrinsic::START_WORDS as usize];
        *self
            .start_data
            .get_or_insert_with(|| self.object.add_datum(&words, 8, DatumKind::Writable))
    }

    fn add_text(object: &mut Object, text: &str) -> Text {
        Text {
            datum: object.add_datum(text.as_bytes(), 1, DatumKind::ReadOnly),
            len: index::from_usize(text.len()),
        }
    }
}
