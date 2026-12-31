#include "base/arena.h"
#include "driver/host.h"
#include "units.h"
#include <stdio.h>
#include <stdlib.h>
#include <string.h>

// What a file is by its path in a folder, as `join` of library/core/src/path.hype has it.
typedef struct {
    const char *folder, *part, *joined;
} Joined;
typedef struct {
    const char *path;
    PathRoot root;
} Rooted;

typedef struct {
    const char *path, *plain;
} Plain;

static const Plain plains[] = {
    {.path = "", .plain = ""},
    {.path = ".", .plain = ""},
    {.path = "a/./b//c/", .plain = "a/b/c"},
    {.path = "a/../b", .plain = "b"},
    {.path = "a/..", .plain = ""},
    {.path = "../a", .plain = "../a"},
    {.path = "a/../../b", .plain = "../b"},
    {.path = "../../a/..", .plain = "../.."},
    {.path = "/a/../b", .plain = "/b"},
    {.path = "/a/..", .plain = "/"},
    {.path = "C:/a/../b", .plain = "C:/b"},
};
static const Joined joins[] = {
    {.folder = "", .part = "a", .joined = "a"},
    {.folder = ".", .part = "a", .joined = "a"},
    {.folder = "a", .part = "", .joined = "a"},
    {.folder = "a", .part = ".", .joined = "a"},
    {.folder = "a", .part = "b", .joined = "a/b"},
    {.folder = "a/", .part = "b", .joined = "a/b"},
    {.folder = "/", .part = "a", .joined = "/a"},
    {.folder = "", .part = "/a", .joined = "/a"},
    {.folder = "a/b", .part = "c/d", .joined = "a/b/c/d"},
    {.folder = "a", .part = "..", .joined = "a/.."},
#ifdef _WIN32
    {.folder = "a", .part = "C:/b", .joined = "C:/b"},
    {.folder = "a", .part = "C:b", .joined = "C:b"},
    {.folder = "a", .part = "//s/h/b", .joined = "//s/h/b"},
    {.folder = "C:", .part = "a", .joined = "C:a"},
    {.folder = "C:/", .part = "a", .joined = "C:/a"},
    {.folder = "C:/a", .part = "/b", .joined = "C:/b"},
    {.folder = "//s/h/a", .part = "/b", .joined = "//s/h/b"},
    {.folder = "//s/h", .part = "a", .joined = "//s/h/a"},
    {.folder = "a", .part = "/b", .joined = "/b"},
#else
    {.folder = "a", .part = "C:/b", .joined = "a/C:/b"},
    {.folder = "/a", .part = "/b", .joined = "/b"},
#endif
};
static const Rooted roots[] = {
    {.path = "", .root = {.volume = 0, .length = 0}},
    {.path = "a/b", .root = {.volume = 0, .length = 0}},
    {.path = "/", .root = {.volume = 0, .length = 1}},
    {.path = "/a", .root = {.volume = 0, .length = 1}},
#ifdef _WIN32
    {.path = "C:", .root = {.volume = 2, .length = 2}},
    {.path = "C:/", .root = {.volume = 2, .length = 3}},
    {.path = "C:a", .root = {.volume = 2, .length = 2}},
    {.path = "c:/a", .root = {.volume = 2, .length = 3}},
    {.path = "//s", .root = {.volume = 0, .length = 1}},
    {.path = "//s/", .root = {.volume = 0, .length = 1}},
    {.path = "//s/h", .root = {.volume = 5, .length = 5}},
    {.path = "//s/h/", .root = {.volume = 5, .length = 6}},
    {.path = "//s/h/a", .root = {.volume = 5, .length = 6}},
#else
    {.path = "C:/", .root = {.volume = 0, .length = 0}},
    {.path = "//s/h", .root = {.volume = 0, .length = 1}},
#endif
};

void hold_paths(Arena *arena) {
    bool wrong = false;
    for (size_t i = 0; i < sizeof joins / sizeof *joins; i++) {
        const Joined *const one = &joins[i];
        const char *const found = join(arena, one->folder, one->part);
        if (strcmp(found, one->joined) != 0) {
            (void)fprintf(stderr, "`%s` in `%s` is `%s`, not `%s`\n", one->part, one->folder, found,
                          one->joined);
            wrong = true;
        }
    }
    for (size_t i = 0; i < sizeof plains / sizeof *plains; i++) {
        const char *const found = plain_path(arena, plains[i].path);
        if (strcmp(found, plains[i].plain) != 0) {
            (void)fprintf(stderr, "`%s` is `%s`, not `%s`\n", plains[i].path, found,
                          plains[i].plain);
            wrong = true;
        }
    }
    for (size_t i = 0; i < sizeof roots / sizeof *roots; i++) {
        const PathRoot found = path_root(roots[i].path);
        const PathRoot expected = roots[i].root;
        if (found.volume != expected.volume || found.length != expected.length) {
            (void)fprintf(stderr, "the root of `%s` is %zu and %zu\n", roots[i].path, found.volume,
                          found.length);
            wrong = true;
        }
    }
    if (wrong) {
        abort();
    }
}
