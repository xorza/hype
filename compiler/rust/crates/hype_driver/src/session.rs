use std::env;
use std::ffi::OsString;
use std::fmt::Write as _;
use std::io;
use std::path::PathBuf;
use std::process::ExitCode;

use hype_codegen::CodegenError;
use hype_link::Linked;
use hype_sema::{ExternCall, InstanceId, Machine, Outcome, PackageId, Program, Tests};
use hype_source::Severity;
use hype_target::{Os, Target};

use crate::command::DebugInfo;
use crate::error::{BuildError, InterpretError, LoadError};
use crate::package_loader::PackageLoader;
use crate::system::System;
use crate::system::windows::Windows;

/// One run of `hype` over a program.
#[derive(Debug)]
pub(crate) struct Session {
    program: Program,
}

impl Session {
    /// The status of a program that panicked, as `DESIGN.md` states it.
    const EXIT_PANIC: u8 = 101;

    /// A session of a program compiled for `target`.
    pub(crate) fn new(target: Target) -> Self {
        Self {
            program: Program::new(target),
        }
    }

    /// Reads the packages in the folders `built`, and every package they depend on.
    pub(crate) fn load(&mut self, built: &[PathBuf]) -> Result<Vec<PackageId>, LoadError> {
        PackageLoader::new(&mut self.program, built)?.load()
    }

    /// Checks what was loaded, and appends each body with nothing wrong to `hir`, where one is
    /// given.
    pub(crate) fn check(&mut self, hir: Option<&mut String>) {
        match hir {
            Some(hir) => self.program.check_with_hir(hir),
            None => self.program.check(),
        }
    }

    /// The blocks each function runs in, as text. For a program that is checked and has no error.
    pub(crate) fn mir(&self) -> String {
        let mut mir = String::new();
        self.program.dump_mir(&mut mir);
        mir
    }

    /// Appends every error and warning of the program as it prints, in the program's order, and
    /// counts the errors.
    pub(crate) fn report(&self, out: &mut String) -> usize {
        let program = &self.program;
        let diagnostics = program.diagnostics();
        for diagnostic in &diagnostics {
            diagnostic.render(program.files(), out);
        }
        let errors = diagnostics
            .iter()
            .filter(|diagnostic| diagnostic.severity == Severity::Error);
        errors.count()
    }

    /// The package's part of the name a package's manifest declares, which names its
    /// executable. For a program that is checked and has no error.
    pub(crate) fn package_name(&self, package: PackageId) -> &str {
        let manifest = self.program.package(package).manifest();
        let manifest = manifest.expect("a program with no error has its manifests");
        manifest.name().package()
    }

    /// The function a package's program starts at, where it has one. For a program that is
    /// checked.
    pub(crate) fn entry(&self, package: PackageId) -> Option<InstanceId> {
        self.program.entry(package)
    }

    /// The tests of a package, where it has one: their names, in the order they are declared,
    /// and what an executable of them starts at. For a program that is checked.
    pub(crate) fn tests(&self, package: PackageId) -> Option<(Vec<String>, InstanceId)> {
        let Tests { defs, entry } = self.program.tests(package)?;
        let names = defs.iter().map(|&def| self.program.def_path(def));
        Some((names.map(|name| name.to_string()).collect(), *entry))
    }

    /// Runs the program from `entry` in the interpreter, with `args`, its name the first. What it prints goes to `out` as it
    /// prints, and how it ended short of its end is appended to `report`. The status is the
    /// program's. For a program that is checked, has no error and runs.
    pub(crate) fn interpret(
        &self,
        entry: InstanceId,
        args: impl IntoIterator<Item = OsString>,
        out: &mut impl io::Write,
        report: &mut String,
    ) -> ExitCode {
        // The fuel of a run that is asked for is all there is, and its calls too: only the
        // program says when it ends, and the bytes of its stack how deep it goes.
        let mut machine = Machine::new(u64::MAX, u32::MAX);
        let error = match self.run(&mut machine, entry, args, out) {
            Ok(()) => return ExitCode::from(machine.status(&self.program, entry)),
            Err(error) => error,
        };
        report.push_str(&String::from_utf8_lossy(machine.panic_text()));
        let written = "a `String` takes every write";
        match error {
            InterpretError::Panicked { kind, at } => {
                writeln!(report, "{}", self.program.panic_line(kind, at)).expect(written);
                return ExitCode::from(Self::EXIT_PANIC);
            }
            InterpretError::Undefined { what, at } => {
                writeln!(report, "{}: error: {what}", self.program.run_place(at))
            }
            InterpretError::TooDeep { at } => writeln!(
                report,
                "{}: error: the interpreter's stack is full: {} MiB",
                self.program.run_place(at),
                Machine::STACK_BYTES_MAX / (1024 * 1024)
            ),
            InterpretError::NoExtern { callee } => writeln!(
                report,
                "error: the interpreter has no external function `{}` of these types",
                self.program.name(callee)
            ),
            InterpretError::NoSyscall { number } => writeln!(
                report,
                "error: the interpreter answers no system call {number}"
            ),
        }
        .expect(written);
        ExitCode::FAILURE
    }

