#include "platform.h"

#include <string.h>

static const char *const architectures[] = {[ARCH_AARCH64] = "aarch64", [ARCH_X86_64] = "x86_64"};
static const char *const systems[] = {
    [OS_LINUX] = "linux", [OS_MACOS] = "macos", [OS_WINDOWS] = "windows"};

bool target_parse(const char *name, Target *out) {
    const char *const dash = strchr(name, '-');
    if (dash == NULL) {
        return false;
    }
    const size_t length = (size_t)(dash - name);
    for (size_t i = 0; i < sizeof architectures / sizeof *architectures; ++i) {
        if (strlen(architectures[i]) != length || memcmp(architectures[i], name, length) != 0) {
            continue;
        }
        if (strcmp(dash + 1, "linux-musl") == 0) {
            *out = (Target){.arch = (Arch)i, .os = OS_LINUX, .libc = MUSL};
            return true;
        }
        for (size_t j = 0; j < sizeof systems / sizeof *systems; ++j) {
            if (strcmp(systems[j], dash + 1) == 0) {
                *out = (Target){.arch = (Arch)i, .os = (Os)j};
                return true;
            }
        }
        break;
    }
    return false;
}

const char *target_arch_name(Arch arch) {
    return architectures[arch];
}

const char *target_os_name(Os os) {
    return systems[os];
}
