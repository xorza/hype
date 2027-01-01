#pragma once
#include "base/arena.h"
#include <stdbool.h>
#include <stdint.h>

// What was made for each key, found by the key's hash. Each value knows its own key.
typedef struct {
    uint64_t hash;
    void *value;
} Interned;
typedef struct {
    Interned *slots;
    size_t count, capacity;
} Interner;
typedef bool (*HasKey)(const void *value, const void *key);

// The value whose key is `key`, or `NULL`. Keys that `has_key` holds equal have one hash.
void *interned(const Interner *table, uint64_t hash, HasKey has_key, const void *key);
// Adds one that is not there.
void intern(Arena *arena, Interner *table, uint64_t hash, void *value);

// The hash of what `hash` is of and `more` after it.
static inline uint64_t hashed(uint64_t hash, uint64_t more) {
    // A step of FxHash, by the fraction of the golden ratio, with the high bits brought down, as a
    // slot is chosen by the low ones.
    const uint64_t product = (hash ^ more) * UINT64_C(0x9e3779b97f4a7c15);
    return product ^ (product >> 32U);
}
static inline uint64_t pointer_hash(uint64_t hash, const void *to) {
    return hashed(hash, (uint64_t)(uintptr_t)to);
}
