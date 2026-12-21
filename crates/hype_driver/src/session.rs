use std::collections::HashMap;
use std::fmt::Write as _;
use std::fs;
use std::io;
use std::io::Write as _;
use std::path::{Path, PathBuf};
use std::process::ExitCode;

use hype_codegen::CodegenError;
use hype_sema::{
    Arity, ExternArg, ExternCall, InstanceId, Machine, Module, Outcome, PackageId, Program, Value,
};
use hype_source::{Location, Position, SourceFile};
use hype_syntax::{BitWidth, IntType, Signedness};
use hype_target::Target;

use crate::error::{BuildError, InterpretError, LoadError};

/// One run of `hype`: the program, and every read of a file.
#[derive(Debug)]
pub(crate) struct Session {
    program: Program,
}

impl Session {
    /// How deep folders nest under `src`: more than a package has, and what ends the walk
    /// where a link leads to a folder above itself.
    const FOLDER_DEPTH_MAX: usize = 32;
    /// The status of a program that panicked, as `DESIGN.md` states it.
    const EXIT_PANIC: u8 = 101;
    const I64: IntType = IntType::Bits {
        signedness: Signedness::Signed,
        width: BitWidth::new(64).unwrap(),
    };

    /// A session of a program compiled for `target`.
    pub(crate) fn new(target: Target) -> Self {
        Self {
            program: Program::new(target),
        }
    }

    /// Reads a package and every package it depends on, depth first in the order its
    /// manifest names them: each folder once, however many paths lead to it, so a build holds
    /// one copy of each. A package that depends on itself, through others or not, is an error.
    pub(crate) fn load(&mut self, root: &Path) -> Result<PackageId, LoadError> {
        let canonical = Self::io(root, fs::canonicalize(root))?;
        // A path that starts at the current folder is shown without the `./`.
        let root = root.strip_prefix(".").unwrap_or(root);
        let id = self.load_package(root, &canonical)?;
        let mut loaded = HashMap::from([(canonical, id)]);
        // The packages whose dependencies are being loaded, the one being built first, each
        // with its folder and its next dependency: at most one a folder, each loaded once.
        let mut stack = vec![(id, PathBuf::from(root), 0)];
        while let Some((from, folder, next)) = stack.last_mut() {
            let Ok(manifest) = self.program.package(*from).manifest() else {
                // What is wrong with it is reported by the check.
                stack.pop();
                continue;
            };
            let Some(dependency) = manifest.dependencies().get(*next) else {
                stack.pop();
                continue;
            };
            *next += 1;
            let (from, name) = (*from, dependency.name);
            let folder = folder.join(&dependency.path);
            let canonical = Self::io(&folder, fs::canonicalize(&folder))?;
            let to = if let Some(&to) = loaded.get(&canonical) {
                if let Some(first) = stack.iter().position(|&(id, ..)| id == to) {
                    let mut folders: Vec<PathBuf> = stack[first..]
                        .iter()
                        .map(|(_, folder, _)| folder.clone())
                        .collect();
                    folders.push(folder);
                    return Err(LoadError::Cycle { folders });
                }
                to
            } else {
                let to = self.load_package(&folder, &canonical)?;
                loaded.insert(canonical, to);
                stack.push((to, folder, 0));
                to
            };
            self.program.add_dependency(from, name, to);
        }
        Ok(id)
    }

