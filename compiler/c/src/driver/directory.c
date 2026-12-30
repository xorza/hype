#include "host.h"
#include <errno.h>
#include <stdlib.h>
#include <string.h>

const char *join(Arena *arena, const char *base, const char *part) {
    const PathRoot own = path_root(part), above = path_root(base);
    if (own.volume || (own.length && !above.volume) || !*base || !strcmp(base, ".")) {
        return part;
    }
    if (!*part || !strcmp(part, ".")) {
        return base;
    }
    // On Windows `/a` is on the drive of the folder, and `C:/a` is not what `a` is in the folder
    // `C:`.
    const size_t n = own.length ? above.volume : strlen(base);
    const bool bare = own.length || (base[0] != '/' && n == above.volume);
    const char *between = bare || base[n - 1] == '/' ? "" : "/";
    return combine(arena, copy_text(arena, (Text){.data = base, .length = n}), between, part);
}

char *plain_path(Arena *arena, const char *path) {
    char *shorter = NEW(arena, char, strlen(path) + 2);
    size_t used = 0;
    if (*path == '/') {
        shorter[used++] = '/';
    }
    const char *limit = path + strlen(path);
    for (const char *part = path; part < limit;) {
        size_t n = 0;
        while (n < (size_t)(limit - part) && part[n] != '/') {
            n++;
        }
        const char *next = part + n + (part + n < limit ? 1U : 0U);
        if (n && !(n == 1 && *part == '.')) {
            if (n == 2 && !memcmp(part, "..", 2) && used && shorter[used - 1] != '/') {
                size_t prev = used;
                while (prev && shorter[prev - 1] != '/') {
                    --prev;
                }
                if (used - prev != 2 || memcmp(shorter + prev, "..", 2) != 0) {
                    used = prev > 1 ? prev - 1 : prev;
                    part = next;
                    continue;
                }
            }
            if (used && shorter[used - 1] != '/') {
                shorter[used++] = '/';
            }
            memcpy(shorter + used, part, n);
            used += n;
        }
        part = next;
    }
    shorter[used] = 0;
    return shorter;
}

static int by_name(const void *a, const void *b) {
    return strcmp(((const FileName *)a)->text, ((const FileName *)b)->text);
}

void directory_add(Arena *arena, Directory *dir, const char *name) {
    if (dir->count == dir->capacity) {
        dir->capacity = dir->capacity ? dir->capacity * 2 : 16;
        FileName *names = NEW(arena, FileName, dir->capacity);
        if (dir->count) {
            memcpy(names, dir->names, dir->count * sizeof(*names));
        }
        dir->names = names;
    }
    dir->names[dir->count++].text = name;
}

void directory_sort(Directory *dir) {
    size_t count = 0;
    for (size_t i = 0; i < dir->count; i++) {
        if (dir->names[i].text[0] != '.') {
            dir->names[count++] = dir->names[i];
        }
    }
    dir->count = count;
    if (dir->count) {
        qsort(dir->names, dir->count, sizeof(*dir->names), by_name);
    }
}

bool directory_read(Arena *arena, const char *path, Directory *dir) {
    if (!directory_entries(arena, path, dir)) {
        return false;
    }
    directory_sort(dir);
    return true;
}

void io_reason(Buffer *out, int error) {
    switch (error) {
    case ENOENT:
        write_string(out, "no such file or folder");
        break;
    case EACCES:
    case EPERM:
    case EROFS:
        write_string(out, "permission denied");
        break;
    case EEXIST:
        write_string(out, "the file exists already");
        break;
    case ENOTDIR:
        write_string(out, "not a folder");
        break;
    case EISDIR:
        write_string(out, "is a folder");
        break;
    case ENOTEMPTY:
        write_string(out, "the folder is not empty");
        break;
    case ENOSPC:
        write_string(out, "no space left");
        break;
    case EPIPE:
        write_string(out, "the pipe is closed");
        break;
    case ENAMETOOLONG:
        write_string(out, "not a valid path");
        break;
    case EINVAL:
        write_string(out, "not a valid argument");
        break;
    default:
        write_string(out, "system error ");
        decimal(out, (unsigned)error);
        break;
    }
}

static size_t name_end(const char *path, size_t start, size_t length) {
    while (length > start && path[length - 1] == '/') {
        --length;
    }
    return length;
}

Text file_name(const char *path) {
    const size_t root = path_root(path).length;
    const size_t end = name_end(path, root, strlen(path));
    size_t start = end;
    while (start > root && path[start - 1] != '/') {
        --start;
    }
    const Text name = {.data = path + start, .length = end - start};
    return equals(name, ".") || equals(name, "..") ? (Text){0} : name;
}

static bool make_folder(Arena *arena, const char *path, FileCounts *counts) {
    ++counts->changed;
    if (host_mkdir(arena, path)) {
        return true;
    }
    const int error = errno;
    ++counts->looked_up;
    if (path_kind(arena, path) == PATH_DIRECTORY) {
        return true;
    }
    errno = error;
    return false;
}

static bool make_folders(Arena *arena, const char *folder, FileCounts *counts) {
    if (!*folder || make_folder(arena, folder, counts)) {
        return true;
    }
    if (errno != ENOENT) {
        return false;
    }
    const size_t length = strlen(folder);
    char *path = copy_text(arena, (Text){.data = folder, .length = length});
    for (size_t i = path_root(path).length; i < length; ++i) {
        if (path[i] == '/' && i && path[i - 1] != '/') {
            path[i] = 0;
            if (!make_folder(arena, path, counts)) {
                return false;
            }
            path[i] = '/';
        }
    }
    return make_folder(arena, path, counts);
}

WriteError write_file(Arena *arena, const char *path, Text bytes, FileMode mode,
                      FileCounts *counts) {
    const Text name = file_name(path);
    if (!name.length) {
        return (WriteError){.path = path, .number = EINVAL};
    }
    const size_t end = name_end(path, path_root(path).length, (size_t)(name.data - path));
    if (end) {
        const char *parent = copy_text(arena, (Text){.data = path, .length = end});
        if (!make_folders(arena, parent, counts)) {
            return (WriteError){.path = parent, .number = errno};
        }
    }
    // After a `/` nothing but a folder is named.
    if (name.data[name.length]) {
        ++counts->looked_up;
        return (WriteError){.path = path,
                            .number = path_kind(arena, path) == PATH_DIRECTORY ? EEXIST : ENOTDIR};
    }
    ++counts->opened;
    ++counts->changed;
    counts->written_bytes += bytes.length;
    if (!host_replace(arena, path, bytes, mode)) {
        const int saved = errno;
        ++counts->looked_up;
        return (WriteError){.path = path,
                            .number = path_kind(arena, path) == PATH_DIRECTORY ? EEXIST : saved};
    }
    return (WriteError){0};
}
