use hype_sema::{DefId, InstanceId};
use hype_target::Target;

/// A program with nothing wrong that is no code.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CodegenError {
    /// No code is generated for the target yet.
    Unsupported(Target),
    /// A call of an external function that nothing provides, by its name or its types: a program
    /// links no library yet.
    NoExtern { callee: DefId },
    /// A function whose locals, with what its calls pass, are 16 MiB or more.
    FrameTooLarge { instance: InstanceId },
    /// A function with more than 1 MiB of code, which its branches do not reach across.
    FunctionTooLarge { instance: InstanceId },
}
