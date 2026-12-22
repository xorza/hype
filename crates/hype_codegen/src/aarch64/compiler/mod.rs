use hype_link::{Object, Relocation, SymbolRef};
use hype_sema::{InstanceId, Program, Repr, Scalar};

use crate::aarch64::assembler::{Assembler, TooLarge};
use crate::aarch64::emitter::{Buffers, Emitter};
use crate::aarch64::frame::{Frame, FrameTooLarge};
use crate::aarch64::runtime::{Runtime, Status, System};
use crate::aarch64::symbols::{Item, Symbols};
use crate::error::CodegenError;

/// One compilation of a program: the object being filled, and the buffers each function is
/// written in before it joins the object.
#[derive(Debug)]
pub(crate) struct Compiler {
    /// What the program runs on, which the code that starts and ends it asks.
    system: System,
    symbols: Symbols,
    asm: Assembler,
    frame: Frame,
    buffers: Buffers,
}

impl Compiler {
    pub(crate) fn new(system: System) -> Self {
        Self {
            system,
            symbols: Symbols::default(),
            asm: Assembler::default(),
            frame: Frame::default(),
            buffers: Buffers::default(),
        }
    }

    /// The code of a program: where it starts, then every function `entry` reaches, each
    /// after the one that first names it.
    pub(crate) fn compile(
        mut self,
        program: &Program,
        entry: InstanceId,
    ) -> Result<Object, CodegenError> {
        // A function is named once, so this ends after the program's functions and the
        // three of the runtime.
        while let Some(item) = self.write_next(program, entry)? {
            self.add(program, item);
        }
        Ok(self.symbols.object)
    }

    const fn runtime(&mut self) -> Runtime<'_> {
        Runtime {
            asm: &mut self.asm,
            symbols: &mut self.symbols,
            system: self.system,
        }
    }

    /// Writes the code of the next function named into the assembler, in place of what it
    /// held: the first is where the program starts. `None` when every one named is in the
    /// object.
    fn write_next(
        &mut self,
        program: &Program,
        entry: InstanceId,
    ) -> Result<Option<Item>, CodegenError> {
        self.symbols.function(Item::Start);
        let Some(item) = self.symbols.next() else {
            return Ok(None);
        };
        self.asm.clear();
        match item {
            Item::Start => {
                let main = self.symbols.function(Item::Instance(entry));
                let words = self.symbols.start_data();
                let (_, ret) = program.signature_types(entry);
                let status = match program.repr(ret) {
                    Repr::Scalar(Scalar::Unit) => Status::Zero,
                    _ => Status::Returned,
                };
                self.runtime()
                    .start(SymbolRef::Datum(words), SymbolRef::Function(main), status);
            }
            Item::Panic => self.runtime().panic(),
            Item::PanicText => self.runtime().panic_text(),
            Item::DebugI64 => self.runtime().debug_i64(),
            Item::DebugStr => self.runtime().debug_str(),
            Item::Heap(runtime) => {
                let state = self.symbols.heap_state(program, runtime);
                let target = self.symbols.function(Item::Instance(runtime));
                let (params, _) = program.signature_types(runtime);
                let arg_count = u8::try_from(params.len() - 1).expect("a heap call takes three");
                self.runtime().heap(
                    SymbolRef::Datum(state),
                    SymbolRef::Function(target),
                    arg_count,
                );
            }
            Item::Instance(instance) => {
                let mir = program.mir(instance);
                self.frame
                    .lay_out(program, mir, self.buffers.arguments())
                    .map_err(|FrameTooLarge| CodegenError::FrameTooLarge { instance })?;
                let emitter = Emitter {
                    program,
                    instance,
                    mir,
                    frame: &self.frame,
                    asm: &mut self.asm,
                    symbols: &mut self.symbols,
                    buffers: &mut self.buffers,
                    system: self.system,
                };
                emitter.emit()?;
            }
        }
        let finished = self.asm.finish();
        finished.map_err(|TooLarge| match item {
            Item::Instance(instance) => CodegenError::FunctionTooLarge { instance },
            Item::Start
            | Item::Panic
            | Item::PanicText
            | Item::DebugI64
            | Item::DebugStr
            | Item::Heap(_) => {
                unreachable!("the runtime is a few instructions")
            }
        })?;
        Ok(Some(item))
    }

    /// Moves the function the assembler holds into the object.
    fn add(&mut self, program: &Program, item: Item) {
        let start = self.symbols.object.code_len();
        self.symbols.add(program, item, self.asm.code());
        for link in self.asm.links() {
            self.symbols.object.add_relocation(Relocation {
                offset: start + link.at,
                kind: link.kind,
                target: link.target,
                addend: 0,
            });
        }
    }
}

#[cfg(test)]
mod tests;
