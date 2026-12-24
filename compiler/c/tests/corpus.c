#include "driver/input.h"
#include "dump.h"
#include <stdio.h>
#include <string.h>

static int check(Arena *arena, const char *path, Grammar grammar, const char *expected) {
    Buffer input = {.arena = arena};
    if (read_text(path, &input) != INPUT_OK) {
        return 1;
    }
    const char *base = strrchr(path, '/');
    Syntax s = {.arena = arena,
                .file = source_make(arena, base ? base + 1 : path,
                                    (Text){input.data ? input.data : "", input.length})};
    const Node *root = parse(&s, grammar);
    Buffer out = {.arena = arena};
    report(&s, &out);
    if (out.length) {
        write_string(&out, "\n");
    }
    dump(&s, root, &out);
    if (!expected) {
        return fwrite(out.data, 1, out.length, stdout) == out.length ? 0 : 1;
    }
    Buffer want = {.arena = arena};
    if (read_text(expected, &want) != INPUT_OK) {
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
    jmp_buf exhausted;
    Arena arena = {.exhausted = &exhausted};
    if (setjmp(exhausted)) {
        return 1;
    }
    const int status =
        check(&arena, argv[2], strcmp(argv[1], "manifest") == 0 ? MANIFEST : MODULE, argv[3]);
    arena_clear(&arena);
    return status;
}
