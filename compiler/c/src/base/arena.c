#include "arena.h"
#include <stdint.h>
#include <stdlib.h>

#if ARENA_ASAN
#include <sanitizer/asan_interface.h>
#elif ARENA_MSAN
#include <sanitizer/msan_interface.h>
#endif

typedef union {
    void *pointer;
    uint64_t integer;
} Unit;

// A value is followed by a unit that is no one's where AddressSanitizer looks for reads and writes
// of such: it sees a chunk as one value otherwise.
enum { GUARD_UNITS = ARENA_ASAN };

static void hide(const Unit *units, size_t count) {
#if ARENA_ASAN
    ASAN_POISON_MEMORY_REGION(units, count * sizeof(Unit));
#elif ARENA_MSAN
    __msan_poison(units, count * sizeof(Unit));
#else
    (void)units;
    (void)count;
#endif
}
static void show(const Unit *units, size_t bytes) {
#if ARENA_ASAN
    ASAN_UNPOISON_MEMORY_REGION(units, bytes);
#elif ARENA_MSAN
    // A unit that is taken again was written by who had it before.
    __msan_allocated_memory(units, bytes);
#else
    (void)units;
    (void)bytes;
#endif
}

struct Chunk {
    Chunk *previous;
    size_t capacity, remaining;
    Unit data[];
};

static size_t size_of(size_t capacity) {
    return sizeof(Chunk) + capacity * sizeof(Unit);
}

void *arena_take(Arena *arena, size_t count, size_t size) {
    const size_t room = SIZE_MAX - sizeof(Chunk);
    if (count > room / size) {
        longjmp(arena->memory->exhausted, 1);
    }
    const size_t bytes = count * size;
    const size_t units = bytes / sizeof(Unit) + (bytes % sizeof(Unit) != 0) + GUARD_UNITS;
    Chunk *c = arena->head;
    if (!c || c->remaining < units) {
        const size_t minimum = 65536 / sizeof(Unit);
        const size_t capacity = units > minimum ? units : minimum;
        if (capacity > room / sizeof(Unit)) {
            longjmp(arena->memory->exhausted, 1);
        }
        c = malloc(size_of(capacity));
        if (!c) {
            longjmp(arena->memory->exhausted, 1);
        }
        c->capacity = c->remaining = capacity;
        Memory *memory = arena->memory;
        memory->held += size_of(capacity);
        if (memory->held > memory->held_max) {
            memory->held_max = memory->held;
        }
        c->previous = arena->head;
        arena->head = c;
        hide(c->data, capacity);
    }
    ++arena->memory->blocks;
    arena->memory->bytes += bytes;
    c->remaining -= units;
    show(&c->data[c->remaining], bytes);
    return &c->data[c->remaining];
}

ArenaMark arena_mark(const Arena *arena) {
    return (ArenaMark){.head = arena->head,
                       .remaining = arena->head ? arena->head->remaining : 0,
                       .kept = arena->kept};
}
void arena_keep(Arena *arena) {
    ++arena->kept;
}
static void free_after(Arena *arena, const Chunk *last) {
    while (arena->head != last) {
        Chunk *previous = arena->head->previous;
        arena->memory->held -= size_of(arena->head->capacity);
        free(arena->head);
        arena->head = previous;
    }
}
void arena_adopt(Arena *to, Arena *from) {
    if (!from->head) {
        return;
    }
    Chunk *last = from->head;
    while (last->previous) {
        last = last->previous;
    }
    last->previous = to->head;
    to->head = from->head;
    from->head = NULL;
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
        hide(&mark.head->data[mark.head->remaining], mark.remaining - mark.head->remaining);
        mark.head->remaining = mark.remaining;
    }
}
