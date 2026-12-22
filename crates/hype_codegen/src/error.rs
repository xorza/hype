use hype_sema::{DefId, InstanceId};
use hype_target::Target;

/// A program with nothing wrong that is no code.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CodegenError {
    /// No code is generated for the target yet.
    Unsupported(Target),
    /// A call of an external function on Linux, where an executable links no library.
    NoExtern { callee: DefId },
    /// A system call in `caller` on macOS or Windows, which is asked through its library.
    NoSyscall { caller: InstanceId },
    /// A `thread_entry` in `caller` on Linux, whose call that starts a thread takes no function.
    NoThreadEntry { caller: InstanceId },
    /// A call of `callee`, an intrinsic the library has a part in, in a program whose library
    /// declares no function of the runtime for it.
    NoRuntime { callee: DefId },
    /// A function whose locals, with what its calls pass, are 16 MiB or more.
    FrameTooLarge { instance: InstanceId },
    /// A function with more than 1 MiB of code, which its branches do not reach across.
    FunctionTooLarge { instance: InstanceId },
}
