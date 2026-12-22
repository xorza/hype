//! A checked program to machine code. [`compile`] writes every function a program runs,
//! and the few that no source file holds, into an [`Object`] for the linker, in one pass over
//! each function's `Mir`. One folder an architecture, which implements `MacroAssembler`.

#![no_std]

extern crate alloc;
#[cfg(test)]
extern crate std;

mod aarch64;
mod arguments;
mod checks;
mod code;
mod compiler;
mod emitter;
mod error;
mod extension;
mod float_bounds;
mod frame;
mod macro_assembler;
mod rows;
mod symbols;
mod system;
mod width;
mod x86_64;

use hype_link::Object;
use hype_sema::{InstanceId, Program};
use hype_target::{Arch, Os, Target};

use crate::compiler::Compiler;
pub use crate::error::CodegenError;
use crate::system::System;

/// The code of a program that starts at `entry`, its `main`, for the target it is checked
/// for. For a program that is checked and has no error.
pub fn compile(program: &Program, entry: InstanceId) -> Result<Object, CodegenError> {
    assert!(
        program.is_sound(),
        "only a program with no error is compiled"
    );
    // The code that starts and ends a program asks its system, so the system is part of it.
    let target = program.target();
    match target {
        Target {
            arch: Arch::Aarch64,
            os: Os::Linux,
        } => Compiler::<aarch64::assembler::Assembler>::new(System::Linux).compile(program, entry),
        Target {
            arch: Arch::Aarch64,
            os: Os::Macos,
        } => Compiler::<aarch64::assembler::Assembler>::new(System::Macos).compile(program, entry),
        Target {
            arch: Arch::X86_64,
            os: Os::Linux,
        } => Compiler::<x86_64::assembler::Assembler>::new(System::Linux).compile(program, entry),
        Target {
            arch: Arch::X86_64,
            os: Os::Windows,
        } => Compiler::<x86_64::assembler::Assembler>::new(System::Windows).compile(program, entry),
        _ => Err(CodegenError::Unsupported(target)),
    }
}

/// A program for a test, from the text of its one module.
#[cfg(test)]
pub(crate) mod fixture {
    use alloc::string::String;
    use core::fmt::Write;

    use hype_sema::{InstanceId, PackagePlace, Program};
    use hype_source::SourceFile;
    use hype_target::{Arch, Os, Target};

    /// The checked program for Linux of a `main` module that may call `extern` functions,
    /// and its `main`.
    pub(crate) fn program(source: &str) -> (Program, InstanceId) {
        program_for(source, LINUX)
    }

    pub(crate) const MACOS: Target = Target {
        arch: Arch::Aarch64,
        os: Os::Macos,
    };
    pub(crate) const LINUX: Target = Target {
        arch: Arch::Aarch64,
        os: Os::Linux,
    };
    pub(crate) const WINDOWS: Target = Target {
        arch: Arch::X86_64,
        os: Os::Windows,
    };
    pub(crate) const LINUX_X86_64: Target = Target {
        arch: Arch::X86_64,
        os: Os::Linux,
    };

    /// The checked program for `target` of a `main` module that may call `extern`
    /// functions, and its `main`.
    pub(crate) fn program_for(source: &str, target: Target) -> (Program, InstanceId) {
        let file = |name: &str, text: &str| {
            SourceFile::new(String::from(name), String::from(text)).unwrap()
        };
        let mut program = Program::new(target);
        let package = program.add_package(
            file("package.hype", "name = \"test.program\"\nunsafe = true"),
            PackagePlace::built("program"),
        );
        // Read under a name no panic line may hold: a line is built from the module's path.
        program.add_module(package, &["main"], file("read/as/this.hype", source));
        program.check();
        assert_eq!(program.diagnostics(), [], "the fixture has no error");
        let entry = program.entry(package).unwrap();
        (program, entry)
    }

