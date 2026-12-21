use hyperion_link::Target;
use hyperion_sema::DefId;

/// A program with nothing wrong that is no code.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CodegenError {
    /// No code is generated for the target yet.
    Unsupported(Target),
    /// A call of an `extern fn` that nothing provides, by its name or its types: a program
    /// links no library yet.
    NoExtern { callee: DefId },
    /// A function whose locals, with what its calls pass, are 16 MiB or more.
    FrameTooLarge { def: DefId },
    /// A function with more than 1 MiB of code, which its branches do not reach across.
    FunctionTooLarge { def: DefId },
}
