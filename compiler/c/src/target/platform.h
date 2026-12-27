#pragma once

#include <stdbool.h>

typedef enum { ARCH_AARCH64, ARCH_X86_64 } Arch;
typedef enum { OS_LINUX, OS_MACOS, OS_WINDOWS } Os;
typedef enum { DEFAULT_LIBC, MUSL } Libc;
typedef struct {
    Arch arch;
    Os os;
    Libc libc;
} Target;

bool host_target(Target *out);
bool target_parse(const char *name, Target *out);
const char *target_arch_name(Arch arch);
const char *target_os_name(Os os);
