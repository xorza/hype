#include "runtime.h"
#include <errno.h>
#include <fcntl.h>
#include <locale.h>
#include <signal.h>
#include <stdlib.h>
#include <string.h>
#include <sys/stat.h>
#include <time.h>
#include <unistd.h>
#include <wctype.h>
#ifdef __APPLE__
#include <xlocale.h>
#endif

const char *absolute_path(Arena *arena, const char *path) {
    if (!*path) {
        return NULL;
    }
    Buffer out = {.arena = arena};
    if (*path == '/') {
        repeat(&out, '/', path[1] == '/' && path[2] != '/' ? 2 : 1);
    } else {
        const char *cwd = canonical(arena, ".");
        if (!cwd || !utf8_valid((Text){.data = cwd, .length = strlen(cwd)})) {
            return NULL;
        }
        write_string(&out, cwd);
    }
    // Resolving .. requires knowing which components are symlinks.
    const char *part = path;
    while (*part) {
        const size_t length = strcspn(part, "/");
        if (length && !(length == 1 && *part == '.')) {
            if (out.data[out.length - 1] != '/') {
                repeat(&out, '/', 1);
            }
            append(&out, (Text){.data = part, .length = length});
        }
        part += length;
        if (*part) {
            ++part;
        }
    }
    if (part[-1] == '/' && out.data[out.length - 1] != '/') {
        repeat(&out, '/', 1);
    }
    repeat(&out, 0, 1);
    return out.data;
}
static char **host_environment(Arena *arena) {
    (void)arena;
    // POSIX publishes the environment through this variable.
    extern char **environ; // NOLINT(cppcoreguidelines-avoid-non-const-global-variables)
    return environ;
}

bool start_runtime(HostRuntime *runtime, Arena *arena) {
    // A closed pipe must reach the program as a failed write.
    if (signal(SIGPIPE, SIG_IGN) == SIG_ERR) {
        return false;
    }
    runtime->environment = host_environment(arena);
    runtime->started_ns = monotonic_ns();
    runtime->case_mapping = newlocale(LC_CTYPE_MASK, "C.UTF-8", NULL);
    if (!runtime->case_mapping) {
        runtime->case_mapping = newlocale(LC_CTYPE_MASK, "en_US.UTF-8", NULL);
    }
    return true;
}
void end_runtime(HostRuntime *runtime) {
    if (runtime->case_mapping) {
        freelocale(runtime->case_mapping);
    }
}
uint16_t uppercase_unit(const HostRuntime *runtime, uint16_t unit) {
    const wint_t capital =
        runtime->case_mapping ? towupper_l(unit, runtime->case_mapping) : towupper(unit);
    return (uint32_t)capital <= UINT16_MAX ? (uint16_t)capital : unit;
}
const char *from_posix(const char *path) {
    return path;
}
const char *to_posix(Arena *arena, const char *path) {
    (void)arena;
    return path;
}
const char *host_null_device(void) {
    return "/dev/null";
}
bool host_open(Arena *arena, const char *path, OpenMode mode, HostFile *out) {
    (void)arena;
    const unsigned flags = (mode.write ? (unsigned)O_WRONLY : (unsigned)O_RDONLY) |
                           (unsigned)O_CLOEXEC | (mode.append ? (unsigned)O_APPEND : 0U) |
                           (mode.create ? (unsigned)O_CREAT : 0U) |
                           (mode.truncate ? (unsigned)O_TRUNC : 0U);
    out->descriptor = open(path, (int)flags, mode.executable ? 0777 : 0666);
    return out->descriptor >= 0;
}
void host_close(HostFile file) {
    (void)close(file.descriptor);
}
bool host_read(HostFile file, char *room, size_t capacity, size_t *read_count) {
    ssize_t count = 0;
    do {
        count = read(file.descriptor, room, capacity);
    } while (count < 0 && errno == EINTR);
    if (count < 0) {
        return false;
    }
    *read_count = (size_t)count;
    return true;
}
bool host_empty(HostFile file) {
    int done = 0;
    do {
        done = ftruncate(file.descriptor, 0);
    } while (done && errno == EINTR);
    return !done;
}
bool host_remove(Arena *arena, const char *path) {
    (void)arena;
    return unlink(path) == 0;
}
static HostInfo of_stat(const struct stat *info) {
#ifdef __APPLE__
    const struct timespec modified = info->st_mtimespec;
#else
    const struct timespec modified = info->st_mtim;
#endif
    return (HostInfo){.mode = S_ISDIR(info->st_mode)   ? MODE_DIRECTORY
                              : S_ISREG(info->st_mode) ? MODE_REGULAR
                                                       : MODE_OTHER,
                      .size = (uint64_t)info->st_size,
                      .modified = {.seconds = modified.tv_sec, .ns = (uint32_t)modified.tv_nsec}};
}
bool host_info(Arena *arena, const char *path, HostInfo *info) {
    (void)arena;
    struct stat details = {0};
    if (stat(path, &details)) {
        return false;
    }
    *info = of_stat(&details);
    return true;
}
bool host_file_info(HostFile file, HostInfo *info) {
    struct stat details = {0};
    if (fstat(file.descriptor, &details)) {
        return false;
    }
    *info = of_stat(&details);
    return true;
}
uint64_t monotonic_ns(void) {
    struct timespec t = {0};
    if (clock_gettime(CLOCK_MONOTONIC, &t)) {
        abort();
    }
    return (uint64_t)t.tv_sec * 1000000000U + (uint64_t)t.tv_nsec;
}
UnixTime wall_clock(void) {
    struct timespec t = {0};
    if (clock_gettime(CLOCK_REALTIME, &t)) {
        abort();
    }
    return (UnixTime){.seconds = t.tv_sec, .ns = (uint32_t)t.tv_nsec};
}
