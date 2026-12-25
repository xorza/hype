#include "host.h"
#include <stdlib.h>
#include <string.h>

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
