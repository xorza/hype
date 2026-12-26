#include "arena.h"
#include <stdint.h>
#include <stdlib.h>

typedef union {
    void *pointer;
    uint64_t integer;
} Unit;

struct Chunk {
    Chunk *previous;
    size_t remaining;
    Unit data[];
};

void *arena_take(Arena *arena, size_t count, size_t size) {
    const size_t room = SIZE_MAX - sizeof(Chunk);
    if (count > room / size) {
        longjmp(*arena->exhausted, 1);
    }
    const size_t bytes = count * size;
    const size_t units = bytes / sizeof(Unit) + (bytes % sizeof(Unit) != 0);
    Chunk *c = arena->head;
    if (!c || c->remaining < units) {
        const size_t minimum = 65536 / sizeof(Unit);
        const size_t capacity = units > minimum ? units : minimum;
        if (capacity > room / sizeof(Unit)) {
            longjmp(*arena->exhausted, 1);
        }
        c = malloc(sizeof(Chunk) + capacity * sizeof(Unit));
        if (!c) {
            longjmp(*arena->exhausted, 1);
        }
        c->remaining = capacity;
        c->previous = arena->head;
        arena->head = c;
    }
    c->remaining -= units;
    return &c->data[c->remaining];
}

ArenaMark arena_mark(const Arena *arena) {
    return (ArenaMark){arena->head, arena->head ? arena->head->remaining : 0, arena->kept};
}
void arena_keep(Arena *arena) {
    ++arena->kept;
}
static void free_after(Arena *arena, const Chunk *last) {
    while (arena->head != last) {
        Chunk *previous = arena->head->previous;
        free(arena->head);
        arena->head = previous;
    }
}
void arena_clear(Arena *arena) {
    free_after(arena, NULL);
}
void arena_rewind(Arena *arena, ArenaMark mark) {
    if (arena->kept != mark.kept) {
        return;
    }
    free_after(arena, mark.head);
    if (mark.head) {
        mark.head->remaining = mark.remaining;
    }
}
