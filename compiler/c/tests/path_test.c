#include "driver/host.h"
#include <stdio.h>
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
    {"", ""},          {".", ""},        {"a/./b//c/", "a/b/c"}, {"a/../b", "b"},
    {"a/..", ""},      {"../a", "../a"}, {"a/../../b", "../b"},  {"../../a/..", "../.."},
    {"/a/../b", "/b"}, {"/a/..", "/"},   {"C:/a/../b", "C:/b"},
};
static const Joined joins[] = {
    {"", "a", "a"},
    {".", "a", "a"},
    {"a", "", "a"},
    {"a", ".", "a"},
    {"a", "b", "a/b"},
    {"a/", "b", "a/b"},
    {"/", "a", "/a"},
    {"", "/a", "/a"},
    {"a/b", "c/d", "a/b/c/d"},
    {"a", "..", "a/.."},
#ifdef _WIN32
    {"a", "C:/b", "C:/b"},
    {"a", "C:b", "C:b"},
    {"a", "//s/h/b", "//s/h/b"},
    {"C:", "a", "C:a"},
    {"C:/", "a", "C:/a"},
    {"C:/a", "/b", "C:/b"},
    {"//s/h/a", "/b", "//s/h/b"},
    {"//s/h", "a", "//s/h/a"},
    {"a", "/b", "/b"},
#else
    {"a", "C:/b", "a/C:/b"}, {"/a", "/b", "/b"},
#endif
};
static const Rooted roots[] = {
    {"", {0, 0}},     {"a/b", {0, 0}},   {"/", {0, 1}},      {"/a", {0, 1}},
#ifdef _WIN32
    {"C:", {2, 2}},   {"C:/", {2, 3}},   {"C:a", {2, 2}},    {"c:/a", {2, 3}},    {"//s", {0, 1}},
    {"//s/", {0, 1}}, {"//s/h", {5, 5}}, {"//s/h/", {5, 6}}, {"//s/h/a", {5, 6}},
#else
    {"C:/", {0, 0}}, {"//s/h", {0, 1}},
#endif
};

int main(void) {
    jmp_buf exhausted;
    Arena arena = {.exhausted = &exhausted};
    if (setjmp(exhausted)) {
        return 2;
    }
    int status = 0;
    for (size_t i = 0; i < sizeof joins / sizeof *joins; i++) {
        const Joined *const one = &joins[i];
        const char *const found = join(&arena, one->folder, one->part);
        if (strcmp(found, one->joined) != 0) {
            printf("`%s` in `%s` is `%s`, not `%s`\n", one->part, one->folder, found, one->joined);
            status = 1;
        }
    }
    for (size_t i = 0; i < sizeof plains / sizeof *plains; i++) {
        const char *const found = plain_path(&arena, plains[i].path);
        if (strcmp(found, plains[i].plain) != 0) {
            printf("`%s` is `%s`, not `%s`\n", plains[i].path, found, plains[i].plain);
            status = 1;
        }
    }
    for (size_t i = 0; i < sizeof roots / sizeof *roots; i++) {
        const PathRoot found = path_root(roots[i].path);
        const PathRoot expected = roots[i].root;
        if (found.volume != expected.volume || found.length != expected.length) {
            printf("the root of `%s` is %zu and %zu\n", roots[i].path, found.volume, found.length);
            status = 1;
        }
    }
    arena_clear(&arena);
    return status;
}
