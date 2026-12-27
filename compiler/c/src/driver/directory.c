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
    return combine(arena, copy_text(arena, (Text){base, n}), between, part);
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

bool directory_read(Arena *arena, const char *path, Directory *dir) {
    if (!directory_entries(arena, path, dir)) {
        return false;
    }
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
    const Text name = {path + start, end - start};
    return equals(name, ".") || equals(name, "..") ? (Text){0} : name;
}

static bool make_folder(Arena *arena, const char *path) {
    if (host_mkdir(arena, path)) {
        return true;
    }
    const int error = errno;
    if (path_kind(arena, path) == PATH_DIRECTORY) {
        return true;
    }
    errno = error;
    return false;
}

static bool make_folders(Arena *arena, const char *folder) {
    if (!*folder || make_folder(arena, folder)) {
        return true;
    }
    if (errno != ENOENT) {
        return false;
    }
    const size_t length = strlen(folder);
    char *path = copy_text(arena, (Text){folder, length});
    for (size_t i = path_root(path).length; i < length; ++i) {
        if (path[i] == '/' && i && path[i - 1] != '/') {
            path[i] = 0;
            if (!make_folder(arena, path)) {
                return false;
            }
            path[i] = '/';
        }
    }
    return make_folder(arena, path);
}

WriteError write_file(Arena *arena, const char *path, Text bytes, FileMode mode) {
    const Text name = file_name(path);
    if (!name.length) {
        return (WriteError){path, EINVAL};
    }
    const size_t end = name_end(path, path_root(path).length, (size_t)(name.data - path));
    if (end) {
        const char *parent = copy_text(arena, (Text){path, end});
        if (!make_folders(arena, parent)) {
            return (WriteError){parent, errno};
        }
    }
    if (!host_replace(arena, path, bytes, mode)) {
        const int saved = errno;
        return (WriteError){path, path_kind(arena, path) == PATH_DIRECTORY ? EEXIST : saved};
    }
    return (WriteError){0};
}
