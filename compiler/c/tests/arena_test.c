#include "base/arena.h"
#include <stdio.h>
#include <string.h>

// Each reaches a byte that is no value's, which ends the process where the sanitizer sees it.
int main(int count, char **arguments) {
    jmp_buf exhausted;
    Arena arena = {.exhausted = &exhausted};
    if (count != 2 || setjmp(exhausted)) {
        return 2;
    }
    const ArenaMark mark = arena_mark(&arena);
    char *kept = NEW(&arena, char, 8);
    const ArenaMark later = arena_mark(&arena);
    char *volatile bytes = NEW(&arena, char, 8);
    memset(kept, 1, 8);
    memset(bytes, 2, 8);
    if (!strcmp(arguments[1], "past_end")) {
        bytes[8] = 3;
    } else if (!strcmp(arguments[1], "after_rewind")) {
        arena_rewind(&arena, later);
        printf("%d\n", bytes[7]);
    } else if (kept[7] == 1 && bytes[0] == 2) {
        // What stays may be read, and what is taken again is of whoever takes it.
        arena_rewind(&arena, later);
        bytes = NEW(&arena, char, 3);
        bytes[2] = kept[0];
        arena_rewind(&arena, mark);
        arena_clear(&arena);
        return 0;
    }
    arena_clear(&arena);
    return 1;
}