    /// Reads one package, at `package`, which is the folder `canonical`: its `package.hype`,
    /// and every source file under its `src`, each folder's entries in the order of their
    /// names, so a run is the same on every system.
    fn load_package(&mut self, package: &Path, canonical: &Path) -> Result<PackageId, LoadError> {
        let folder = canonical.file_name().and_then(|name| name.to_str());
        let Some(folder) = folder else {
            return Err(LoadError::NameNotUtf8 {
                path: PathBuf::from(canonical),
            });
        };
        let manifest = Self::read(package.join("package.hype"))?;
        let id = self.program.add_package(manifest, folder);

        let src = package.join(Module::FOLDER);
        // The folders still to read, each with the module path it stands for.
        let mut folders = vec![(src, Vec::<String>::new())];
        while let Some((folder, mut path)) = folders.pop() {
            let mut entries = Vec::new();
            for entry in Self::io(&folder, fs::read_dir(&folder))? {
                entries.push(Self::io(&folder, entry)?.path());
            }
            // A folder's files are read before its folders, each kind in the order of the
            // names.
            entries.sort();
            let mut subfolders = Vec::new();
            for entry in entries {
                // A link is what it leads to.
                let is_folder = Self::io(&entry, fs::metadata(&entry))?.is_dir();
                let is_source = entry.extension().is_some_and(|it| it == Module::EXTENSION);
                if !is_folder && !is_source {
                    continue;
                }
                let name = if is_folder {
                    entry.file_name()
                } else {
                    entry.file_stem()
                };
                let Some(name) = name.and_then(|name| name.to_str()) else {
                    return Err(LoadError::NameNotUtf8 { path: entry });
                };
                path.push(String::from(name));
                if is_folder {
                    if path.len() > Self::FOLDER_DEPTH_MAX {
                        return Err(LoadError::TooDeep { path: entry });
                    }
                    subfolders.push((entry, path.clone()));
                } else {
                    let file = Self::read(entry)?;
                    let names: Vec<&str> = path.iter().map(String::as_str).collect();
                    self.program.add_module(id, &names, file);
                }
                path.pop();
            }
            // Reversed, so they come off the stack in the order of their names.
            folders.extend(subfolders.into_iter().rev());
        }
        Ok(id)
    }

    fn read(path: PathBuf) -> Result<SourceFile, LoadError> {
        let bytes = Self::io(&path, fs::read(&path))?;
        let Ok(text) = String::from_utf8(bytes) else {
            return Err(LoadError::NotUtf8 { path });
        };
        let Some(name) = path.to_str() else {
            return Err(LoadError::NameNotUtf8 { path });
        };
        SourceFile::new(String::from(name), text)
            .map_err(|source| LoadError::Source { path, source })
    }

    fn io<T>(path: &Path, result: io::Result<T>) -> Result<T, LoadError> {
        result.map_err(|source| LoadError::Io {
            path: PathBuf::from(path),
            source,
        })
    }

    /// Checks what was loaded.
    pub(crate) fn check(&mut self) {
        self.program.check();
    }