    /// The program's executable for its target, whose PDB, where it has one, is written as
    /// `pdb_name` beside it. For a program that is checked, has no error and runs.
    pub(crate) fn build(
        &self,
        entry: InstanceId,
        debug_info: DebugInfo,
        pdb_name: &str,
    ) -> Result<Linked, BuildError> {
        let mut object = hype_codegen::compile(&self.program, entry)?;
        if debug_info == DebugInfo::Strip {
            object.strip();
        }
        Ok(object.link(self.program.target(), pdb_name)?)
    }

    /// Why a build failed, as it prints, with no line end.
    pub(crate) fn describe(&self, error: &BuildError) -> String {
        let path = |instance| self.program.instance_path(instance);
        match error {
            BuildError::Codegen(CodegenError::Unsupported(target)) => {
                format!("error: no code is generated for `{target}` yet")
            }
            BuildError::Codegen(CodegenError::NoSyscall { caller }) => format!(
                "error: `{}` makes a system call, which an executable for {} asks through its \
                 library",
                path(*caller),
                match self.program.target().os {
                    Os::Linux => unreachable!("Linux takes a system call"),
                    Os::Macos => "macOS",
                    Os::Windows => "Windows",
                }
            ),
            BuildError::Codegen(CodegenError::NoThreadEntry { caller }) => format!(
                "error: `{}` asks for `thread_entry`, and Linux starts a thread by a system call \
                 that takes no function",
                path(*caller)
            ),
            BuildError::Codegen(CodegenError::NoRuntime { callee }) => format!(
                "error: an executable's `{}` calls a function of the standard library, which no \
                 package declares",
                self.program.name(*callee)
            ),
            BuildError::Codegen(CodegenError::NoExtern { callee }) => format!(
                "error: an executable for Linux links no library, so it has no external \
                 function `{}`",
                self.program.name(*callee)
            ),
            BuildError::Codegen(CodegenError::FrameTooLarge { instance }) => {
                format!(
                    "error: `{}` holds 16 MiB of locals or more",
                    path(*instance)
                )
            }
            BuildError::Codegen(CodegenError::FunctionTooLarge { instance }) => {
                format!("error: `{}` is more than 1 MiB of code", path(*instance))
            }
            BuildError::Link(error) => format!("error: {error}"),
            BuildError::Output { path, source } => {
                format!("{}: error: {source}", path.display())
            }
        }
    }

    /// Runs the program from `entry` to the end of its `main`, in a `machine` that ran nothing.
    fn run(
        &self,
        machine: &mut Machine,
        entry: InstanceId,
        args: impl IntoIterator<Item = OsString>,
        out: &mut impl io::Write,
    ) -> Result<(), InterpretError> {
        let program = &self.program;
        let args: Vec<OsString> = args.into_iter().collect();
        let vars: Vec<OsString> = env::vars_os()
            .map(|(mut var, value)| {
                var.push("=");
                var.push(value);
                var
            })
            .collect();
        // Windows starts a program with nothing, and tells it what it asks.
        let (started, windows) = if program.target().os == Os::Windows {
            (machine.start(), Windows::new(&args, &vars))
        } else {
            let bytes = |texts: Vec<OsString>| -> Vec<Vec<u8>> {
                let texts = texts.into_iter();
                texts.map(OsString::into_encoded_bytes).collect()
            };
            let started = machine.start_with(&bytes(args), &bytes(vars));
            (started, Windows::default())
        };
        started.expect("a system starts no process with a gigabyte");
        let mut system = System::new(out, machine, windows);
        let mut outcome = machine.call(program, entry);
        loop {
            let call = match outcome {
                Outcome::Returned => return Ok(()),
                Outcome::Panicked { kind, at } => {
                    return Err(InterpretError::Panicked { kind, at });
                }
                Outcome::Undefined { what, at } => {
                    return Err(InterpretError::Undefined { what, at });
                }
                Outcome::TooDeep { at } => return Err(InterpretError::TooDeep { at }),
                Outcome::OutOfFuel => unreachable!("a run of `u64::MAX` steps outlives its host"),
                Outcome::Extern(call) => call,
            };
            let result = system.answer(program, machine, call)?;
            let Ok(next) = machine.resume(program, result) else {
                let ExternCall::Function { callee } = call else {
                    unreachable!("a system call gives an `isize`, as it is declared");
                };
                return Err(InterpretError::NoExtern { callee });
            };
            outcome = next;
        }
    }
}
