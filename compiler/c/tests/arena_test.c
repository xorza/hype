#include "base/arena.h"
#include <stdbool.h>
#include <stdio.h>
#include <string.h>

// Each but `in_bounds` reaches a byte that is no value's or that nothing wrote, which ends the
// process where the sanitizer sees it.
int main(int count, char **arguments) {
    Memory memory = {0};
    Arena arena = {.memory = &memory};
    if (count != 2 || setjmp(memory.exhausted)) {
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
    } else if (!strcmp(arguments[1], "unwritten")) {
        // What was here before was written, so only the arena can tell that this is not.
        arena_rewind(&arena, later);
        bytes = NEW(&arena, char, 8);
        printf("%d\n", bytes[7]);
    } else if (kept[7] == 1 && bytes[0] == 2) {
        // What stays may be read, and what is taken again is of whoever takes it.
        arena_rewind(&arena, later);
        bytes = NEW(&arena, char, 3);
        bytes[2] = kept[0];
        arena_rewind(&arena, mark);
        // What is given back was still asked for.
        const bool is_counted = memory.blocks == 3 && memory.bytes == 8 + 8 + 3;
        // More than a chunk has, by which there are two at once.
        const size_t first = memory.held, large = (size_t)1 << 24U;
        (void)NEW(&arena, char, 1);
        (void)NEW(&arena, char, large);
        const bool is_held = memory.held > first + large && memory.held_max == memory.held;
        const size_t most = memory.held_max;
        arena_clear(&arena);
        return is_counted && is_held && !memory.held && memory.held_max == most ? 0 : 1;
    }
    arena_clear(&arena);
    return 1;
}
