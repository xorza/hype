#include "platform.h"

bool host_target(Target *out) {
    out->libc = DEFAULT_LIBC;
#if defined(__x86_64__) || defined(_M_X64)
    out->arch = ARCH_X86_64;
#elif defined(__aarch64__) || defined(_M_ARM64)
    out->arch = ARCH_AARCH64;
#else
    return false;
#endif
#if defined(__linux__)
    out->os = OS_LINUX;
#elif defined(__APPLE__)
    out->os = OS_MACOS;
#elif defined(_WIN32)
    out->os = OS_WINDOWS;
#else
    return false;
#endif
    return true;
}
