use hype_link::{Object, Relocation, SymbolRef};
use hype_sema::{InstanceId, Program, Repr, Scalar};

use crate::emitter::{Buffers, Emitter};
use crate::error::CodegenError;
use crate::frame::{Frame, FrameTooLarge};
use crate::macro_assembler::{MacroAssembler, Start, Status, TooLarge};
use crate::symbols::{Item, Symbols};
use crate::system::System;

/// One compilation of a program: the object being filled, and the buffers each function is
/// written in before it joins the object.
#[derive(Debug)]
pub(crate) struct Compiler<M> {
    /// What the program runs on, which the code that starts and ends it asks.
    system: System,
    symbols: Symbols,
    asm: M,
    frame: Frame,
    buffers: Buffers,
}

impl<M: MacroAssembler> Compiler<M> {
    pub(crate) fn new(system: System) -> Self {
        Self {
            system,
            symbols: Symbols::default(),
            asm: M::default(),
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
        // few of the runtime.
        while let Some(item) = self.write_next(program, entry)? {
            self.add(program, item);
        }
        Ok(self.symbols.object)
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
                let runtime = program.runtime_start();
                let runtime = runtime.map(|it| self.symbols.function(Item::Instance(it)));
                let start = Start {
                    words: SymbolRef::Datum(words),
                    runtime: runtime.map(SymbolRef::Function),
                    main: SymbolRef::Function(main),
                    status,
                };
                self.asm.write_start(&mut self.symbols, self.system, start);
            }
            Item::Panic => {
                let lock = program.panic_lock();
                let lock = lock.map(|lock| self.symbols.function(Item::Instance(lock)));
                self.asm.write_panic(
                    &mut self.symbols,
                    self.system,
                    lock.map(SymbolRef::Function),
                );
            }
            Item::ThreadEntry(runtime) => {
                let target = self.symbols.function(Item::Instance(runtime));
                self.asm.write_thread_entry(
                    &mut self.symbols,
                    self.system,
                    SymbolRef::Function(target),
                );
            }
            Item::Heap(runtime) => {
                let state = self.symbols.heap_state(program, runtime);
                let target = self.symbols.function(Item::Instance(runtime));
                let (params, _) = program.signature_types(runtime);
                let arg_count = u8::try_from(params.len() - 1).expect("a heap call takes three");
                self.asm.write_heap(
                    SymbolRef::Datum(state),
                    SymbolRef::Function(target),
                    arg_count,
                );
            }
            Item::Instance(instance) => {
                let mir = program.mir(instance);
                self.frame
                    .lay_out(
                        program,
                        mir,
                        self.buffers.arguments(),
                        M::HYPE,
                        M::external(self.system),
                    )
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
            Item::Start | Item::Panic | Item::ThreadEntry(_) | Item::Heap(_) => {
                unreachable!("the runtime is a few instructions")
            }
        })?;
        Ok(Some(item))
    }

    /// Moves the function the assembler holds into the object.
    fn add(&mut self, program: &Program, item: Item) {
        let start = self.symbols.object.code_len();
        self.symbols.add(program, item, self.asm.code().bytes());
        for link in self.asm.code().links() {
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
