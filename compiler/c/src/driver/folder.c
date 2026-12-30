#include "folder.h"
#include "files.h"
#include <string.h>

const char *shown(const char *path) {
    while (path[0] == '.' && path[1] == '/') {
        for (path += 2; *path == '/'; ++path) {
        }
    }
    return strcmp(path, ".") ? path : "";
}

// The shortest path that a reader can tell from the one that is written. What is shown can be
// opened, so it is the real one where a link has the others lead elsewhere.
const char *shorten(const Program *program, const char *path, const char *real) {
    const char *const ways[] = {plain_path(program->arena, path), path};
    for (size_t i = 0; i < sizeof ways / sizeof *ways; i++) {
        const char *resolved = source_real(program, ways[i]);
        if (resolved && !strcmp(resolved, real)) {
            return ways[i];
        }
    }
    return real;
}

// The folder above a real path, or the root itself.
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
const char *folder_at(const Program *program, const char *folder, const char *path) {
    Arena *arena = program->arena;
    path = host_path(arena, path);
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
            at = source_real(program, at);
            if (!at) {
                return NULL;
            }
        }
        at = folder_above(arena, at);
        resolved = true;
    }
    return resolved ? at : source_real(program, at);
}
