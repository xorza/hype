#pragma once

#include <setjmp.h>
#include <stddef.h>

typedef struct Chunk Chunk;
typedef struct {
    Chunk *head;
    jmp_buf *exhausted;
} Arena;

void *arena_take(Arena *arena, size_t count, size_t size);
typedef struct {
    Chunk *head;
    size_t remaining;
} ArenaMark;
ArenaMark arena_mark(const Arena *arena);
void arena_rewind(Arena *arena, ArenaMark mark);
void arena_clear(Arena *arena);
#define NEW(arena, type, count) arena_take((arena), (count), sizeof(type))