    /// Appends every error of the program as it prints, in the program's order, and counts
    /// them.
    pub(crate) fn report(&self, out: &mut String) -> usize {
        let program = &self.program;
        let diagnostics = program.diagnostics();
        for diagnostic in &diagnostics {
            diagnostic.render(program.files(), out);
        }
        diagnostics.len()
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

    /// Runs the program from `entry` in the interpreter. What it prints goes to `out` as it
    /// prints, and how it ended short of its end is appended to `report`. The status is the
    /// program's. For a program that is checked, has no error and runs.
    pub(crate) fn interpret(
        &self,
        entry: InstanceId,
        out: &mut impl io::Write,
        report: &mut String,
    ) -> ExitCode {
        let Err(error) = self.run(entry, out) else {
            return ExitCode::SUCCESS;
        };
        let written = "a `String` takes every write";
        match error {
            InterpretError::Panicked { kind, at } => {
                writeln!(report, "{}", self.program.panic_line(kind, at)).expect(written);
                return ExitCode::from(Self::EXIT_PANIC);
            }
            InterpretError::Undefined { what, at } => {
                writeln!(report, "{}: error: {what}", self.place(at))
            }
            InterpretError::TooDeep { at } => writeln!(
                report,
                "{}: error: the interpreter's stack is full: {} MiB",
                self.place(at),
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
            InterpretError::Output(error) => {
                writeln!(report, "error: nothing more is printed: {error}")
            }
        }
        .expect(written);
        ExitCode::FAILURE
    }

    /// The bytes of the program's executable for its target. For a program that is
    /// checked, has no error and runs.
    pub(crate) fn build(&self, entry: InstanceId) -> Result<Vec<u8>, BuildError> {
        let object = hype_codegen::compile(&self.program, entry)?;
        Ok(object.link(self.program.target())?)
    }

    /// Why a build failed, as it prints, with no line end.
    pub(crate) fn describe(&self, error: &BuildError) -> String {
        let path = |instance| self.program.instance_path(instance);
        match error {
            BuildError::Codegen(CodegenError::Unsupported(target)) => {
                format!("error: no code is generated for `{target}` yet")
            }
            BuildError::Codegen(CodegenError::NoExtern { callee }) => format!(
                "error: an executable has no external function `{}` of these types",
                self.program.name(*callee)
            ),
            BuildError::Codegen(CodegenError::NoSyscall { caller }) => format!(
                "error: `{}` makes a system call, which an executable for macOS asks through \
                 its library",
                path(*caller)
            ),
            BuildError::Codegen(CodegenError::NoRuntime { callee }) => format!(
                "error: an executable's `{}` calls the library's `runtime_alloc` and \
                 `runtime_free`, which no package declares",
                self.program.name(*callee)
            ),
            BuildError::Codegen(CodegenError::NoLibrary { callee }) => format!(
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

    /// The place a location starts at, as it prints.
    fn place(&self, at: Location) -> Position<'_> {
        self.program.files()[at.file].position(at.span.start())
    }

    /// Runs the program from `entry` to the end of its `main`.
    fn run(&self, entry: InstanceId, out: &mut impl io::Write) -> Result<(), InterpretError> {
        let program = &self.program;
        // The fuel of a run that is asked for is all there is, and its calls too: only the
        // program says when it ends, and the bytes of its stack how deep it goes.
        let mut machine = Machine::new(u64::MAX, u32::MAX);
        let mut outcome = machine.call(program, entry);
        // What a call prints, kept until the call is known to be answered.
        let mut line = Vec::new();
        loop {
            let callee = match outcome {
                Outcome::Returned => return Ok(()),
                Outcome::Panicked { kind, at } => {
                    return Err(InterpretError::Panicked { kind, at });
                }
                Outcome::Undefined { what, at } => {
                    return Err(InterpretError::Undefined { what, at });
                }
                Outcome::TooDeep { at } => return Err(InterpretError::TooDeep { at }),
                Outcome::OutOfFuel => unreachable!("a run of `u64::MAX` steps outlives its host"),
                Outcome::Extern(ExternCall::Function { callee }) => callee,
                Outcome::Extern(ExternCall::Syscall) => {
                    let number = match machine.args() {
                        &[ExternArg::Value(Value::Int { bits, .. }), ..] => bits,
                        args => unreachable!("a system call is given numbers, not {args:?}"),
                    };
                    return Err(InterpretError::NoSyscall { number });
                }
            };
            let no_extern = InterpretError::NoExtern { callee };
            // The functions the interpreter answers until a library can print:
            // `unsafe extern fn debug_i64(x: i64)` and `unsafe extern fn debug_str(s: &Str)`.
            line.clear();
            if program.arity(callee) == Arity::Variadic {
                return Err(no_extern);
            }
            match (program.name(callee), machine.args()) {
                (
                    "debug_i64",
                    &[
                        ExternArg::Value(Value::Int {
                            ty: Self::I64,
                            bits,
                        }),
                    ],
                ) => {
                    writeln!(line, "{}", bits.cast_signed()).expect("a `Vec` takes every write");
                }
                ("debug_str", &[ExternArg::Text(text)]) => {
                    line.extend_from_slice(machine.text(text));
                    line.push(b'\n');
                }
                _ => return Err(no_extern),
            }
            let Ok(next) = machine.resume(program, Value::Unit) else {
                return Err(no_extern);
            };
            out.write_all(&line).map_err(InterpretError::Output)?;
            outcome = next;
        }
    }
}
