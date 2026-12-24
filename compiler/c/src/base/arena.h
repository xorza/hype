#pragma once

#include <setjmp.h>
#include <stddef.h>

typedef struct Chunk Chunk;
typedef struct {
    Chunk *head;
    jmp_buf *exhausted;
} Arena;

void *arena_take(Arena *arena, size_t count, size_t size);
void arena_clear(Arena *arena);
#define NEW(arena, type, count) arena_take((arena), (count), sizeof(type))
