#include "host.h"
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
    const size_t split = n + (bare || base[n - 1] == '/' ? 0U : 1U);
    const size_t m = strlen(part);
    char *path = NEW(arena, char, split + m + 1);
    memcpy(path, base, n);
    if (split != n) {
        path[n] = '/';
    }
    memcpy(path + split, part, m + 1);
    return path;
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