    /// Structs of 2^62 bytes: five of them are more bytes than a `u64` counts.
    pub(crate) fn huge() -> (Program, InstanceId) {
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
    use crate::fixture::{LINUX, LINUX_X86_64, MACOS, WINDOWS};

    #[test]
    fn a_target_with_no_code_is_unsupported() {
        for arch in Arch::ALL {
            for os in Os::ALL {
                let target = Target { arch, os };
                let (program, entry) = fixture::program_for("fn main() { }", target);
                let compiled = compile(&program, entry);
                if [LINUX, MACOS, LINUX_X86_64, WINDOWS].contains(&target) {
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
        let compiled = compile(&program, entry);
        assert_eq!(
            compiled.err(),
            Some(CodegenError::FrameTooLarge { instance: entry })
        );
    }

    #[test]
    fn two_builds_of_one_program_are_the_same_bytes() {
        let source = "struct Pair { x: i64, y: i64 }
fn swap(pair: Pair) -> Pair { Pair(x: pair.y, y: pair.x) }
fn halve(x: f64) -> f64 { x / 2.0 }
fn put(x: i64) -> i64 { 7 / x }
fn fib(n: u7) -> i64 {
    if n < 2 { return 1 }
    fib(n - 1) + fib(n - 2)
}
fn main() {
    let pair = swap(Pair(x: 1, y: 2))
    if halve(3.0) > 1.0 { put(pair.x + fib(9)).drop() }
}";
        let build = |target| -> Result<_, LinkError> {
            // A program read anew, as a second run of the compiler has it.
            let (program, entry) = fixture::program_for(source, target);
            compile(&program, entry)
                .unwrap()
                .link(target, "a.pdb")
                .map(|linked| linked.executable)
        };
        let linux = build(LINUX).unwrap();
        assert!(linux.starts_with(b"\x7fELF"));
        assert_eq!(build(LINUX).unwrap(), linux);
        let linux_x86_64 = build(LINUX_X86_64).unwrap();
        assert!(linux_x86_64.starts_with(b"\x7fELF"));
        assert_eq!(build(LINUX_X86_64).unwrap(), linux_x86_64);

        let windows = build(WINDOWS).unwrap();
        assert!(windows.starts_with(b"MZ"));
        assert_eq!(build(WINDOWS).unwrap(), windows);

        let macos = build(MACOS).unwrap();
        assert!(macos.starts_with(&[0xcf, 0xfa, 0xed, 0xfe]));
        assert_eq!(build(MACOS).unwrap(), macos);
        // What it asks the system's library for, in the order its code first names them:
        // where it starts ends it, and a panic writes.
        // The line of `n - 1`, the `n` in column 9 after four spaces and `fib(`: once, and
        // nothing of the name the file was read under.
        for built in [&linux, &linux_x86_64, &windows, &macos] {
            let count = |bytes: &[u8]| built.windows(bytes.len()).filter(|it| *it == bytes).count();
            assert_eq!(count(b"src/main.hype:7:9: panic: integer overflow\n"), 1);
            assert_eq!(count(b"read/as/this"), 0);
        }
        let imports = b"\0__exit\0_write\0";
        let found = macos.windows(imports.len()).filter(|it| it == imports);
        assert_eq!(found.count(), 2, "to bind, and as symbols");
    }

    #[test]
    fn an_external_function_reached_on_macos_is_imported_and_on_linux_refused() {
        let source = "@lang(target)
pub struct Target { pub arch: Arch, pub os: Os }
@lang(arch)
pub enum Arch { Aarch64, X86_64 }
@lang(os)
pub enum Os { Linux, Macos, Windows }
@intrinsic
fn target() -> Target
fn is_macos() -> bool {
    match target().os {
        Os.Macos => true,
        _ => false,
    }
}
unsafe extern fn getpid() -> i32
unsafe extern fn getppid() -> i32
fn main() {
    comptime if is_macos() {
        unsafe { getpid() }.drop()
    } else {
        unsafe { getppid() }.drop()
    }
}";
        // The runtime's `_exit` where it starts, then what `main` calls: `getppid` is of the
        // branch not compiled.
        let (program, entry) = fixture::program_for(source, MACOS);
        let macos = compile(&program, entry)
            .unwrap()
            .link(MACOS, "a.pdb")
            .unwrap()
            .executable;
        let imports = b"\0__exit\0_getpid\0";
        let found = macos.windows(imports.len()).filter(|it| it == imports);
        assert_eq!(found.count(), 2, "to bind, and as symbols");
        assert_eq!(macos.windows(9).filter(|it| it == b"_getppid\0").count(), 0);
        // On Linux the other branch is compiled, and its call refused.
        let (program, entry) = fixture::program_for(source, LINUX);
        let Err(CodegenError::NoExtern { callee }) = compile(&program, entry) else {
            panic!("an external function is reached on Linux");
        };
        assert_eq!(program.name(callee), "getppid");
    }
}
