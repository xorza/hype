#include "units.h"
#include "base/arena.h"
#include <stdlib.h>

int main(void) {
    Memory memory = {0};
    Arena arena = {.memory = &memory};
    if (setjmp(memory.exhausted)) {
        return EXIT_FAILURE;
    }
    hold_encodings(&arena);
    hold_floats();
    hold_interned(&arena);
    hold_paths(&arena);
    arena_clear(&arena);
    return EXIT_SUCCESS;
}
