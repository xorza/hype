//! The backend for aarch64: one pass over each function's `Mir`, every local in a slot of
//! its frame, and the instructions as their four bytes.

mod arguments;
mod assembler;
pub(crate) mod compiler;
mod emitter;
mod frame;
mod inst;
mod reg;
pub(crate) mod runtime;
mod symbols;
