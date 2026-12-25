#include "host.h"
#include <dirent.h>
#include <errno.h>
#include <fcntl.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <sys/stat.h>
#include <unistd.h>

HostArguments host_arguments(Arena *arena, int argc, char **argv) {
    (void)arena;
    return (HostArguments){argc, argv};
}
const char *host_path(Arena *arena, const char *path) {
    (void)arena;
    return path;
}
FILE *open_input(Arena *arena, const char *path) {
    (void)arena;
    return fopen(path, "rb");
}
PathKind path_kind(Arena *arena, const char *path) {
    (void)arena;
    struct stat info;
    if (stat(path, &info) == 0) {
        return S_ISDIR(info.st_mode) ? PATH_DIRECTORY : PATH_FILE;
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
        if (entry->d_name[0] == '.') {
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

void system_error(Buffer *out, int number) {
    char reason[512];
    if (strerror_r(number, reason, sizeof reason) == 0) {
        write_string(out, reason);
    } else {
        write_string(out, "unknown error");
    }
    write_string(out, " (os error ");
    decimal(out, (size_t)number);
    write_string(out, ")");
}

bool write_file(Arena *arena, const char *path, Text bytes, FileMode mode) {
    const size_t n = strlen(path);
    char *temp = NEW(arena, char, n + 12);
    memcpy(temp, path, n + 1);
    for (size_t i = 1; i < n; i++) {
        if (temp[i] != '/') {
            continue;
        }
        temp[i] = 0;
        if (mkdir(temp, 0777) != 0 && errno != EEXIST) {
            return false;
        }
        temp[i] = '/';
    }
    memcpy(temp + n, ".tmp.XXXXXX", 12);
    const int fd = mkstemp(temp);
    if (fd < 0) {
        return false;
    }
    size_t offset = 0;
    while (offset < bytes.length) {
        const ssize_t count = write(fd, bytes.data + offset, bytes.length - offset);
        if (count < 0 && errno == EINTR) {
            continue;
        }
        if (count <= 0) {
            break;
        }
        offset += (size_t)count;
    }
    const bool finished =
        offset == bytes.length && fchmod(fd, mode == EXECUTABLE_FILE ? 0755 : 0644) == 0;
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
