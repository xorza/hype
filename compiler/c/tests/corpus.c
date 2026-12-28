#include "dump.h"
#include "told.h"
#include <stdio.h>
#include <string.h>

static int check(Arena *arena, const char *path, Grammar grammar, const char *expected) {
    Buffer input = {.arena = arena};
    InputError error = read_text(path, &input);
    if (error != INPUT_OK) {
        tell(path, error);
        return 1;
    }
    const char *base = strrchr(path, '/');
    Syntax s = {
        .arena = arena,
        .file = source_make(arena, base ? base + 1 : path,
                            (Text){.data = input.data ? input.data : "", .length = input.length})};
    Buffer out = {.arena = arena};
    describe(&s, grammar, &out);
    if (!expected) {
        return fwrite(out.data, 1, out.length, stdout) == out.length ? 0 : 1;
    }
    Buffer want = {.arena = arena};
    error = read_text(expected, &want);
    if (error != INPUT_OK) {
        tell(expected, error);
        return 1;
    }
    if (want.length == out.length && !memcmp(out.data, want.data, out.length)) {
        return 0;
    }
    size_t at = 0;
    while (at < out.length && at < want.length && out.data[at] == want.data[at]) {
        at++;
    }
    if (fprintf(stderr, "%s differs at byte %zu\n", path, at) < 0) {
        return 1;
    }
    if (fwrite(out.data, 1, out.length, stderr) != out.length) {
        return 1;
    }
    return 1;
}
int main(int argc, char **argv) {
    if (argc < 3) {
        return 2;
    }
    jmp_buf exhausted = {0};
    Arena arena = {.exhausted = &exhausted};
    if (setjmp(exhausted)) {
        return 1;
    }
    const int status =
        check(&arena, argv[2], strcmp(argv[1], "manifest") == 0 ? MANIFEST : MODULE, argv[3]);
    arena_clear(&arena);
    return status;
}
