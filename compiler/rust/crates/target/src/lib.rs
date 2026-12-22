//! What an executable runs on. A crate of its own, below every stage: the stage that needs the
//! target takes it without the linker, as rustc's `rustc_target` stands apart from its backends.

#![no_std]

#[cfg(test)]
extern crate alloc;

mod platform;

pub use crate::platform::{Arch, Os, Target};
