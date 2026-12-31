#include "base/arena.h"
#include "host.h"
#include "source/text.h"
#include <dirent.h>
#include <errno.h>
#include <fcntl.h>
#include <pthread.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <sys/stat.h>
#include <time.h>
#include <unistd.h>

#ifdef __APPLE__
#include <sys/resource.h>
#endif

static uint64_t clock_ns(clockid_t which) {
    struct timespec now = {0};
    (void)clock_gettime(which, &now);
    return (uint64_t)now.tv_sec * 1000000000 + (uint64_t)now.tv_nsec;
}
HostTimes host_times(void) {
    return (HostTimes){.elapsed_ns = clock_ns(CLOCK_MONOTONIC),
                       .processor_ns = clock_ns(CLOCK_PROCESS_CPUTIME_ID)};
}
#ifdef __APPLE__
size_t host_memory_max(void) {
    struct rusage usage = {0};
    return getrusage(RUSAGE_SELF, &usage) ? 0 : (size_t)usage.ru_maxrss;
}
#else
// By `/proc/self/status`, as `getrusage` has what the program that started this one took too.
size_t host_memory_max(void) {
    static const char name[] = "VmHWM:";
    FILE *file = fopen("/proc/self/status", "r");
    if (!file) {
        return 0;
    }
    size_t kib = 0;
    // A longer line comes in parts, none of which starts as this one.
    char line[256] = {0};
    while (!kib && fgets(line, sizeof line, file)) {
        if (!strncmp(line, name, sizeof name - 1)) {
            kib = (size_t)strtoull(line + sizeof name - 1, NULL, 10);
        }
    }
    (void)fclose(file);
    return kib * 1024;
}
#endif

HostArguments host_arguments(Arena *arena, int argc, char **argv) {
    (void)arena;
    for (int fd = STDIN_FILENO; fd <= STDERR_FILENO; ++fd) {
        // The lowest number that is free is given, which is this one.
        if (fcntl(fd, F_GETFD) < 0 && open("/dev/null", O_RDWR) != fd) {
            return (HostArguments){0};
        }
    }
    return (HostArguments){.count = argc, .values = argv};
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
    Started own = {.work = work, .data = data};
    pthread_attr_t asked = {0};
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
    return (PathRoot){.volume = 0, .length = *path == '/' ? 1 : 0};
}
FILE *open_input(Arena *arena, const char *path) {
    (void)arena;
    return fopen(path, "rb");
}
PathKind path_kind(Arena *arena, const char *path) {
    (void)arena;
    struct stat info = {0};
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
    const char *copy = copy_text(arena, (Text){.data = real, .length = strlen(real)});
    free(real);
    return copy;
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
        directory_add(
            arena, dir,
            copy_text(arena, (Text){.data = entry->d_name, .length = strlen(entry->d_name)}));
    }
    const int saved = errno;
    const int status = closedir(stream);
    if (saved) {
        errno = saved;
        return false;
    }
    return status == 0;
}

enum { TEMP_NAME_MAX = 48 };
bool host_replace(Arena *arena, const char *path, Text bytes, FileMode mode) {
    const mode_t permissions = mode == EXECUTABLE_FILE ? 0777 : 0666;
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
    const bool finished = host_write((HostFile){.descriptor = fd}, bytes);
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
HostFile host_stream(unsigned file) {
    return (HostFile){.descriptor = (int)file};
}
bool host_write(HostFile file, Text bytes) {
    size_t done = 0;
    while (done < bytes.length) {
        const ssize_t count = write(file.descriptor, bytes.data + done, bytes.length - done);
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
bool host_mkdir(Arena *arena, const char *path) {
    (void)arena;
    return mkdir(path, 0777) == 0;
}
