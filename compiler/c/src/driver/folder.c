#include "folder.h"
#include "base/arena.h"
#include "files.h"
#include "host.h"
#include "sema/program/program.h"
#include "source/text.h"
#include <string.h>

const char *file_in(const Files *files, const Folder *folder, const char *name) {
    return join(files->arena, folder->shown, name);
}

bool same_folder(const Folder *a, const Folder *b) {
    return a->real && b->real ? !strcmp(a->real, b->real)
                              : a->real == b->real && !strcmp(a->shown, b->shown);
}

bool folder_asked(const Files *files, const char *path, Folder *folder, Buffer *told) {
    if (!*path) {
        return path_error(told, path, "no such file or folder");
    }
    const char *real = source_real(files, path);
    if (!real) {
        return path_error(told, path, NULL);
    }
    while (path[0] == '.' && path[1] == '/') {
        for (path += 2; *path == '/'; ++path) {
        }
    }
    *folder = (Folder){.shown = strcmp(path, ".") ? path : "", .real = real};
    return true;
}

// By the shortest path that a reader can tell from the one that is written. What is shown can be
// opened, so it is the real one where a link has the others lead elsewhere.
Folder folder_shown_as(const Files *files, const char *written, const char *real) {
    const char *const ways[] = {plain_path(files->arena, written), written};
    for (size_t i = 0; i < sizeof ways / sizeof *ways; i++) {
        const char *resolved = source_real(files, ways[i]);
        if (resolved && !strcmp(resolved, real)) {
            return (Folder){.shown = ways[i], .real = real};
        }
    }
    return (Folder){.shown = real, .real = real};
}

const char *folder_above(Arena *arena, const char *real) {
    const size_t root = path_root(real).length;
    size_t end = strlen(real);
    while (end > root && real[end - 1] != '/') {
        end--;
    }
    if (end > root) {
        end--;
    }
    return copy_text(arena, (Text){.data = real, .length = end > root ? end : root});
}

// The real path of what `path` leads to from a folder. A `..` after a name is the folder above what
// that name leads to, on every system: Windows would take both away.
static const char *real_path(const Files *files, const char *folder, const char *path) {
    Arena *arena = files->arena;
    const size_t root = path_root(path).length;
    const char *at = folder;
    if (root) {
        at = join(arena, folder, copy_text(arena, (Text){.data = path, .length = root}));
    }
    bool resolved = !root;
    for (const char *rest = path + root; *rest;) {
        const size_t length = strcspn(rest, "/");
        const char *name = copy_text(arena, (Text){.data = rest, .length = length});
        rest += length;
        rest += strspn(rest, "/");
        if (!*name || !strcmp(name, ".")) {
            continue;
        }
        if (strcmp(name, "..") != 0) {
            at = join(arena, at, name);
            resolved = false;
            continue;
        }
        if (!resolved) {
            at = source_real(files, at);
            if (!at) {
                return NULL;
            }
        }
        at = folder_above(arena, at);
        resolved = true;
    }
    return resolved ? at : source_real(files, at);
}

Folder folder_reached(const Files *files, const Folder *from, const char *path) {
    path = host_path(files->arena, path);
    const char *written = join(files->arena, from->shown, path);
    const char *real = real_path(files, from->real, path);
    return real ? folder_shown_as(files, written, real) : (Folder){.shown = written};
}
