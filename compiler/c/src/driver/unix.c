#include "unix.h"
#include "driver/calls/runtime.h"
#include <dirent.h>
#include <errno.h>
#include <fcntl.h>
#include <locale.h>
#include <pthread.h>
#include <signal.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <sys/stat.h>
#include <time.h>
#include <unistd.h>
#include <wctype.h>
#ifdef __APPLE__
#include <xlocale.h>
#endif

HostArguments host_arguments(Arena *arena, int argc, char **argv) {
    (void)arena;
    for (int fd = STDIN_FILENO; fd <= STDERR_FILENO; ++fd) {
        // The lowest number that is free is given, which is this one.
        if (fcntl(fd, F_GETFD) < 0 && open("/dev/null", O_RDWR) != fd) {
            return (HostArguments){0};
        }
    }
    return (HostArguments){argc, argv};
}
typedef struct {
    Work work;
    void *data;
} Started;
static void *started(void *data) {
    const Started *const own = data;
    own->work(own->data);
    return NULL;
}
void host_on_stack(size_t size, Work work, void *data) {
    Started own = {work, data};
    pthread_attr_t asked;
    pthread_t thread = {0};
    if (pthread_attr_init(&asked)) {
        work(data);
        return;
    }
    const bool runs =
        !pthread_attr_setstacksize(&asked, size) && !pthread_create(&thread, &asked, started, &own);
    (void)pthread_attr_destroy(&asked);
    if (!runs) {
        work(data);
    } else if (pthread_join(thread, NULL)) {
        abort();
    }
}
const char *host_path(Arena *arena, const char *path) {
    (void)arena;
    return path;
}
PathRoot path_root(const char *path) {
    return (PathRoot){0, *path == '/' ? 1 : 0};
}
FILE *open_input(Arena *arena, const char *path) {
    (void)arena;
    return fopen(path, "rb");
}
PathKind path_kind(Arena *arena, const char *path) {
    (void)arena;
    struct stat info;
    if (stat(path, &info) == 0) {
        return S_ISDIR(info.st_mode)   ? PATH_DIRECTORY
               : S_ISREG(info.st_mode) ? PATH_FILE
                                       : PATH_OTHER;
    }
    return errno == ENOENT || errno == ENOTDIR ? PATH_MISSING : PATH_ERROR;
}
const char *canonical(Arena *arena, const char *path) {
    char *real = realpath(*path ? path : ".", NULL);
    if (!real) {
        return NULL;
    }
    const char *copy = copy_text(arena, (Text){real, strlen(real)});
    free(real);
    return copy;
}
const char *absolute_path(Arena *arena, const char *path) {
    if (!*path) {
        return NULL;
    }
    Buffer out = {.arena = arena};
    if (*path == '/') {
        repeat(&out, '/', path[1] == '/' && path[2] != '/' ? 2 : 1);
    } else {
        const char *cwd = canonical(arena, ".");
        if (!cwd || !utf8_valid((Text){cwd, strlen(cwd)})) {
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
            append(&out, (Text){part, length});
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
bool directory_entries(Arena *arena, const char *path, Directory *dir) {
    DIR *stream = opendir(path);
    if (!stream) {
        return false;
    }
    for (;;) {
        errno = 0;
        // The stream is private to this call.
        const struct dirent *entry = readdir(stream); // NOLINT(concurrency-mt-unsafe)
        if (!entry) {
            break;
        }
        if (!strcmp(entry->d_name, ".") || !strcmp(entry->d_name, "..")) {
            continue;
        }
        directory_add(arena, dir, copy_text(arena, (Text){entry->d_name, strlen(entry->d_name)}));
    }
    const int saved = errno;
    const int status = closedir(stream);
    if (saved) {
        errno = saved;
        return false;
    }
    return status == 0;
}

static bool flush_file(int fd) {
    int result = 0;
    do {
        result = fsync(fd);
    } while (result < 0 && errno == EINTR);
    return result == 0;
}

enum { TEMP_NAME_MAX = 48 };
bool host_replace(Arena *arena, const char *path, Text bytes, FileMode mode) {
    mode_t permissions = mode == EXECUTABLE_FILE ? 0777 : 0666;
    if (mode == EDITED_FILE) {
        struct stat old;
        if (stat(path, &old) < 0 || access(path, W_OK) < 0) {
            return false;
        }
        if (!S_ISREG(old.st_mode)) {
            errno = EEXIST;
            return false;
        }
        permissions = old.st_mode & 0777U;
    }
    const char *slash = strrchr(path, '/');
    const size_t n = slash ? (size_t)(slash + 1 - path) : 0;
    char *temp = NEW(arena, char, n + TEMP_NAME_MAX);
    memcpy(temp, path, n);
    int fd = -1;
    for (unsigned attempt = 0; fd < 0 && attempt < 128; ++attempt) {
        (void)snprintf(temp + n, TEMP_NAME_MAX, ".hype-write-%ld-%u", (long)getpid(), attempt);
        if (!strcmp(temp, path)) {
            continue;
        }
        fd = open(temp, O_WRONLY | O_CREAT | O_EXCL | O_CLOEXEC, permissions);
        if (fd < 0 && errno != EEXIST) {
            return false;
        }
    }
    if (fd < 0) {
        return false;
    }
    // The mask applies only to a new file. An edit keeps all the old access bits.
    const bool finished = (mode != EDITED_FILE || fchmod(fd, permissions) == 0) &&
                          host_write((HostFile){fd}, bytes) &&
                          (mode != EDITED_FILE || flush_file(fd));
    int saved = errno;
    const int result = close(fd);
    if (finished) {
        if (result == 0 && rename(temp, path) == 0) {
            return true;
        }
        saved = errno;
    }
    (void)unlink(temp);
    errno = saved;
    return false;
}
char **unix_environment(void) {
    // POSIX publishes the environment through this variable.
    extern char **environ; // NOLINT(cppcoreguidelines-avoid-non-const-global-variables)
    return environ;
}

bool start_runtime(HostRuntime *runtime, Arena *arena) {
    (void)arena;
    // A closed pipe must reach the program as a failed write.
    if (signal(SIGPIPE, SIG_IGN) == SIG_ERR) {
        return false;
    }
    runtime->environment = unix_environment();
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
HostFile host_stream(unsigned file) {
    return (HostFile){(intptr_t)file};
}
bool host_open(Arena *arena, const char *path, OpenMode mode, HostFile *out) {
    (void)arena;
    const unsigned flags = (mode.write ? (unsigned)O_WRONLY : (unsigned)O_RDONLY) |
                           (unsigned)O_CLOEXEC | (mode.append ? (unsigned)O_APPEND : 0U) |
                           (mode.create ? (unsigned)O_CREAT : 0U) |
                           (mode.truncate ? (unsigned)O_TRUNC : 0U);
    out->value = open(path, (int)flags, mode.executable ? 0777 : 0666);
    return out->value >= 0;
}
void host_close(HostFile file) {
    (void)close((int)file.value);
}
bool host_read(HostFile file, char *room, size_t capacity, size_t *read_count) {
    ssize_t count = 0;
    do {
        count = read((int)file.value, room, capacity);
    } while (count < 0 && errno == EINTR);
    if (count < 0) {
        return false;
    }
    *read_count = (size_t)count;
    return true;
}
bool host_write(HostFile file, Text bytes) {
    size_t done = 0;
    while (done < bytes.length) {
        const ssize_t count = write((int)file.value, bytes.data + done, bytes.length - done);
        if (count < 0 && errno == EINTR) {
            continue;
        }
        if (count <= 0) {
            return false;
        }
        done += (size_t)count;
    }
    return true;
}
bool host_empty(HostFile file) {
    int done = 0;
    do {
        done = ftruncate((int)file.value, 0);
    } while (done && errno == EINTR);
    return !done;
}
bool host_mkdir(Arena *arena, const char *path) {
    (void)arena;
    return mkdir(path, 0777) == 0;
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
                      .modified = {modified.tv_sec, (uint32_t)modified.tv_nsec}};
}
bool host_info(Arena *arena, const char *path, HostInfo *info) {
    (void)arena;
    struct stat details;
    if (stat(path, &details)) {
        return false;
    }
    *info = of_stat(&details);
    return true;
}
bool host_file_info(HostFile file, HostInfo *info) {
    struct stat details;
    if (fstat((int)file.value, &details)) {
        return false;
    }
    *info = of_stat(&details);
    return true;
}
uint64_t monotonic_ns(void) {
    struct timespec t;
    if (clock_gettime(CLOCK_MONOTONIC, &t)) {
        abort();
    }
    return (uint64_t)t.tv_sec * 1000000000U + (uint64_t)t.tv_nsec;
}
UnixTime wall_clock(void) {
    struct timespec t;
    if (clock_gettime(CLOCK_REALTIME, &t)) {
        abort();
    }
    return (UnixTime){t.tv_sec, (uint32_t)t.tv_nsec};
}
