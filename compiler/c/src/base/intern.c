#include "intern.h"
#include "arena.h"
#include <assert.h>
#include <string.h>

enum { CAPACITY_MIN = 8 };

static void put(Interner *table, uint64_t hash, void *value) {
    size_t at = (size_t)hash & (table->capacity - 1);
    while (table->slots[at].value) {
        at = (at + 1) & (table->capacity - 1);
    }
    table->slots[at] = (Interned){.hash = hash, .value = value};
}

void *interned(const Interner *table, uint64_t hash, HasKey has_key, const void *key) {
    if (!table->capacity) {
        return NULL;
    }
    // A quarter of the slots and more is free, so the walk ends.
    for (size_t at = (size_t)hash & (table->capacity - 1); table->slots[at].value;
         at = (at + 1) & (table->capacity - 1)) {
        const Interned *slot = &table->slots[at];
        if (slot->hash == hash && has_key(slot->value, key)) {
            return slot->value;
        }
    }
    return NULL;
}

void intern(Arena *arena, Interner *table, uint64_t hash, void *value) {
    assert(value);
    if (table->count >= table->capacity / 4 * 3) {
        const Interner old = *table;
        table->capacity = old.capacity ? old.capacity * 2 : CAPACITY_MIN;
        table->slots = NEW(arena, Interned, table->capacity);
        memset(table->slots, 0, table->capacity * sizeof(Interned));
        for (size_t i = 0; i < old.capacity; ++i) {
            if (old.slots[i].value) {
                put(table, old.slots[i].hash, old.slots[i].value);
            }
        }
    }
    put(table, hash, value);
    ++table->count;
}
