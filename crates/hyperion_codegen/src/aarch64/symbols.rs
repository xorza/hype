use alloc::string::String;
use alloc::vec::Vec;
use core::fmt::Write;

use hyperion_collections::{IndexMap, index};
use hyperion_link::{DatumId, DatumKind, FunctionId, ImportId, Object};
use hyperion_sema::{DefId, PanicKind, Program, Repr, Scalar};
use hyperion_source::{FileId, Location};
use hyperion_syntax::{BitWidth, IntType, Signedness};

use crate::error::CodegenError;

/// What the program's code names: its functions, each with the id the object gives it, in
/// the order they were first named, which is the order they are written in; and the lines
/// its panics print. A function is written because one before it names it, so the object
/// holds what `main` reaches and nothing else.
#[derive(Debug, Default)]
pub(crate) struct Symbols {
    pub(crate) object: Object,
    functions: IndexMap<Item, FunctionId>,
    /// The functions named, in the order they were.
    queue: Vec<Item>,
    /// How many of them the object holds: the first ones.
    written: usize,
    lines: IndexMap<(PanicKind, FileId, u32), PanicLine>,
    /// The functions of the system's library the code calls.
    imports: IndexMap<Import, ImportId>,
    /// A buffer for a line and for a name.
    text: String,
}

/// A function of the executable.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub(crate) enum Item {
    /// Where the program starts: it calls `main` and ends the program.
    Start,
    /// What a failed check jumps to.
    Panic,
    /// `extern fn debug_i64(x: i64)`, which prints a number until a library can.
    DebugI64,
    /// A function with a body.
    Def(DefId),
}

/// A function of the system's C library.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub(crate) enum Import {
    /// `write(fd, bytes, len)`
    Write,
    /// `_exit(status)`: the program ends at once.
    Exit,
}

impl Import {
    /// The name C has it under.
    const fn name(self) -> &'static str {
        match self {
            Self::Write => "write",
            Self::Exit => "_exit",
        }
    }
}

/// The line a panic prints, as data of the executable.
#[derive(Debug, Clone, Copy)]
pub(crate) struct PanicLine {
    pub(crate) datum: DatumId,
    /// Its bytes.
    pub(crate) len: u32,
}

impl Symbols {
    const I64: IntType = IntType::Bits {
        signedness: Signedness::Signed,
        width: BitWidth::new(64).unwrap(),
    };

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

    /// The function a call of `callee` reaches: its own, or for an `extern fn` the one of
    /// its name and types that the compiler provides.
    pub(crate) fn callee(
        &mut self,
        program: &Program,
        callee: DefId,
    ) -> Result<FunctionId, CodegenError> {
        if !program.is_extern(callee) {
            return Ok(self.function(Item::Def(callee)));
        }
        let (params, ret) = program.signature_types(callee);
        let takes_i64 = matches!(
            params,
            &[param] if program.repr(param) == Repr::Scalar(Scalar::Int(Self::I64))
        );
        let returns_unit = program.repr(ret) == Repr::Scalar(Scalar::Unit);
        let is_debug_i64 = program.name(callee) == "debug_i64"
            && takes_i64
            && returns_unit
            && !program.is_never(ret);
        if !is_debug_i64 {
            return Err(CodegenError::NoExtern { callee });
        }
        Ok(self.function(Item::DebugI64))
    }

    /// A function of the system's library: imported once, however many calls name it.
    pub(crate) fn import(&mut self, import: Import) -> ImportId {
        if let Some(&id) = self.imports.get(&import) {
            return id;
        }
        let id = self.object.add_import(import.name());
        self.imports.insert(import, id);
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
            Item::DebugI64 => self.text.push_str("debug_i64"),
            Item::Def(def) => {
                write!(self.text, "{}", program.def_path(def)).expect("a `String` takes it");
            }
        }
        assert_eq!(Some(item), self.next(), "written in the order named");
        let id = self.object.add_function(&self.text, code);
        debug_assert_eq!(Some(&id), self.functions.get(&item));
        self.written += 1;
    }

    /// The line a panic of a kind at a place prints: one datum, however many checks print
    /// it.
    pub(crate) fn panic_line(
        &mut self,
        program: &Program,
        kind: PanicKind,
        at: Location,
    ) -> PanicLine {
        let key = (kind, at.file, at.span.start());
        if let Some(&line) = self.lines.get(&key) {
            return line;
        }
        self.text.clear();
        writeln!(self.text, "{}", program.panic_line(kind, at)).expect("a `String` takes it");
        let line = PanicLine {
            datum: self
                .object
                .add_datum(self.text.as_bytes(), 1, DatumKind::ReadOnly),
            len: index::from_usize(self.text.len()),
        };
        self.lines.insert(key, line);
        line
    }
}
