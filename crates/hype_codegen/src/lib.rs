//! A checked program to machine code. [`compile`] writes every function a program runs,
//! and the few that no source file holds, into an [`Object`] for the linker. One folder an
//! architecture.

#![no_std]

extern crate alloc;
#[cfg(test)]
extern crate std;

mod aarch64;
mod error;

use hype_link::Object;
use hype_sema::{DefId, Program};
use hype_target::{Arch, Os, Target};

use crate::aarch64::compiler::Compiler;
use crate::aarch64::runtime::System;
pub use crate::error::CodegenError;

/// The code of a program that starts at `entry`, its `main`, for `target`. For a program
/// that is checked, has no error and nothing that [`Program::not_run_yet`] names.
pub fn compile(program: &Program, entry: DefId, target: Target) -> Result<Object, CodegenError> {
    assert!(
        program.is_sound(),
        "only a program with no error is compiled"
    );
    assert!(
        program.not_run_yet().is_none(),
        "only a program that holds no reference is compiled"
    );
    // The code that starts and ends a program asks its system, so the system is part of it.
    let system = match target {
        Target {
            arch: Arch::Aarch64,
            os: Os::Linux,
        } => System::Linux,
        Target {
            arch: Arch::Aarch64,
            os: Os::Macos,
        } => System::Macos,
        _ => return Err(CodegenError::Unsupported(target)),
    };
    Compiler::new(system).compile(program, entry)
}

/// A program for a test, from the text of its one module.
#[cfg(test)]
pub(crate) mod fixture {
    use alloc::string::String;
    use core::fmt::Write;

    use hype_sema::{DefId, Program};
    use hype_source::SourceFile;

    /// The checked program of a `main` module that may call `extern` functions, and its
    /// `main`.
    pub(crate) fn program(source: &str) -> (Program, DefId) {
        let file = |name: &str, text: &str| {
            SourceFile::new(String::from(name), String::from(text)).unwrap()
        };
        let mut program = Program::default();
        let package = program.add_package(file(
            "package.hype",
            "name = \"test.program\"\nunsafe = true",
        ));
        // Read under a name no panic line may hold: a line is built from the module's path.
        program.add_module(package, &["main"], file("read/as/this.hype", source));
        program.check();
        assert_eq!(program.diagnostics(), [], "the fixture has no error");
        let entry = program.entry(package).unwrap();
        (program, entry)
    }

    /// Structs of 2^62 bytes: five of them are more bytes than a `u64` counts.
    pub(crate) fn huge() -> (Program, DefId) {
        let mut source = String::from("struct S0 { a: i64 }\n");
        for nth in 1..=59 {
            let part = nth - 1;
            writeln!(source, "struct S{nth} {{ a: S{part}, b: S{part} }}").unwrap();
        }
        source.push_str(
            "fn make() -> S59 { make() }
fn five(a: S59, b: S59, c: S59, d: S59, e: S59) { }
fn main() { five(make(), make(), make(), make(), make()) }",
        );
        program(&source)
    }
}

#[cfg(test)]
mod tests {
    use hype_link::LinkError;

    use super::*;

    const LINUX: Target = Target {
        arch: Arch::Aarch64,
        os: Os::Linux,
    };
    const MACOS: Target = Target {
        arch: Arch::Aarch64,
        os: Os::Macos,
    };

    #[test]
    fn every_other_target_is_unsupported() {
        let (program, entry) = fixture::program("fn main() { }");
        for arch in [Arch::Aarch64, Arch::X86_64] {
            for os in [Os::Linux, Os::Macos, Os::Windows] {
                let target = Target { arch, os };
                let compiled = compile(&program, entry, target);
                if [LINUX, MACOS].contains(&target) {
                    assert!(compiled.is_ok());
                } else {
                    assert_eq!(compiled.err(), Some(CodegenError::Unsupported(target)));
                }
            }
        }
    }

    #[test]
    fn a_frame_past_its_bound_is_an_error_that_names_the_function() {
        let (program, entry) = fixture::huge();
        let compiled = compile(&program, entry, LINUX);
        assert_eq!(
            compiled.err(),
            Some(CodegenError::FrameTooLarge { def: entry })
        );
    }

    #[test]
    fn two_builds_of_one_program_are_the_same_bytes() {
        let source = "unsafe extern fn debug_i64(x: i64)
struct Pair { x: i64, y: i64 }
fn swap(pair: Pair) -> Pair { Pair(x: pair.y, y: pair.x) }
fn halve(x: f64) -> f64 { x / 2.0 }
fn fib(n: u7) -> i64 {
    if n < 2 { return 1 }
    fib(n - 1) + fib(n - 2)
}
fn main() {
    let pair = swap(Pair(x: 1, y: 2))
    if halve(3.0) > 1.0 { unsafe { debug_i64(pair.x + fib(9)) } }
}";
        let build = |target| -> Result<_, LinkError> {
            // A program read anew, as a second run of the compiler has it.
            let (program, entry) = fixture::program(source);
            compile(&program, entry, target).unwrap().link(target)
        };
        let linux = build(LINUX).unwrap();
        assert!(linux.starts_with(b"\x7fELF"));
        assert_eq!(build(LINUX).unwrap(), linux);

        let macos = build(MACOS).unwrap();
        assert!(macos.starts_with(&[0xcf, 0xfa, 0xed, 0xfe]));
        assert_eq!(build(MACOS).unwrap(), macos);
        // What it asks the system's library for, in the order its code first names them:
        // where it starts ends it, and `debug_i64` writes.
        // The line of `n - 1`, the `n` in column 9 after four spaces and `fib(`: once, and
        // nothing of the name the file was read under.
        for built in [&linux, &macos] {
            let count = |bytes: &[u8]| built.windows(bytes.len()).filter(|it| *it == bytes).count();
            assert_eq!(count(b"src/main.hype:7:9: panic: integer overflow\n"), 1);
            assert_eq!(count(b"read/as/this"), 0);
        }
        let imports = b"\0__exit\0_write\0";
        let found = macos.windows(imports.len()).filter(|it| it == imports);
        assert_eq!(found.count(), 2, "to bind, and as symbols");
    }
}
