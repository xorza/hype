use hype_sema::{DefId, InstanceId};
use hype_target::Target;

/// A program with nothing wrong that is no code.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CodegenError {
    /// No code is generated for the target yet.
    Unsupported(Target),
    /// A call of an external function the compiler provides, `debug_i64` or `debug_str`,
    /// declared with other types.
    NoExtern { callee: DefId },
    /// A call of an external function on Linux, where an executable links no library.
    NoLibrary { callee: DefId },
    /// A system call in `caller` on macOS, which is asked through its library.
    NoSyscall { caller: InstanceId },
    /// A call of the heap, `callee`, in a program whose library declares no
    /// `runtime_alloc` or `runtime_free` for it.
    NoRuntime { callee: DefId },
    /// A function whose locals, with what its calls pass, are 16 MiB or more.
    FrameTooLarge { instance: InstanceId },
    /// A function with more than 1 MiB of code, which its branches do not reach across.
    FunctionTooLarge { instance: InstanceId },
}
